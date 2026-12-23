#!/usr/bin/env python3
"""Counts the agents that wait, and tells the desktop when one starts to.

It shows three things a plugin's program does: it answers `initialize`,
it subscribes to a topic and fills a segment from it, and it hears an event.
"""
import json
import shutil
import subprocess
import sys


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def show(agents):
    """Fills the segment: how many agents are blocked or done."""
    blocked = sum(1 for agent in agents if agent["status"] == "blocked")
    done = sum(1 for agent in agents if agent["status"] == "done")
    text = f"{blocked + done} waiting" if blocked + done else ""
    color = "blocked" if blocked else "done"
    send({"method": "segment.set", "params": {"id": "waiting", "text": text, "color": color}})


def desktop(title, body):
    """A desktop notification, where the machine has a way to post one."""
    if shutil.which("notify-send"):
        subprocess.Popen(["notify-send", title, body])
    elif shutil.which("osascript"):
        # AppleScript shows a \u escape as it is written, so the text stays as it is.
        quote = lambda text: json.dumps(text, ensure_ascii=False)
        script = f"display notification {quote(body)} with title {quote(title)}"
        subprocess.Popen(["osascript", "-e", script])


for line in sys.stdin:
    message = json.loads(line)
    method = message.get("method")
    params = message.get("params") or {}
    if method == "initialize":
        send({"id": message["id"], "result": {"api": 0}})
        send({"id": 1, "method": "subscribe", "params": {"topics": ["agents"]}})
    elif method == "changed" and params.get("topic") == "agents":
        show(params["value"])
    elif method == "event" and params.get("type") == "agent.status":
        agent = params.get("agent") or {}
        where = f'{agent.get("space_name", "")} {agent.get("tab_name", "")}'.strip()
        if params["status"] == "blocked":
            desktop("An agent needs you", where)
        elif params["status"] == "done":
            desktop("An agent finished", where)
    elif method == "shutdown":
        break
    elif message.get("id") == 1 and "result" in message:
        # The answer to `subscribe` holds the agents as they are now.
        show(message["result"].get("agents", []))
