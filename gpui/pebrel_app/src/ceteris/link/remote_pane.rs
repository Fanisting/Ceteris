//! A terminal session whose transport is a Ceteris Link connection: the
//! client side of one remote pane.
//!
//! Like `serial_session.rs`, there is no PTY. Host output arrives on the
//! connection's reader thread through [`PaneSink`] and is parsed into the
//! local `Term`; keys and resizes from the view arrive as `Msg` on the usual
//! channel and go to the host. Because the bytes are parsed here, selection,
//! scrollback, search and the wheel all stay local (ADR-047 item 11).
//!
//! The grid follows the host PTY: a screen or `pane-size` from the host
//! resizes it. The view's own resizes are sent to the host, which resizes the
//! PTY and the program redraws.
//!
//! Do not decide here what is typed (type ahead lives in the view); this file
//! only carries bytes.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pebrel_terminal::event::{Event as TerminalEvent, EventListener};
use pebrel_terminal::event_loop::{EventLoopSender, Msg, StreamProcessor};
use pebrel_terminal::grid::Dimensions;
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Term;

use super::client::PaneSink;
use super::connections;

struct Grid(u16, u16);

impl Dimensions for Grid {
    fn total_lines(&self) -> usize {
        self.1 as usize
    }
    fn screen_lines(&self) -> usize {
        self.1 as usize
    }
    fn columns(&self) -> usize {
        self.0 as usize
    }
}

struct TermSink<H: EventListener> {
    terminal: Arc<FairMutex<Term<H>>>,
    proxy: H,
    stream: Mutex<StreamProcessor>,
    gone_text: String,
    gone: Arc<AtomicBool>,
    host: String,
    remote: u64,
    local: u64,
    /// The size the view last asked for; the host adopts it after a screen.
    view_size: Mutex<(u16, u16)>,
}

impl<H: EventListener + Send + Sync> TermSink<H> {
    fn feed(&self, bytes: &[u8]) {
        let mut stream = self.stream.lock().unwrap_or_else(|p| p.into_inner());
        stream.feed(&mut *self.terminal.lock(), &self.proxy, bytes);
        self.proxy.send_event(TerminalEvent::Wakeup);
    }

    fn resize_grid(&self, cols: u16, rows: u16) {
        if cols == 0 || rows == 0 {
            return;
        }
        let mut term = self.terminal.lock();
        let grid = term.grid();
        if grid.columns() != cols as usize || grid.screen_lines() != rows as usize {
            term.resize(Grid(cols, rows));
        }
    }
}

impl<H: EventListener + Send + Sync> PaneSink for TermSink<H> {
    fn attached(&self, screen: Option<&[u8]>, cols: u16, rows: u16) {
        if let Some(screen) = screen {
            self.resize_grid(cols, rows);
            // A fresh parser: the old one may sit inside an unfinished sequence.
            *self.stream.lock().unwrap_or_else(|p| p.into_inner()) = StreamProcessor::default();
            self.feed(screen);
            // The screen came at the host PTY's size; ask for the view's size
            // so the program redraws for this pane.
            let wanted = *self.view_size.lock().unwrap_or_else(|p| p.into_inner());
            if wanted != (cols, rows)
                && let Some(connection) = connections::get(&self.host)
            {
                connection.resize(self.remote, wanted.0, wanted.1);
            }
        }
    }

    fn output(&self, bytes: &[u8]) {
        // Before the feed: the redraw it triggers must not show the guess and
        // the echo side by side.
        super::local_echo::note_output(self.local, bytes);
        self.feed(bytes);
    }

    fn size(&self, cols: u16, rows: u16) {
        self.resize_grid(cols, rows);
        self.proxy.send_event(TerminalEvent::Wakeup);
    }

    fn gone(&self) {
        self.gone.store(true, Ordering::Release);
        self.feed(format!("\r\n\x1b[2m{}\x1b[0m\r\n", self.gone_text).as_bytes());
        self.terminal.lock().exit();
    }
}

/// What a remote pane needs to start.
pub(crate) struct RemotePane<'a> {
    /// Saved host id.
    pub host: &'a str,
    /// Pane id on the host.
    pub remote: u64,
    /// The local pane id of the view showing it.
    pub local: u64,
    /// Shown in the terminal when the host closes the pane.
    pub gone_text: String,
    /// The view's grid at spawn.
    pub cols: u16,
    pub rows: u16,
}

/// Starts streaming `pane.remote` into `terminal`. Fails when the host is not
/// connected; the caller shows that in the pane.
pub(crate) fn spawn_session<H>(
    pane: RemotePane<'_>,
    terminal: Arc<FairMutex<Term<H>>>,
    proxy: H,
) -> io::Result<EventLoopSender>
where
    H: EventListener + Clone + Send + Sync + 'static,
{
    connections::get(pane.host).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotConnected,
            format!(
                "Ceteris Link: host {} is not connected. Connect it from the title bar badge or \
                 Settings, then open the tab again.",
                pane.host
            ),
        )
    })?;
    let (sender, receiver) = EventLoopSender::standalone()?;
    let gone = Arc::new(AtomicBool::new(false));
    let sink = Arc::new(TermSink {
        terminal: Arc::clone(&terminal),
        proxy: proxy.clone(),
        stream: Mutex::new(StreamProcessor::default()),
        gone_text: pane.gone_text,
        gone: Arc::clone(&gone),
        host: pane.host.to_owned(),
        remote: pane.remote,
        local: pane.local,
        view_size: Mutex::new((pane.cols, pane.rows)),
    });
    connections::mark_remote(pane.local, pane.host, pane.remote);
    let registered: Arc<dyn PaneSink> = sink.clone();
    connections::subscribe(pane.host, pane.remote, Arc::clone(&registered));
    let (host, remote, local) = (pane.host.to_owned(), pane.remote, pane.local);
    std::thread::Builder::new().name("ceteris-link-pane".into()).spawn(move || {
        let mut held: Option<Msg> = None;
        loop {
            let next = match held.take() {
                Some(msg) => Ok(msg),
                None => receiver.recv_timeout(Duration::from_millis(250)),
            };
            match next {
                Ok(Msg::Input(bytes)) if !bytes.is_empty() => {
                    // Wheel steps and keys queued behind this one go in the same
                    // message (ADR-047 item 11): one round trip, not one per step.
                    let mut batch = bytes.into_owned();
                    while let Ok(more) = receiver.try_recv() {
                        match more {
                            Msg::Input(more) => batch.extend_from_slice(&more),
                            other => {
                                held = Some(other);
                                break;
                            },
                        }
                    }
                    // The connection may have been replaced by a reconnect from
                    // the settings page; always look it up by host.
                    let sent = connections::get(&host).is_some_and(|c| c.input(remote, batch));
                    if !sent {
                        log::info!("link pane {local}: input dropped, host {host} not connected");
                    }
                },
                Ok(Msg::Input(_)) => {},
                Ok(Msg::Resize(size)) => {
                    *sink.view_size.lock().unwrap_or_else(|p| p.into_inner()) = (size.num_cols, size.num_lines);
                    sink.resize_grid(size.num_cols, size.num_lines);
                    sink.stream.lock().unwrap_or_else(|p| p.into_inner()).resize(size);
                    if let Some(connection) = connections::get(&host) {
                        connection.resize(remote, size.num_cols, size.num_lines);
                    }
                },
                Ok(Msg::ResizeGrid(size)) => {
                    sink.resize_grid(size.num_cols, size.num_lines);
                    sink.proxy.send_event(TerminalEvent::Wakeup);
                },
                Ok(Msg::CellMetrics(size)) => {
                    sink.stream.lock().unwrap_or_else(|p| p.into_inner()).resize(size);
                },
                Ok(Msg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    if gone.load(Ordering::Acquire) {
                        break;
                    }
                },
            }
        }
        connections::unsubscribe(&host, remote, &registered);
        connections::unmark_remote(local);
        super::local_echo::forget(local);
    })?;
    Ok(sender)
}

