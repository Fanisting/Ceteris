# Kerberos login for SSH hosts

Some university and company servers accept only a Kerberos ticket, often followed by a second step such as Duo. Ceteris Next can log in to them from the connection window, like any other saved host. The shell, the SFTP panel and port forwarding then share that one login.

This works on macOS only so far. On other systems the connection window says so.

## Set up a host

Add two lines for the host in `~/.ssh/config`:

```
Host lab
    HostName login.example.edu
    User student
    GSSAPIAuthentication yes
    GSSAPIDelegateCredentials yes
```

The second line is optional: it forwards your ticket to the server. The host's sign-in method in Ceteris must be Auto, which is the default.

## Log in

1. Run `/usr/bin/kinit student@EXAMPLE.EDU` in a terminal to get a ticket. Use the full path, because another `kinit`, such as the one from Anaconda, may store the ticket where Ceteris cannot see it.
2. Open the host. If the server asks for a second step, a window shows its question, for example the list of Duo choices. Type the answer and press Enter.

## When it does not work

- **No ticket, or an expired one:** the message says which, and gives the `kinit` command. The server is not contacted with a login attempt in that case.
- **The server refused the ticket:** check the user name and that your account may use the host.
- **The connection drops:** a new login may ask for the second step again.

Related: [SSH login prompts](ssh-login-prompts.md), [SSH remote folders](ssh-remote-folders.md).
