//! Settings rows of Ceteris Link: hosting this machine (switch, listen
//! address, port, token, connected clients) and the saved hosts to connect to
//! (add, edit, remove, connect, auto connect, Test with its result card).
//!
//! Every change is written with `profile::persist`, which refreshes the global
//! `Settings`; the service (`link_service.rs`) reacts to that. The token is
//! masked unless the user asks to see it, and only copied on request.
//!
//! Do not start or stop connections here; change settings or call the
//! service.

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, Global, IntoElement as _,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use pebrel_settings::ceteris::link::{BindChoice, LinkSettings, SavedHost, Secret, format_hosts};

use super::link_service::{self, HostView};
use crate::ceteris::link::client::ClientState;
use crate::ceteris::link::message::LinkTab;
use crate::ceteris::link::test_runner::{Path, TestReport};
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::{Message, UiLanguage};

/// Inputs and transient state of the rows, kept across redraws.
struct Form {
    port: Entity<InputState>,
    label: Entity<InputState>,
    address: Entity<InputState>,
    host_port: Entity<InputState>,
    token: Entity<InputState>,
    /// `Some("")` while adding, `Some(id)` while editing, `None` when closed.
    editing: Option<String>,
    auto_connect: bool,
    show_token: bool,
    error: Option<String>,
}

struct Slot(Form);
impl Global for Slot {}

fn form<'a>(window: &mut Window, cx: &'a mut Context<SettingsPane>) -> &'a mut Form {
    if cx.try_global::<Slot>().is_none() {
        let mut input = |cx: &mut Context<SettingsPane>| cx.new(|cx| InputState::new(window, cx));
        let form = Form {
            port: input(cx),
            label: input(cx),
            address: input(cx),
            host_port: input(cx),
            token: input(cx),
            editing: None,
            auto_connect: true,
            show_token: false,
            error: None,
        };
        cx.set_global(Slot(form));
    }
    &mut cx.global_mut::<Slot>().0
}

fn persist(updates: &[(&str, String)], cx: &mut App) {
    if let Err(error) = super::profile::persist(updates, cx) {
        log::warn!("link settings: saving {:?} failed: {error}", updates.iter().map(|u| u.0).collect::<Vec<_>>());
    }
}

fn set_input(input: &Entity<InputState>, value: String, window: &mut Window, cx: &mut App) {
    input.update(cx, |state, cx| state.set_value(value, window, cx));
}

fn read(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_owned()
}

/// Turns hosting on (creating a token the first time) or off.
fn set_hosting(on: bool, link: &LinkSettings, cx: &mut App) {
    let mut updates = vec![(LinkSettings::HOST_ENABLED_KEY, (on as u8).to_string())];
    if on && link.token.0.is_empty() {
        match crate::ceteris::link::crypto::generate_token() {
            Ok(token) => updates.push((LinkSettings::TOKEN_KEY, token)),
            Err(error) => {
                log::error!("link settings: {error}");
                return;
            },
        }
    }
    persist(&updates, cx);
}

fn state_text(view: Option<&HostView>, language: UiLanguage) -> String {
    match view.map(|v| &v.state) {
        Some(ClientState::Connected { .. }) => {
            let mut text = language.text(Message::CeterisLinkStateConnected).to_owned();
            if let Some(ms) = view.and_then(|v| v.round_trip) {
                text.push_str(&format!(" · {ms} ms"));
            }
            if view.is_some_and(|v| v.laggy) {
                text.push_str(" · ");
                text.push_str(language.text(Message::CeterisLinkBannerSlow));
            }
            text
        },
        Some(ClientState::Connecting { .. }) => language.text(Message::CeterisLinkStateConnecting).to_owned(),
        Some(ClientState::Retrying { delay_ms, error, .. }) => language.format(
            Message::CeterisLinkStateRetrying,
            &[("seconds", &(delay_ms / 1000).max(1).to_string()), ("error", error)],
        ),
        Some(ClientState::Failed { error }) => {
            language.format(Message::CeterisLinkStateFailed, &[("error", error)])
        },
        Some(ClientState::Closed) | None => language.text(Message::CeterisLinkStateOff).to_owned(),
    }
}

fn small(id: impl Into<SharedString>, label: &str) -> Button {
    Button::new(id.into()).small().outline().label(label.to_owned())
}

pub(crate) fn rows(pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) -> Vec<AnyElement> {
    // Settings tests render the page without the Link service; no rows then.
    if cx.try_global::<link_service::LinkService>().is_none() {
        return Vec::new();
    }
    let language = crate::gpui_shell::config::ui_language(cx);
    let link = pane.runtime.ceteris.link.clone();
    form(window, cx);
    let muted = cx.theme().muted_foreground;
    let service = link_service::service(cx);
    let listening = service.host_listening();
    let host_error = service.host_error().map(str::to_owned);
    let clients = service.host_clients();
    let views = service.hosts.clone();
    let tests = service.tests.clone();
    let form_state = &cx.global::<Slot>().0;
    let (show_token, editing, auto_connect, form_error) =
        (form_state.show_token, form_state.editing.clone(), form_state.auto_connect, form_state.error.clone());
    let inputs = (
        form_state.port.clone(),
        form_state.label.clone(),
        form_state.address.clone(),
        form_state.host_port.clone(),
        form_state.token.clone(),
    );
    let (port_input, label_input, address_input, host_port_input, token_input) = inputs;

    // Host switch with its status line.
    let host_on = link.host_enabled;
    let link_for_switch = link.clone();
    let status = match (&listening, &host_error) {
        (_, Some(error)) => language.format(Message::CeterisLinkHostError, &[("error", error)]),
        (Some(address), None) => language.format(Message::CeterisLinkHostListening, &[("address", &address.to_string())]),
        (None, None) => String::new(),
    };
    let host_switch = h_flex()
        .gap_2()
        .child(div().text_xs().text_color(muted).child(status))
        .child(
            crate::gpui_shell::widgets::NebulaSwitch::new("ceteris-link-host")
                .checked(host_on)
                .on_click(move |checked: &bool, _, cx| set_hosting(*checked, &link_for_switch, cx)),
        );
    let host_row = pane
        .row(language.text(Message::CeterisLinkHostTitle), language.text(Message::CeterisLinkHostDescription), host_switch, cx)
        .into_any_element();

    let bind_button = |id: &'static str, label: Message, choice: BindChoice, current: &BindChoice| {
        let selected = *current == choice;
        small(id, language.text(label)).selected(selected).on_click(move |_, _, cx| {
            persist(&[(LinkSettings::BIND_KEY, choice.stored())], cx);
        })
    };
    let bind_row = pane
        .row(
            language.text(Message::CeterisLinkBindTitle),
            language.text(Message::CeterisLinkBindDescription),
            h_flex()
                .gap_1()
                .child(bind_button("ceteris-link-bind-auto", Message::CeterisLinkBindAuto, BindChoice::Auto, &link.bind))
                .child(bind_button("ceteris-link-bind-loopback", Message::CeterisLinkBindLoopback, BindChoice::Loopback, &link.bind))
                .child(bind_button("ceteris-link-bind-lan", Message::CeterisLinkBindLan, BindChoice::Lan, &link.bind)),
            cx,
        )
        .into_any_element();

    if read(&port_input, cx).is_empty() {
        set_input(&port_input, link.port.to_string(), window, cx);
    }
    let port_save = port_input.clone();
    let port_row = pane
        .row(
            language.text(Message::CeterisLinkPortTitle),
            "",
            h_flex()
                .gap_1()
                .child(div().w(px(90.0)).child(Input::new(&port_input)))
                .child(small("ceteris-link-port-save", language.text(Message::CeterisLinkHostSave)).on_click(
                    move |_, _, cx| match read(&port_save, cx).parse::<u16>() {
                        Ok(port) if port > 0 => persist(&[(LinkSettings::PORT_KEY, port.to_string())], cx),
                        _ => log::info!("link settings: ignored an invalid port"),
                    },
                )),
            cx,
        )
        .into_any_element();

    let token = link.token.0.clone();
    let shown = if token.is_empty() {
        String::new()
    } else if show_token {
        token.clone()
    } else {
        "•".repeat(12)
    };
    let copy_token = token.clone();
    let token_row = pane
        .row(
            language.text(Message::CeterisLinkTokenTitle),
            language.text(Message::CeterisLinkTokenDescription),
            h_flex()
                .gap_1()
                .child(div().font_family("monospace").text_xs().child(shown))
                .child(
                    small("ceteris-link-token-show", language.text(if show_token { Message::CeterisLinkTokenHide } else { Message::CeterisLinkTokenShow }))
                        .on_click(|_, _, cx| {
                            let form = &mut cx.global_mut::<Slot>().0;
                            form.show_token = !form.show_token;
                            cx.refresh_windows();
                        }),
                )
                .child(small("ceteris-link-token-copy", language.text(Message::CeterisLinkTokenCopy)).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_token.clone()));
                }))
                .child(small("ceteris-link-token-new", language.text(Message::CeterisLinkTokenRegenerate)).on_click(|_, _, cx| {
                    match crate::ceteris::link::crypto::generate_token() {
                        Ok(token) => persist(&[(LinkSettings::TOKEN_KEY, token)], cx),
                        Err(error) => log::error!("link settings: {error}"),
                    }
                })),
            cx,
        )
        .into_any_element();

    let client_list = if clients.is_empty() {
        v_flex().child(div().text_xs().text_color(muted).child(language.text(Message::CeterisLinkClientsNone)))
    } else {
        v_flex().gap_1().children(clients.into_iter().map(|client| {
            let id = client.id;
            h_flex()
                .gap_2()
                .child(div().text_xs().child(format!("{} ({}, {})", client.name, client.address, client.version)))
                .child(small(SharedString::from(format!("ceteris-link-kick-{id}")), language.text(Message::CeterisLinkClientKick)).on_click(
                    move |_, _, cx| link_service::service(cx).kick(id),
                ))
        }))
    };
    let clients_row = pane
        .row(language.text(Message::CeterisLinkClientsTitle), "", client_list, cx)
        .into_any_element();

    // Saved hosts.
    let mut host_rows: Vec<AnyElement> = Vec::new();
    for saved in &link.hosts {
        let id = saved.id.clone();
        let view = views.get(&id);
        let connected = link_service::service(cx).connected(&id);
        let title = if saved.label.is_empty() { saved.host.clone() } else { saved.label.clone() };
        let (connect_id, edit_id, remove_id, test_id) = (id.clone(), id.clone(), id.clone(), id.clone());
        let hosts_for_remove = link.hosts.clone();
        let edit_host = saved.clone();
        let (l, a, p, t) = (label_input.clone(), address_input.clone(), host_port_input.clone(), token_input.clone());
        let running_test = tests.get(&id).is_some_and(Option::is_none);
        let line = h_flex()
            .gap_2()
            .items_center()
            .child(div().min_w(px(160.0)).child(format!("{title}  {}:{}", saved.host, saved.port)))
            .child(div().text_xs().text_color(muted).child(state_text(view, language)))
            .child(
                small(SharedString::from(format!("ceteris-link-connect-{id}")), language.text(if connected { Message::CeterisLinkHostDisconnect } else { Message::CeterisLinkHostConnect }))
                    .on_click(move |_, _, cx| link_service::set_connected(&connect_id, !connected, cx)),
            )
            .child(
                small(SharedString::from(format!("ceteris-link-test-{id}")), language.text(if running_test { Message::CeterisLinkTestRunning } else { Message::CeterisLinkTest }))
                    .disabled(running_test)
                    .on_click(move |_, _, cx| link_service::run_test(&test_id, cx)),
            )
            .child(small(SharedString::from(format!("ceteris-link-edit-{id}")), language.text(Message::CeterisLinkHostEdit)).on_click(
                move |_, window, cx| {
                    set_input(&l, edit_host.label.clone(), window, cx);
                    set_input(&a, edit_host.host.clone(), window, cx);
                    set_input(&p, edit_host.port.to_string(), window, cx);
                    set_input(&t, edit_host.token.0.clone(), window, cx);
                    let form = &mut cx.global_mut::<Slot>().0;
                    form.editing = Some(edit_id.clone());
                    form.auto_connect = edit_host.auto_connect;
                    form.error = None;
                    cx.refresh_windows();
                },
            ))
            .child(small(SharedString::from(format!("ceteris-link-remove-{id}")), language.text(Message::CeterisLinkHostRemove)).on_click(
                move |_, _, cx| {
                    let kept: Vec<SavedHost> = hosts_for_remove.iter().filter(|h| h.id != remove_id).cloned().collect();
                    persist(&[(LinkSettings::HOSTS_KEY, format_hosts(&kept))], cx);
                },
            ));
        let mut block = v_flex().gap_1().child(line);
        if let Some(Some(result)) = tests.get(&id) {
            let tabs = view.map(|view| view.tabs.as_slice()).unwrap_or_default();
            block = block.child(test_card(&title, result, tabs, language, muted));
        }
        host_rows.push(block.into_any_element());
    }

    let editor: AnyElement = if let Some(editing) = editing {
        let field = |input: &Entity<InputState>, label: Message, width: f32| {
            v_flex()
                .gap_0p5()
                .child(div().text_xs().text_color(muted).child(language.text(label)))
                .child(div().w(px(width)).child(Input::new(input)))
        };
        let hosts = link.hosts.clone();
        let (l, a, p, t) = (label_input.clone(), address_input.clone(), host_port_input.clone(), token_input.clone());
        let save = small("ceteris-link-host-save", language.text(Message::CeterisLinkHostSave)).on_click(move |_, _, cx| {
            let port = read(&p, cx).parse::<u16>().ok().filter(|port| *port > 0);
            let (label, address, token) = (read(&l, cx), read(&a, cx), read(&t, cx));
            let Some(port) = port.filter(|_| !address.is_empty() && !token.is_empty()) else {
                let message = crate::gpui_shell::config::ui_language(cx).text(Message::CeterisLinkHostInvalid).to_owned();
                cx.global_mut::<Slot>().0.error = Some(message);
                cx.refresh_windows();
                return;
            };
            let auto_connect = cx.global::<Slot>().0.auto_connect;
            let id = if editing.is_empty() { new_host_id() } else { editing.clone() };
            let host = SavedHost { id: id.clone(), label, host: address, port, token: Secret(token), auto_connect };
            let mut list: Vec<SavedHost> = hosts.iter().filter(|h| h.id != id).cloned().collect();
            let at = hosts.iter().position(|h| h.id == id).unwrap_or(list.len());
            list.insert(at.min(list.len()), host);
            persist(&[(LinkSettings::HOSTS_KEY, format_hosts(&list))], cx);
            let form = &mut cx.global_mut::<Slot>().0;
            form.editing = None;
            form.error = None;
            cx.refresh_windows();
        });
        let cancel = small("ceteris-link-host-cancel", language.text(Message::CeterisLinkHostCancel)).on_click(|_, _, cx| {
            cx.global_mut::<Slot>().0.editing = None;
            cx.refresh_windows();
        });
        let auto = small("ceteris-link-host-auto", language.text(Message::CeterisLinkHostAuto)).selected(auto_connect).on_click(|_, _, cx| {
            let form = &mut cx.global_mut::<Slot>().0;
            form.auto_connect = !form.auto_connect;
            cx.refresh_windows();
        });
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(field(&label_input, Message::CeterisLinkHostLabel, 140.0))
                    .child(field(&address_input, Message::CeterisLinkHostAddress, 160.0))
                    .child(field(&host_port_input, Message::CeterisLinkHostPort, 80.0))
                    .child(field(&token_input, Message::CeterisLinkHostToken, 220.0)),
            )
            .child(h_flex().gap_1().child(auto).child(save).child(cancel))
            .children(form_error.map(|error| div().text_xs().text_color(cx.theme().danger).child(error)))
            .into_any_element()
    } else {
        let (l, a, p, t) = (label_input.clone(), address_input.clone(), host_port_input.clone(), token_input.clone());
        small("ceteris-link-host-add", language.text(Message::CeterisLinkHostAdd))
            .on_click(move |_, window, cx| {
                for input in [&l, &a, &t] {
                    set_input(input, String::new(), window, cx);
                }
                set_input(&p, crate::ceteris::link::DEFAULT_PORT.to_string(), window, cx);
                let form = &mut cx.global_mut::<Slot>().0;
                form.editing = Some(String::new());
                form.auto_connect = true;
                form.error = None;
                cx.refresh_windows();
            })
            .into_any_element()
    };
    let hosts_row = pane
        .row(
            language.text(Message::CeterisLinkHostsTitle),
            language.text(Message::CeterisLinkHostsDescription),
            v_flex().gap_2().children(host_rows).child(editor),
            cx,
        )
        .into_any_element();

    vec![
        pane.group(language.text(Message::CeterisLinkSection), cx)
            .child(host_row)
            .child(bind_row)
            .child(port_row)
            .child(token_row)
            .child(clients_row)
            .child(hosts_row)
            .into_any_element(),
    ]
}

fn new_host_id() -> String {
    let mut bytes = [0u8; 6];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn rate(bytes_per_second: f64) -> String {
    if bytes_per_second >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bytes_per_second / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB/s", bytes_per_second / 1024.0)
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// The result card under a host row (ADR-055).
fn test_card(
    title: &str,
    result: &Result<TestReport, String>,
    tabs: &[LinkTab],
    language: UiLanguage,
    muted: gpui::Hsla,
) -> gpui::Div {
    let mut lines: Vec<String> = vec![language.format(Message::CeterisLinkTestTitle, &[("host", title)])];
    match result {
        Err(error) => lines.push(language.format(Message::CeterisLinkTestFailed, &[("error", error)])),
        Ok(report) => {
            lines.push(match &report.path {
                Path::Direct => language.text(Message::CeterisLinkTestPathDirect).to_owned(),
                Path::Relay(relay) => language.format(Message::CeterisLinkTestPathRelay, &[("relay", relay)]),
                Path::Unknown => language.text(Message::CeterisLinkTestPathUnknown).to_owned(),
            });
            if let Some(port) = &report.port {
                lines.push(match port {
                    Ok(()) => language.text(Message::CeterisLinkTestPortOpen).to_owned(),
                    Err(error) => language.format(Message::CeterisLinkTestPortClosed, &[("error", error)]),
                });
            }
            if let Some(rtt) = &report.round_trips {
                lines.push(language.format(
                    Message::CeterisLinkTestRtt,
                    &[
                        ("median", &format!("{:.0}", rtt.median_ms)),
                        ("p95", &format!("{:.0}", rtt.p95_ms)),
                        ("jitter", &format!("{:.0}", rtt.jitter_ms)),
                        ("lost", &rtt.lost.to_string()),
                        ("count", &rtt.count.to_string()),
                    ],
                ));
            }
            if let Some(down) = report.download {
                lines.push(language.format(Message::CeterisLinkTestDown, &[("rate", &rate(down))]));
            }
            if let Some(up) = report.upload {
                lines.push(language.format(Message::CeterisLinkTestUp, &[("rate", &rate(up))]));
            }
            if let Some(on) = report.compression {
                let state = language.text(if on { Message::CeterisLinkTestOn } else { Message::CeterisLinkTestOff });
                lines.push(language.format(Message::CeterisLinkTestCompression, &[("state", state)]));
            }
            if !report.busiest.is_empty() {
                lines.push(language.text(Message::CeterisLinkTestBusyTabs).to_owned());
            }
            for traffic in &report.busiest {
                let title = tabs
                    .iter()
                    .find(|tab| tab.panes.iter().any(|pane| pane.id == traffic.pane))
                    .map_or_else(|| format!("#{}", traffic.pane), |tab| tab.title.clone());
                let row = if traffic.heavy() { Message::CeterisLinkTestTabHeavy } else { Message::CeterisLinkTestTabRow };
                lines.push(language.format(
                    row,
                    &[
                        ("title", &title),
                        ("total", &size(traffic.bytes)),
                        ("burst", &size(traffic.largest_burst)),
                        ("redraws", &traffic.redraws.to_string()),
                        ("replays", &traffic.replays.to_string()),
                    ],
                ));
            }
            let advice = if matches!(report.path, Path::Relay(_)) {
                Message::CeterisLinkTestAdviceRelay
            } else if report.round_trips.as_ref().is_some_and(|r| r.median_ms > 150.0) {
                Message::CeterisLinkTestAdviceSlow
            } else if report.busiest.iter().any(|traffic| traffic.heavy()) {
                Message::CeterisLinkTestAdviceBurst
            } else {
                Message::CeterisLinkTestAdviceGood
            };
            lines.push(language.text(advice).to_owned());
        },
    }
    v_flex()
        .gap_0p5()
        .p_2()
        .rounded(super::look::block_radius())
        .border_1()
        .border_color(muted)
        .children(lines.into_iter().map(|line| div().text_xs().child(line)))
}
