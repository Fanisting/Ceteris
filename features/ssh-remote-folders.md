# SSH profiles and remote folders

You can save SSH servers as profiles in Settings under Remote. Ceteris reads your existing ssh config, so hosts you already use appear without retyping.

Add a folder on a server to the same sidebar list as your local folders. Its label shows the profile and the remote path. A tab opened there is a normal terminal connected to that server.

When you add a remote folder, you can browse the server's directories instead of typing the path. If the server cannot be reached, you can still type it.

Each host can have a default folder. In Ceteris Next, open Settings, then SSH, right-click the host, choose Edit and fill in Default folder, for example `~/projects/example` or `/srv/data`. Connecting to the host then opens there, and the file list starts there. Leave it empty to start in your home folder.

The + button in a server tab opens the new tab page for the folder on that server. It offers a shell and your agents. An agent has to be installed on the server to start there.

Related: [Remote file tree](remote-file-tree.md), [SSH with tmux](ssh-tmux.md) and the [software definition](../docs/软件定义书.md).
