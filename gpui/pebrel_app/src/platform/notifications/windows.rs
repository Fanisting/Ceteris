//! Own WinRT notification objects until their bounded retention expires.
//! A successful Show RPC alone does not keep Activated callbacks alive.
//!
//! A click only reaches the process that showed the toast. Windows keeps the
//! toast after that process ends, and a click on it then does nothing. Each
//! toast therefore carries its process id as the group, and the next start
//! removes the toasts of processes that are gone. Toasts of another running
//! instance (same app id) stay.

use std::collections::VecDeque;
use std::sync::{OnceLock, mpsc};

use ::windows::Data::Xml::Dom::XmlDocument;
use ::windows::Foundation::TypedEventHandler;
use ::windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
};
use ::windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use ::windows::core::{IInspectable, Interface};

use super::{ToastAction, ToastActivation, win};

struct Request {
    title: String,
    body: String,
    open: Option<ToastActivation>,
    actions: Vec<ToastAction>,
}

pub(super) fn enqueue(
    title: &str,
    body: &str,
    open: Option<ToastActivation>,
    actions: Vec<ToastAction>,
) {
    // Unit tests reach toast policy code; a real toast would pop on the
    // developer's desktop and register the app id in HKCU.
    if cfg!(test) {
        log::debug!("notify: test build, native toast skipped: {title}");
        let _ = (body, open, actions);
        return;
    }
    let Some(worker) = worker() else { return };
    if let Err(error) =
        worker.try_send(Request { title: title.to_owned(), body: body.to_owned(), open, actions })
    {
        log::warn!("notify: native queue unavailable: {error}");
    }
}

/// Starts the worker at app start, so dead toasts of an earlier run go away
/// before the user clicks one.
pub(super) fn start() {
    if !cfg!(test) {
        worker();
    }
}

fn worker() -> Option<&'static mpsc::SyncSender<Request>> {
    static WORKER: OnceLock<Option<mpsc::SyncSender<Request>>> = OnceLock::new();
    WORKER
        .get_or_init(|| {
            let (sender, receiver) = mpsc::sync_channel(32);
            std::thread::Builder::new()
                .name("pebrel-native-notifications".into())
                .spawn(move || run(receiver))
                .map(|_| sender)
                .map_err(|error| log::warn!("notify: could not start native worker: {error}"))
                .ok()
        })
        .as_ref()
}

const GROUP_PREFIX: &str = "ceteris-pid-";

/// The process id a toast group names; `None` for toasts of other versions.
fn group_pid(group: &str) -> Option<u32> {
    group.strip_prefix(GROUP_PREFIX)?.parse().ok()
}

fn process_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked, used and closed within this block.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let running = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        running
    }
}

/// Removes the toasts whose process has ended; see the module comment.
fn remove_dead_toasts() -> ::windows::core::Result<()> {
    let app_id = win::AUMID.into();
    let history = ToastNotificationManager::History()?;
    let mut dead = std::collections::BTreeSet::new();
    for toast in history.GetHistoryWithId(&app_id)? {
        let group = toast.Group()?.to_string();
        if group_pid(&group).is_some_and(|pid| !process_running(pid)) {
            dead.insert(group);
        }
    }
    for group in &dead {
        history.RemoveGroupWithId(&group.as_str().into(), &app_id)?;
    }
    if !dead.is_empty() {
        log::info!("notify: removed the toasts of {} ended processes", dead.len());
    }
    Ok(())
}

fn run(receiver: mpsc::Receiver<Request>) {
    // All WinRT objects live on this MTA thread; callbacks only enqueue app events.
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        log::warn!("notify: COM initialization failed: {error}");
        return;
    }
    if let Err(error) = remove_dead_toasts() {
        // Expected on the very first run, before the app id is registered.
        log::info!("notify: old toasts not checked: {error}");
    }
    let mut live = VecDeque::new();
    for request in receiver {
        match show(request) {
            Ok(notification) => {
                if live.len() == 64 {
                    live.pop_front();
                }
                live.push_back(notification);
            },
            Err(error) => log::warn!("notify: native delivery failed: {error}"),
        }
    }
    drop(live);
    unsafe { CoUninitialize() };
}

fn show(request: Request) -> ::windows::core::Result<ToastNotification> {
    win::ensure_aumid();
    let document = XmlDocument::new()?;
    document.LoadXml(&xml(&request).into())?;
    let notification = ToastNotification::CreateToastNotification(&document)?;
    notification.SetGroup(&format!("{GROUP_PREFIX}{}", std::process::id()).into())?;
    notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let argument = args
                .as_ref()
                .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
                .and_then(|args| args.Arguments().ok())
                .map(|value| value.to_string())
                .unwrap_or_default();
            if argument.is_empty() {
                if let Some(open) = &request.open {
                    open();
                }
            } else if let Some(index) =
                argument.strip_prefix("choice-").and_then(|id| id.parse::<usize>().ok())
                && let Some(action) = request.actions.get(index)
            {
                (action.activate)();
            }
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&win::AUMID.into())?.Show(&notification)?;
    Ok(notification)
}

fn xml(request: &Request) -> String {
    let mut xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>",
        escape(&request.title),
        escape(&request.body),
    );
    if let Some(path) = win::icon_path() {
        xml.push_str(&format!(
            "<image placement=\"appLogoOverride\" src=\"{}\"/>",
            escape(&path.to_string_lossy())
        ));
    }
    xml.push_str("</binding></visual>");
    if !request.actions.is_empty() {
        xml.push_str("<actions>");
        for (index, action) in request.actions.iter().take(5).enumerate() {
            xml.push_str(&format!("<action content=\"{}\" arguments=\"choice-{index}\" activationType=\"foreground\"/>", escape(&action.label)));
        }
        xml.push_str("</actions>");
    }
    xml.push_str("</toast>");
    xml
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_groups_with_a_process_id_count_as_ours() {
        assert_eq!(group_pid(&format!("{GROUP_PREFIX}42")), Some(42));
        assert_eq!(group_pid(""), None);
        assert_eq!(group_pid("other-42"), None);
        assert!(process_running(std::process::id()));
    }

    #[test]
    fn terminal_controls_and_markup_cannot_break_the_toast_document() {
        assert_eq!(escape("<tool>\u{1b}\u{0}\"&'"), "&lt;tool&gt;&quot;&amp;&apos;");
    }
}
