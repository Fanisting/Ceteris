"""MCP server for Claude Code on an SSH server that was opened from Ceteris Next.

It offers one tool, open_file, which shows files on this server in the Ceteris
viewer on the user's own computer. The request goes through the ceteris-hook
helper that Ceteris installs on the server when it connects; the helper signs it
and sends it over the terminal, so no port is opened and nothing is uploaded
from here. Outside Ceteris the server offers no tools.

Standard library only, Python 3.8 or later. Do not print anything but MCP
messages to stdout.
"""
import json
import os
import subprocess
import sys

VERSIONS = ("2024-11-05", "2025-03-26", "2025-06-18")
INSTRUCTIONS = (
    "You are on an SSH server, in a terminal tab of Ceteris on the user's computer. open_file "
    "shows files from this server in the viewer beside that tab: Markdown, text, code and data "
    "files, PDFs and images. Markdown and text files you write, and PDFs and figures your "
    "commands save, open on their own; call open_file when the user asks to see any other file, "
    "or asks for an answer \"in Ceteris\" (write it to a .md file first)."
)
OPEN_FILE = {
    "name": "open_file",
    "description": "Show files from this server in Ceteris, beside the user's terminal tab. "
                   "The first path is on screen, the others are one click away.",
    "inputSchema": {
        "type": "object",
        "properties": {
            "paths": {
                "type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 20,
                "description": "Absolute paths, or paths relative to the folder Claude runs in",
            }
        },
        "required": ["paths"],
        "additionalProperties": False,
    },
}


def helper():
    path = os.environ.get("CETERIS_HOOK_EXE", "")
    return path if path and os.access(path, os.X_OK) else None


def open_file(arguments):
    paths = arguments.get("paths")
    if not isinstance(paths, list) or not all(isinstance(path, str) and path for path in paths):
        return "paths must be a list of file paths", True
    program = helper()
    if program is None:
        return "This terminal was not opened by Ceteris.", True
    try:
        done = subprocess.run([program, "open", *paths], stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=15)
    except (OSError, subprocess.SubprocessError) as error:
        return f"Could not run the Ceteris helper: {error}", True
    return (done.stdout + done.stderr).strip(), done.returncode != 0


def answer(method, params):
    if method == "initialize":
        asked = params.get("protocolVersion")
        result = {
            "protocolVersion": asked if asked in VERSIONS else VERSIONS[-1],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "ceteris-remote", "version": "0.1.0"},
        }
        return dict(result, instructions=INSTRUCTIONS) if helper() else result
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": [OPEN_FILE] if helper() else []}
    if method == "tools/call" and params.get("name") == "open_file":
        text, failed = open_file(params.get("arguments") or {})
        return {"content": [{"type": "text", "text": text}], "isError": failed}
    raise LookupError(method)


def main():
    for line in sys.stdin:
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if not isinstance(message, dict) or message.get("id") is None:
            continue
        reply = {"jsonrpc": "2.0", "id": message["id"]}
        try:
            reply["result"] = answer(message.get("method"), message.get("params") or {})
        except LookupError as error:
            reply["error"] = {"code": -32601, "message": f"Unknown method or tool: {error}"}
        print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    main()
