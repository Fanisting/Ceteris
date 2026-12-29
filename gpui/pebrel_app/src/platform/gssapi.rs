//! Kerberos through the system's GSSAPI library, for SSH servers that need it.
//!
//! macOS uses Apple's GSS framework, the library behind `/usr/bin/ssh`, so both see the tickets
//! `/usr/bin/kinit` stores. Other systems have no provider yet. Which hosts use Kerberos, and in
//! what order, belongs to `ssh_session`; this file owns no SSH connection.

/// One step of a security context: the token for the server and whether this side is done.
#[derive(Debug, Default)]
pub(crate) struct Step {
    pub token: Option<Vec<u8>>,
    pub established: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ticket {
    Valid,
    Missing,
    Expired,
}

/// Calls may contact the Kerberos server and block, so run them off the async threads.
pub(crate) trait SecurityContext: Send {
    fn step(&mut self, token: Option<&[u8]>) -> Result<Step, String>;
    /// `None` when the context has no integrity protection.
    fn mic(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>, String>;
}

pub(crate) trait Kerberos: Send + Sync {
    /// State of the user's default ticket.
    fn ticket(&self) -> Ticket;
    /// Context for the `host` service on `host`; `delegate` forwards the ticket to it.
    fn context(&self, host: &str, delegate: bool) -> Result<Box<dyn SecurityContext>, String>;
}

/// The system's provider; `None` where Ceteris cannot use Kerberos yet.
pub(crate) fn system() -> Option<std::sync::Arc<dyn Kerberos>> {
    #[cfg(target_os = "macos")]
    return Some(std::sync::Arc::new(macos::Gss));
    #[cfg(not(target_os = "macos"))]
    None
}

/// Kerberos 5 (1.2.840.113554.1.2.2), DER encoded with tag and length, as SSH sends it.
pub(crate) const KRB5_DER: [u8; 11] =
    [0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x12, 0x01, 0x02, 0x02];

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    use super::{KRB5_DER, Kerberos, SecurityContext, Step, Ticket};

    type Major = u32;

    // Apple's header packs these structs to two bytes on Intel only. The test below checks the
    // layout against the header of the SDK in use.
    #[cfg_attr(target_arch = "x86_64", repr(C, packed(2)))]
    #[cfg_attr(not(target_arch = "x86_64"), repr(C))]
    pub(super) struct Oid {
        pub(super) length: u32,
        pub(super) elements: *const c_void,
    }

    #[repr(C)]
    struct OidSet {
        count: usize,
        elements: *const Oid,
    }

    #[repr(C)]
    struct Buffer {
        length: usize,
        value: *mut c_void,
    }

    impl Buffer {
        fn empty() -> Self {
            Self { length: 0, value: null_mut() }
        }

        fn borrowed(bytes: &[u8]) -> Self {
            Self { length: bytes.len(), value: bytes.as_ptr() as *mut c_void }
        }

        /// Copies a buffer the library allocated and frees it.
        fn take(mut self) -> Vec<u8> {
            if self.value.is_null() {
                return Vec::new();
            }
            // SAFETY: the library filled both fields, and the buffer is released exactly once.
            unsafe {
                let bytes = std::slice::from_raw_parts(self.value.cast::<u8>(), self.length);
                let copy = bytes.to_vec();
                gss_release_buffer(&mut 0, &mut self);
                copy
            }
        }
    }

    #[link(name = "GSS", kind = "framework")]
    unsafe extern "C" {
        fn gss_import_name(
            minor: *mut u32,
            text: *const Buffer,
            kind: *const Oid,
            name: *mut *mut c_void,
        ) -> Major;
        fn gss_release_name(minor: *mut u32, name: *mut *mut c_void) -> Major;
        fn gss_release_buffer(minor: *mut u32, buffer: *mut Buffer) -> Major;
        fn gss_acquire_cred(
            minor: *mut u32,
            name: *mut c_void,
            seconds: u32,
            mechanisms: *const OidSet,
            usage: i32,
            credential: *mut *mut c_void,
            actual: *mut *mut c_void,
            seconds_left: *mut u32,
        ) -> Major;
        fn gss_release_cred(minor: *mut u32, credential: *mut *mut c_void) -> Major;
        fn gss_init_sec_context(
            minor: *mut u32,
            credential: *mut c_void,
            context: *mut *mut c_void,
            name: *mut c_void,
            mechanism: *const Oid,
            flags: u32,
            seconds: u32,
            bindings: *mut c_void,
            input: *const Buffer,
            actual: *mut *mut c_void,
            output: *mut Buffer,
            actual_flags: *mut u32,
            seconds_left: *mut u32,
        ) -> Major;
        fn gss_delete_sec_context(
            minor: *mut u32,
            context: *mut *mut c_void,
            output: *mut Buffer,
        ) -> Major;
        fn gss_get_mic(
            minor: *mut u32,
            context: *mut c_void,
            quality: u32,
            message: *const Buffer,
            mic: *mut Buffer,
        ) -> Major;
        fn gss_display_status(
            minor: *mut u32,
            status: u32,
            kind: i32,
            mechanism: *const Oid,
            more: *mut u32,
            text: *mut Buffer,
        ) -> Major;
    }

    const INITIATE: i32 = 1;
    const DELEGATE: u32 = 1;
    const MUTUAL: u32 = 2;
    const INTEGRITY: u32 = 32;
    const CONTINUE_NEEDED: Major = 1;
    const CREDENTIALS_EXPIRED: Major = 11;
    /// GSS_C_NT_HOSTBASED_SERVICE, 1.2.840.113554.1.2.1.4.
    const HOST_SERVICE: [u8; 10] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x12, 0x01, 0x02, 0x01, 0x04];

    fn krb5() -> Oid {
        // The library wants the OID without its DER tag and length.
        Oid { length: 9, elements: KRB5_DER[2..].as_ptr().cast() }
    }

    /// Calling and routine errors live in the upper half; the lower half is informational.
    fn failed(major: Major) -> bool {
        major & 0xffff_0000 != 0
    }

    fn describe(major: Major, minor: u32) -> String {
        let mechanism = krb5();
        let mut lines = Vec::new();
        for (status, kind) in [(major, 1), (minor, 2)] {
            let mut more = 0;
            for _ in 0..4 {
                let mut text = Buffer::empty();
                // SAFETY: every pointer is a valid local, and `take` frees the text.
                let result = unsafe {
                    gss_display_status(&mut 0, status, kind, &mechanism, &mut more, &mut text)
                };
                let text = String::from_utf8_lossy(&text.take()).trim().to_owned();
                if !text.is_empty() && !lines.contains(&text) {
                    lines.push(text);
                }
                if failed(result) || more == 0 {
                    break;
                }
            }
        }
        lines.join("; ")
    }

    pub(super) struct Gss;

    impl Kerberos for Gss {
        fn ticket(&self) -> Ticket {
            let mechanism = krb5();
            let wanted = OidSet { count: 1, elements: &mechanism };
            let (mut minor, mut credential, mut seconds) = (0, null_mut(), 0);
            // SAFETY: the inputs outlive the call and the credential is released below.
            let major = unsafe {
                gss_acquire_cred(
                    &mut minor,
                    null_mut(),
                    u32::MAX,
                    &wanted,
                    INITIATE,
                    &mut credential,
                    null_mut(),
                    &mut seconds,
                )
            };
            if !credential.is_null() {
                // SAFETY: acquired above and released once.
                unsafe { gss_release_cred(&mut 0, &mut credential) };
            }
            if failed(major) {
                log::debug!("no Kerberos ticket: {}", describe(major, minor));
                return if (major >> 16) & 0xff == CREDENTIALS_EXPIRED {
                    Ticket::Expired
                } else {
                    Ticket::Missing
                };
            }
            if seconds == 0 { Ticket::Expired } else { Ticket::Valid }
        }

        fn context(&self, host: &str, delegate: bool) -> Result<Box<dyn SecurityContext>, String> {
            let service = format!("host@{host}");
            let kind =
                Oid { length: HOST_SERVICE.len() as u32, elements: HOST_SERVICE.as_ptr().cast() };
            let (mut minor, mut name) = (0, null_mut());
            // SAFETY: the inputs outlive the call; `Context` releases the name.
            let major = unsafe {
                gss_import_name(&mut minor, &Buffer::borrowed(service.as_bytes()), &kind, &mut name)
            };
            if failed(major) {
                return Err(describe(major, minor));
            }
            Ok(Box::new(Context { name, handle: null_mut(), delegate, integrity: false }))
        }
    }

    struct Context {
        name: *mut c_void,
        handle: *mut c_void,
        delegate: bool,
        integrity: bool,
    }

    // SAFETY: the library's objects are not tied to a thread, and `&mut self` keeps calls serial.
    unsafe impl Send for Context {}

    impl SecurityContext for Context {
        fn step(&mut self, token: Option<&[u8]>) -> Result<Step, String> {
            let mechanism = krb5();
            let input = token.map(Buffer::borrowed);
            let mut output = Buffer::empty();
            let (mut minor, mut flags) = (0, 0);
            let wanted = MUTUAL | INTEGRITY | if self.delegate { DELEGATE } else { 0 };
            // SAFETY: the inputs outlive the call, the library owns `handle`, and `take` frees
            // the output.
            let major = unsafe {
                gss_init_sec_context(
                    &mut minor,
                    null_mut(),
                    &mut self.handle,
                    self.name,
                    &mechanism,
                    wanted,
                    0,
                    null_mut(),
                    input.as_ref().map_or(null(), |input| input),
                    null_mut(),
                    &mut output,
                    &mut flags,
                    null_mut(),
                )
            };
            let token = output.take();
            if failed(major) {
                return Err(describe(major, minor));
            }
            self.integrity = flags & INTEGRITY != 0;
            Ok(Step {
                token: (!token.is_empty()).then_some(token),
                established: major & CONTINUE_NEEDED == 0,
            })
        }

        fn mic(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>, String> {
            if !self.integrity {
                return Ok(None);
            }
            let (mut minor, mut mic) = (0, Buffer::empty());
            // SAFETY: the context is established, the input outlives the call, and `take` frees
            // the result.
            let major = unsafe {
                gss_get_mic(&mut minor, self.handle, 0, &Buffer::borrowed(data), &mut mic)
            };
            let mic = mic.take();
            if failed(major) { Err(describe(major, minor)) } else { Ok(Some(mic)) }
        }
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: both were created by the library for this value and are released once.
            unsafe {
                if !self.handle.is_null() {
                    gss_delete_sec_context(&mut 0, &mut self.handle, null_mut());
                }
                gss_release_name(&mut 0, &mut self.name);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Asks the SDK's own header, so a wrong struct layout or constant fails here and not as
        /// a crash during a login.
        #[test]
        fn structs_and_constants_match_the_system_header() {
            let directory = tempfile::tempdir().unwrap();
            let source = directory.path().join("layout.c");
            let program = directory.path().join("layout");
            std::fs::write(
                &source,
                r#"#include <GSS/GSS.h>
#include <stddef.h>
#include <stdio.h>
int main(void) {
    printf("%zu %zu %zu %zu %zu %zu %u %u %u %u %u %d", sizeof(gss_OID_desc),
        offsetof(gss_OID_desc, elements), sizeof(gss_buffer_desc),
        offsetof(gss_buffer_desc, value), sizeof(gss_OID_set_desc),
        offsetof(gss_OID_set_desc, elements), (unsigned)GSS_C_DELEG_FLAG,
        (unsigned)GSS_C_MUTUAL_FLAG, (unsigned)GSS_C_INTEG_FLAG, (unsigned)GSS_S_CONTINUE_NEEDED,
        (unsigned)(GSS_S_CREDENTIALS_EXPIRED >> 16), (int)GSS_C_INITIATE);
    return 0;
}
"#,
            )
            .unwrap();
            let built = std::process::Command::new("/usr/bin/cc")
                .args(["-framework", "GSS", "-w", "-o"])
                .args([&program, &source])
                .output()
                .unwrap();
            assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
            let header = std::process::Command::new(&program).output().unwrap().stdout;
            use std::mem::{offset_of, size_of};
            let ours = format!(
                "{} {} {} {} {} {} {DELEGATE} {MUTUAL} {INTEGRITY} {CONTINUE_NEEDED} \
                 {CREDENTIALS_EXPIRED} {INITIATE}",
                size_of::<Oid>(),
                offset_of!(Oid, elements),
                size_of::<Buffer>(),
                offset_of!(Buffer, value),
                size_of::<OidSet>(),
                offset_of!(OidSet, elements),
            );
            assert_eq!(String::from_utf8_lossy(&header), ours);
        }

        /// Real library calls. A test machine has no ticket, and no server is contacted for the
        /// reserved `.invalid` name.
        #[test]
        fn without_a_ticket_the_system_library_reports_a_readable_error() {
            assert_ne!(Gss.ticket(), Ticket::Valid, "this test needs a machine without a ticket");
            let mut context = Gss.context("host.invalid", true).unwrap();
            let error = context.step(None).unwrap_err();
            assert!(!error.is_empty());
            println!("GSS says: {error}");
        }
    }
}
