//! The Kerberos step (`gssapi-with-mic`) of an SSH login.
//!
//! Runs only for hosts whose SSH config says `GSSAPIAuthentication yes`. Many such servers accept
//! the ticket and then ask for a second factor, so a partial success is a normal result here and
//! the login goes on with what the server names next.

use std::sync::Arc;

use russh::client::AuthResult;
use russh::{GssapiContext, GssapiStep};

use super::{ClientSession, SessionError, SshDestination, lifecycle};
use crate::platform::gssapi::{KRB5_DER, Kerberos, SecurityContext, Step, Ticket};

/// `GSSAPIAuthentication yes` in the resolved SSH config.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GssapiConfig {
    pub(super) enabled: bool,
    /// `GSSAPIDelegateCredentials`: forward the ticket to the server.
    pub(super) delegate: bool,
}

impl GssapiConfig {
    /// Reads one `ssh -G` line; other keywords are ignored.
    pub(super) fn read(&mut self, keyword: &str, value: &str) {
        let yes = value.eq_ignore_ascii_case("yes");
        match keyword {
            "gssapiauthentication" => self.enabled = yes,
            "gssapidelegatecredentials" => self.delegate = yes,
            _ => {},
        }
    }
}

/// Why Kerberos did not log the user in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    /// This system has no provider.
    Unsupported,
    NoTicket,
    ExpiredTicket,
    /// The library failed, with its own words.
    Library(String),
    /// The server saw a valid exchange and refused it.
    Rejected,
}

#[derive(Debug)]
pub(super) enum Attempt {
    Answered(AuthResult),
    Failed(Problem),
}

fn provider() -> Option<Arc<dyn Kerberos>> {
    #[cfg(test)]
    {
        tests::provider()
    }
    #[cfg(not(test))]
    {
        crate::platform::gssapi::system()
    }
}

#[derive(Debug)]
enum BridgeError {
    Library(String),
    Ssh(russh::Error),
}

impl From<russh::Error> for BridgeError {
    fn from(error: russh::Error) -> Self {
        Self::Ssh(error)
    }
}

/// Lets russh drive a blocking security context.
struct Bridge {
    context: Option<Box<dyn SecurityContext>>,
    /// The first step runs before the server hears about Kerberos, see [`authenticate`].
    first: Option<Step>,
}

impl Bridge {
    async fn blocking<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&mut dyn SecurityContext) -> Result<T, String> + Send + 'static,
    ) -> Result<T, BridgeError> {
        let mut context =
            self.context.take().ok_or_else(|| BridgeError::Library("context lost".into()))?;
        let (context, result) = tokio::task::spawn_blocking(move || {
            let result = work(context.as_mut());
            (context, result)
        })
        .await
        .map_err(|error| BridgeError::Library(error.to_string()))?;
        self.context = Some(context);
        result.map_err(BridgeError::Library)
    }

    async fn advance(&mut self, token: Option<Vec<u8>>) -> Result<Step, BridgeError> {
        self.blocking(move |context| context.step(token.as_deref())).await
    }
}

impl GssapiContext for Bridge {
    type Error = BridgeError;

    fn mechanism(&self) -> Vec<u8> {
        KRB5_DER.to_vec()
    }

    async fn step(&mut self, token: Option<Vec<u8>>) -> Result<GssapiStep, BridgeError> {
        let step = match (token, self.first.take()) {
            (None, Some(first)) => first,
            (token, _) => self.advance(token).await?,
        };
        Ok(GssapiStep { token: step.token, established: step.established })
    }

    async fn mic(&mut self, data: Vec<u8>) -> Result<Option<Vec<u8>>, BridgeError> {
        self.blocking(move |context| context.mic(&data)).await
    }
}

/// Offers the user's ticket. An `Err` means the SSH connection itself failed.
///
/// The first token is made before the server is asked. With no usable ticket the server then
/// sees no failed attempt, which would count towards its limit.
pub(super) async fn authenticate(
    session: &mut ClientSession,
    destination: &SshDestination,
) -> Result<Attempt, SessionError> {
    let Some(kerberos) = provider() else { return Ok(Attempt::Failed(Problem::Unsupported)) };
    let (host, delegate) = (destination.host.clone(), destination.gssapi.delegate);
    let prepared = lifecycle::authentication("Kerberos ticket", async {
        tokio::task::spawn_blocking(move || {
            let mut context = kerberos.context(&host, delegate).map_err(Problem::Library)?;
            match context.step(None) {
                Ok(first) => Ok((context, first)),
                Err(error) => Err(match kerberos.ticket() {
                    Ticket::Missing => Problem::NoTicket,
                    Ticket::Expired => Problem::ExpiredTicket,
                    Ticket::Valid => Problem::Library(error),
                }),
            }
        })
        .await
    })
    .await?;
    let (context, first) = match prepared {
        Ok(prepared) => prepared,
        Err(problem) => {
            log::info!("Kerberos login to {} not possible: {problem:?}", destination.host);
            return Ok(Attempt::Failed(problem));
        },
    };
    let mut bridge = Bridge { context: Some(context), first: Some(first) };
    let answer = lifecycle::authentication("Kerberos authentication", async {
        Ok::<_, SessionError>(
            session.authenticate_gssapi_with_mic(&destination.user, &mut bridge).await,
        )
    })
    .await?;
    match answer {
        Ok(result) => Ok(Attempt::Answered(result)),
        Err(BridgeError::Library(error)) => Ok(Attempt::Failed(Problem::Library(error))),
        Err(BridgeError::Ssh(error)) => Err(error.into()),
    }
}

/// What the user can do about `problem`.
pub(super) fn explain(problem: &Problem, user: &str, language: crate::i18n::UiLanguage) -> String {
    let kinit = || {
        let command = format!("/usr/bin/kinit {user}@REALM");
        match language {
            crate::i18n::UiLanguage::ZhCn => format!(
                "请在终端运行 {command}（把 REALM 换成你的 Kerberos 域）后重试。请使用 /usr/bin/kinit：其他 kinit（例如 Anaconda 自带的）可能把票据存到 Ceteris 看不到的位置。"
            ),
            _ => format!(
                "Run {command} in a terminal, with your Kerberos realm in place of REALM, then retry. \
                 Use /usr/bin/kinit: another kinit, such as Anaconda's, may store the ticket where \
                 Ceteris cannot see it."
            ),
        }
    };
    match problem {
        Problem::NoTicket => format!(
            "{}{}",
            language.pick(
                "此主机需要 Kerberos 认证，但没有找到票据。",
                "This host needs Kerberos authentication and no ticket was found. ",
            ),
            kinit()
        ),
        Problem::ExpiredTicket => format!(
            "{}{}",
            language.pick(
                "此主机需要 Kerberos 认证，但票据已过期。",
                "This host needs Kerberos authentication and your ticket has expired. ",
            ),
            kinit()
        ),
        Problem::Unsupported => language
            .pick(
                "此主机需要 Kerberos 认证，Ceteris 目前只在 macOS 上支持。请在本地终端标签页中使用 ssh 命令。",
                "This host needs Kerberos authentication, which Ceteris supports only on macOS so far. \
                 Use the ssh command in a local terminal tab.",
            )
            .to_owned(),
        Problem::Rejected => language
            .pick(
                "服务器拒绝了你的 Kerberos 票据。请确认用户名正确，且该账号可以登录此主机。",
                "The server refused your Kerberos ticket. Kerberos authentication needs the right user \
                 name and an account that may use this host.",
            )
            .to_owned(),
        Problem::Library(error) => {
            format!("{}{error}", language.pick("Kerberos 认证失败：", "Kerberos authentication failed: "))
        },
    }
}

#[cfg(test)]
mod tests;
