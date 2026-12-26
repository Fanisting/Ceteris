"""Start the requested login shell with per-channel integration environment."""
import os
from pathlib import Path
import re
import sys


def main():
    token = sys.argv[1]
    if not re.fullmatch(r"[a-fA-F0-9]{32}", token):
        raise ValueError("invalid channel token")
    root = str(Path(__file__).resolve().parent)
    env = os.environ.copy()
    env.update(CETERIS_REMOTE_HOOK_TOKEN=token, CETERIS_PANE_REMOTE="1",
               CETERIS_HOOK_EXE=root + "/ceteris-hook")
    shell = env.get("SHELL") or "/bin/sh"
    name = os.path.basename(shell)
    if name == "bash":
        env["CETERIS_REMOTE_LOGIN"] = "1"
        args = [shell, "--rcfile", root + "/bashrc", "-i"]
    elif name == "zsh":
        env["CETERIS_ZDOTDIR_WAS_SET"] = "1" if "ZDOTDIR" in env else "0"
        env["CETERIS_ORIGINAL_ZDOTDIR"] = env.get("ZDOTDIR", "")
        env["CETERIS_ZSH_INTEGRATION"] = root
        env["ZDOTDIR"] = root
        args = [shell, "-il"]
    else:
        args = ["-" + name]
    os.execvpe(shell, args, env)


if __name__ == "__main__":
    main()
