#!/usr/bin/env python3
"""Pick a commit of the focused pane's repository and show it in a new tab.

It shows a command with a key, a dialog (`pick`) and a koalaty command (`run`).
The program starts the first time the command is used.
"""
import json
import subprocess
import sys

waiting = {}  # The id of each request sent, to what to do with its answer.
serial = 0


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def call(method, params, then=None):
    global serial
    serial += 1
    waiting[serial] = then
    send({"id": serial, "method": method, "params": params})


def show(context):
    """The `git-log.show` command: lists the commits and asks for one."""
    folder = context.get("cwd")
    if context.get("machine") or not folder:
        raise RuntimeError("this example reads repositories on this machine only")
    log = subprocess.run(
        ["git", "-C", folder, "log", "-n", "200", "--format=%h%x09%s%x09%ar"],
        capture_output=True,
        text=True,
    )
    if log.returncode != 0:
        raise RuntimeError("no git repository here")
    items = []
    for row in log.stdout.splitlines():
        commit, subject, age = row.split("\t", 2)
        items.append({"label": subject, "hint": age, "detail": commit, "value": commit})
    if not items:
        raise RuntimeError("no commits yet")

    def picked(commit):
        if commit:
            # git's own pager is `less -F`, which leaves when the commit fits the screen, and the tab would
            # close at once. This one stays until `q`.
            argv = ["git", "-C", folder, "-c", "core.pager=less -R", "show", "--stat", "--patch", commit]
            call("run", {"command": "tab.new", "args": {"name": commit, "argv": argv}})

    call("pick", {"title": "Commits", "items": items, "placeholder": "a commit to show"}, picked)


for line in sys.stdin:
    message = json.loads(line)
    method = message.get("method")
    if method == "initialize":
        send({"id": message["id"], "result": {"api": 0}})
    elif method == "command":
        try:
            show(message["params"]["context"] or {})
            send({"id": message["id"], "result": None})
        except RuntimeError as error:
            # Koalaty shows the message in its bottom row.
            send({"id": message["id"], "error": {"code": -32000, "message": str(error)}})
    elif method == "shutdown":
        break
    elif method is None and message.get("id") in waiting:
        then = waiting.pop(message["id"])
        if then and "result" in message:
            then(message["result"])
