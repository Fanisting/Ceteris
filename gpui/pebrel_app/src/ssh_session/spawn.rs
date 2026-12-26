//! Entry points that start an SSH pane on the shared SSH runtime.
//!
//! [`SshStart`] bundles how the remote shell starts, so a new start option
//! (the Ceteris folder prelude, the window that owns the login prompts) does
//! not change every function on the way to `lifecycle::run`.
//!
//! Do not resolve addresses or authenticate here; that runs inside
//! `lifecycle::run` on the runtime, never on the caller's thread.

use std::io;
use std::sync::Arc;

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::event_loop::EventLoopSender;
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Term;

use super::{ResumeTarget, SshEventHost, lifecycle, runtime};

/// How a pane's remote shell starts.
#[derive(Clone, Debug, Default)]
pub struct SshStart {
    /// Remote cwd inherited by duplicate tab or reconnect (absolute only).
    pub cwd: Option<String>,
    /// tmux pane to reattach after a reconnect.
    pub resume_target: Option<ResumeTarget>,
    /// Shell text run before the login shell starts (a Ceteris folder's
    /// `cd` and tmux step, `ceteris::remote_launch::prelude`). POSIX hosts
    /// only; ignored when a resume target reattaches the pane.
    pub prelude: Option<String>,
    /// Window and kind of work that may show login prompts.
    pub origin: crate::ssh_prompt::PromptOrigin,
}

/// 启动 SSH Pane。地址解析和认证在共享 Runtime 中执行，避免阻塞窗口线程。
pub fn spawn_session<H: SshEventHost>(
    destination: String,
    initial_size: WindowSize,
    terminal: Arc<FairMutex<Term<H>>>,
    event_proxy: H,
) -> io::Result<EventLoopSender> {
    spawn_session_at(destination, None, initial_size, terminal, event_proxy)
}

/// Start an SSH pane and optionally move its fresh interactive shell to a
/// known remote working directory. The directory is sent only after the shell
/// channel is ready; it never participates in address parsing or authentication.
pub fn spawn_session_at<H: SshEventHost>(
    destination: String,
    initial_remote_cwd: Option<String>,
    initial_size: WindowSize,
    terminal: Arc<FairMutex<Term<H>>>,
    event_proxy: H,
) -> io::Result<EventLoopSender> {
    let start = SshStart { cwd: initial_remote_cwd, ..SshStart::default() };
    spawn_session_resuming(destination, start, initial_size, terminal, event_proxy)
}

pub fn spawn_session_resuming<H: SshEventHost>(
    destination: String,
    start: SshStart,
    initial_size: WindowSize,
    terminal: Arc<FairMutex<Term<H>>>,
    event_proxy: H,
) -> io::Result<EventLoopSender> {
    let (sender, receiver) = EventLoopSender::standalone()?;
    let origin = start.origin;
    let link_key = Arc::as_ptr(&terminal) as usize;
    let session = crate::ssh_prompt::with_origin(
        origin,
        lifecycle::run(destination, start, initial_size, terminal, event_proxy, receiver),
    );
    runtime()?.spawn(async move {
        session.await;
        crate::ceteris::link::panes::release_ssh(link_key);
    });
    Ok(sender)
}
