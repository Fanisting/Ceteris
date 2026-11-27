use std::borrow::Cow;
use std::io;

/// Credential Manager / Keychain service for every Ceteris secret. Targets
/// carry the `CeterisNext/` prefix so they never collide with entries written
/// by Pebrel, Nebula or the Electron build; their entries are never read.
pub const SERVICE: &str = "CeterisNext";

struct CredentialIdentity<'a> {
    service: &'static str,
    target: Cow<'a, str>,
}

impl<'a> CredentialIdentity<'a> {
    fn current(target: &'a str) -> Self {
        Self { service: SERVICE, target: Cow::Borrowed(target) }
    }
}

pub fn load(target: &str) -> io::Result<Option<Vec<u8>>> {
    load_with(target, load_at)
}

fn load_with(
    target: &str,
    mut load: impl FnMut(&CredentialIdentity<'_>) -> io::Result<Option<Vec<u8>>>,
) -> io::Result<Option<Vec<u8>>> {
    load(&CredentialIdentity::current(target))
}

pub fn store(target: &str, secret: &[u8]) -> io::Result<()> {
    store_with_username(target, SERVICE, secret)
}

pub fn store_with_username(target: &str, username: &str, secret: &[u8]) -> io::Result<()> {
    store_at(&CredentialIdentity::current(target), username, secret)
}

pub fn delete(target: &str) -> io::Result<()> {
    delete_with(target, delete_at)
}

fn delete_with(
    target: &str,
    mut delete: impl FnMut(&CredentialIdentity<'_>) -> io::Result<()>,
) -> io::Result<()> {
    delete(&CredentialIdentity::current(target))
}

pub fn can_store() -> bool {
    #[cfg(any(windows, target_os = "macos"))]
    {
        true
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        secret_tool().is_some()
    }
}

#[cfg(windows)]
fn load_at(identity: &CredentialIdentity<'_>) -> io::Result<Option<Vec<u8>>> {
    crate::ssh_credentials::windows_store::load_secret(&identity.target)
}

#[cfg(windows)]
fn store_at(identity: &CredentialIdentity<'_>, username: &str, secret: &[u8]) -> io::Result<()> {
    crate::ssh_credentials::windows_store::save_secret(&identity.target, username, secret)
}

#[cfg(windows)]
fn delete_at(identity: &CredentialIdentity<'_>) -> io::Result<()> {
    crate::ssh_credentials::windows_store::delete_secret(&identity.target)
}

#[cfg(target_os = "macos")]
fn load_at(identity: &CredentialIdentity<'_>) -> io::Result<Option<Vec<u8>>> {
    match security_framework::passwords::get_generic_password(identity.service, &identity.target) {
        Ok(secret) => Ok(Some(secret)),
        Err(error) if error.code() == -25300 => Ok(None),
        Err(error) => Err(io::Error::other(format!("Keychain: {error}"))),
    }
}

#[cfg(target_os = "macos")]
fn store_at(identity: &CredentialIdentity<'_>, _username: &str, secret: &[u8]) -> io::Result<()> {
    security_framework::passwords::set_generic_password(identity.service, &identity.target, secret)
        .map_err(|error| io::Error::other(format!("Keychain: {error}")))
}

#[cfg(target_os = "macos")]
fn delete_at(identity: &CredentialIdentity<'_>) -> io::Result<()> {
    match security_framework::passwords::delete_generic_password(identity.service, &identity.target)
    {
        Ok(()) => Ok(()),
        Err(error) if error.code() == -25300 => Ok(()),
        Err(error) => Err(io::Error::other(format!("Keychain: {error}"))),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn secret_tool() -> Option<std::path::PathBuf> {
    ["/usr/bin/secret-tool", "/bin/secret-tool"]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|path| path.is_file())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn invoke(
    operation: &str,
    identity: &CredentialIdentity<'_>,
    secret: Option<&[u8]>,
) -> io::Result<std::process::Output> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let program = secret_tool().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "Install libsecret-tools and enable a Secret Service keyring to save credentials",
        )
    })?;
    let mut command = Command::new(program);
    command.arg(operation);
    if operation == "store" {
        command.arg("--label=Ceteris SSH");
    }
    let mut child = command
        .args(["application", identity.service, "target", &identity.target])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(secret) = secret {
        if let Err(error) = child.stdin.take().unwrap().write_all(secret) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    } else {
        drop(child.stdin.take());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "Secret Service did not respond"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn load_at(identity: &CredentialIdentity<'_>) -> io::Result<Option<Vec<u8>>> {
    if !can_store() {
        return Ok(None);
    }
    let output = invoke("lookup", identity, None)?;
    if !output.status.success() {
        return Ok(None);
    }
    let mut value = output.stdout;
    if value.last() == Some(&b'\n') {
        value.pop();
    }
    Ok(Some(value))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn store_at(identity: &CredentialIdentity<'_>, _username: &str, secret: &[u8]) -> io::Result<()> {
    if !valid_secret(secret) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Credentials must be at most 4096 bytes and contain no NUL or line breaks",
        ));
    }
    if invoke("store", identity, Some(secret))?.status.success() {
        Ok(())
    } else {
        Err(io::Error::other("Secret Service could not save the credential"))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn delete_at(identity: &CredentialIdentity<'_>) -> io::Result<()> {
    let output = invoke("clear", identity, None)?;
    if output.status.success() || output.status.code() == Some(1) {
        Ok(())
    } else {
        Err(io::Error::other("Secret Service could not remove the credential"))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn valid_secret(secret: &[u8]) -> bool {
    secret.len() <= 4096 && !secret.iter().any(|byte| matches!(*byte, 0 | b'\n' | b'\r'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[cfg(target_os = "macos")]
    #[test]
    fn keychain_secret_survives_a_process_boundary_and_is_removed() {
        const CHILD_TARGET: &str = "CETERIS_TEST_KEYCHAIN_TARGET";
        const PREFIX: &str = "CeterisNext/Test/BackupKeychain/";
        const SECRET: &str = "synthetic backup secret \u{53e3}\u{4ee4}";
        if let Ok(target) = std::env::var(CHILD_TARGET) {
            assert!(target.starts_with(PREFIX));
            assert_eq!(load(&target).unwrap().as_deref(), Some(SECRET.as_bytes()));
            return;
        }

        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = delete(&self.0);
            }
        }

        let nonce =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        for username in ["webdav-user", "s3-access-key"] {
            // 唯一测试命名空间避免触碰用户备份凭据；子进程读回排除内存假存储。
            let target = format!("{PREFIX}{}-{nonce}/{username}", std::process::id());
            assert_eq!(load(&target).unwrap(), None);
            let cleanup = Cleanup(target.clone());
            store_with_username(&target, username, SECRET.as_bytes()).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "platform::credentials::tests::keychain_secret_survives_a_process_boundary_and_is_removed",
                    "--nocapture",
                ])
                .env(CHILD_TARGET, &target)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "Keychain reader failed: {} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
            delete(&target).unwrap();
            assert_eq!(load(&target).unwrap(), None);
            drop(cleanup);
        }
    }

    fn key(identity: &CredentialIdentity<'_>) -> (String, String) {
        (identity.service.to_owned(), identity.target.to_string())
    }

    #[test]
    fn ceteris_targets_never_read_pebrel_or_nebula_entries() {
        let target = "CeterisNext/SSH/user@host";
        assert_eq!(
            key(&CredentialIdentity::current(target)),
            ("CeterisNext".into(), "CeterisNext/SSH/user@host".into())
        );
        let stored = HashMap::from([
            (("Pebrel".into(), "Pebrel/SSH/user@host".into()), b"pebrel".to_vec()),
            (("Nebula".into(), "Nebula/SSH/user@host".into()), b"nebula".to_vec()),
        ]);
        let mut reads = Vec::new();
        let secret = load_with(target, |identity| {
            reads.push(key(identity));
            Ok(stored.get(&key(identity)).cloned())
        })
        .unwrap();
        assert_eq!(secret, None);
        assert_eq!(reads, [("CeterisNext".into(), "CeterisNext/SSH/user@host".into())]);
    }

    #[test]
    fn deleting_touches_only_the_ceteris_entry() {
        let mut removed = Vec::new();
        delete_with("CeterisNext/AI/provider", |identity| {
            removed.push(key(identity));
            Ok(())
        })
        .unwrap();
        assert_eq!(removed, [("CeterisNext".into(), "CeterisNext/AI/provider".into())]);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn secret_tool_never_silently_truncates_a_credential() {
        assert!(super::valid_secret("口令 with spaces".as_bytes()));
        for secret in [&b"line\nbreak"[..], &b"carriage\rreturn"[..], &b"nul\0byte"[..]] {
            assert!(!super::valid_secret(secret));
        }
        assert!(!super::valid_secret(&vec![b'x'; 4097]));
    }
}
