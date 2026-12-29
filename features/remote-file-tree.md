# Remote file tree

A tab connected to an SSH server gets the same file tree as a local tab. You browse the server's folders and open files beside the terminal.

The tree is read-only. Ceteris reads the server over SFTP and needs no extra software on the server. It signs in the same way your terminal does, through your ssh config, keys or agent.

One click opens a file, and a double click enters a folder. Text files with an unfamiliar ending, such as `.out` or `.log2`, open as plain text. Other binary files are refused.

To keep a file, open it and click the download arrow to the right of the copy button. Ceteris asks where to save it and fetches the current version from the server.

PDFs, images and Markdown files on the server open in the viewer. PDFs refresh when the server file changes, see [Live PDF preview](live-pdf-preview.md).

Related: [SSH login prompts](ssh-login-prompts.md) and [ADR-017](../docs/软件定义书.md).
