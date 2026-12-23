#!/usr/bin/env python3
"""A panel that lists every agent with its status. Enter goes to one.

It shows a drawn panel: `panel.open`, `panel.draw` with coloured spans, the
keys the panel sends, and a topic that keeps the list current while it is open.
"""
import json
import sys

PANEL = "board"
COLORS = {"working": "working", "blocked": "blocked", "done": "done", "idle": "idle"}

agents = []
selected = 0
is_open = False
serial = 0


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def call(method, params):
    global serial
    serial += 1
    send({"id": serial, "method": method, "params": params})
    return serial


def draw():
    if not is_open:
        return
    lines = []
    for index, agent in enumerate(agents):
        status = agent["status"] or "idle"
        mark = "\u258c " if index == selected else "  "
        where = f'{agent["space_name"]} {agent["tab_name"]}'
        lines.append([
            {"text": mark, "color": "accent"},
            {"text": f"{status:<8}", "color": COLORS.get(status, "muted")},
            {"text": f' {agent["program"]["name"]:<12}', "bold": index == selected},
            {"text": f" {where}", "color": "muted"},
        ])
    if not lines:
        lines = [[{"text": "  no agents run", "color": "muted"}]]
    send({"method": "panel.draw", "params": {"id": PANEL, "lines": lines}})


def close():
    global is_open
    is_open = False
    send({"method": "panel.close", "params": {"id": PANEL}})


def key(name):
    global selected
    if name in ("j", "down"):
        selected = min(selected + 1, max(len(agents) - 1, 0))
        draw()
    elif name in ("k", "up"):
        selected = max(selected - 1, 0)
        draw()
    elif name == "enter" and agents:
        call("run", {"command": "agent.focus", "args": {"terminal": agents[selected]["address"]}})
        close()
    elif name == "q":
        close()


subscribing = None
for line in sys.stdin:
    message = json.loads(line)
    method = message.get("method")
    params = message.get("params") or {}
    if method == "initialize":
        send({"id": message["id"], "result": {"api": 0}})
        subscribing = call("subscribe", {"topics": ["agents"]})
    elif method == "command":
        is_open = True
        call("panel.open", {
            "id": PANEL,
            "title": "Agents",
            "width": 72,
            "height": 0.5,
            "footer": "j k move \u00b7 enter goes \u00b7 q closes",
        })
        draw()
        send({"id": message["id"], "result": None})
    elif method == "changed" and params.get("topic") == "agents":
        agents = params["value"]
        selected = min(selected, max(len(agents) - 1, 0))
        draw()
    elif method == "panel.key":
        key(params["key"])
    elif method == "panel.closed":
        is_open = False
    elif method == "shutdown":
        break
    elif method is None and message.get("id") == subscribing and "result" in message:
        # The answer to `subscribe` holds the agents as they are now.
        agents = message["result"].get("agents", [])
        draw()
