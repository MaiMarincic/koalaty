#!/usr/bin/env python3
"""Plays a story into the terminal that records the demo, and logs every key with its time.

    drive.py <terminal> <story> <log.json>

<terminal> is the name of the hc terminal asciinema runs in, in the core
session HC_SESSION names. The keys go in as bytes through `hc attach`, as a
real terminal sends them, so the kitty keyboard protocol works and ctrl+; arrives.

A story has one command per line. `#` starts a comment, $NAME is taken from the environment.

    key a w ctrl+s          press keys, each shown in the key row
    type some text          type text, shown as one growing entry
    paste                   paste what koalaty copied last, shown as cmd+v
    slide Title | j k = next, previous space | ...
                            a full-screen card before a section: a title, then keys and what they do.
                            `a command` in backticks counts as one key.
                            It is only in the gif. Nothing is pressed
    sleep 1.5               seconds
    wait /regex/ [secs]     until the screen matches, 30 seconds by default. Fails after that
    if /regex/ key enter    run the rest of the line when the screen matches now
    agent <folder> <status> [secs]
                            until the agent in a folder that ends in <folder> has that status.
                            <status> may be several: blocked,done
    settled <folder> [secs] until no agent there works any more
    hide / show             what happens between them is not in the gif
    fast <n> / fast 1       the time from here runs n times as fast in the gif
    end                     the gif ends here
"""
import base64
import fcntl
import json
import os
import re
import struct
import subprocess
import sys
import termios
import threading
import time

NAMED = {
    "enter": b"\r",
    "tab": b"\t",
    "space": b" ",
    "backspace": b"\x7f",
    "esc": b"\x1b[27u",
    "up": b"\x1b[A",
    "down": b"\x1b[B",
    "right": b"\x1b[C",
    "left": b"\x1b[D",
}
MODS = {"shift": 1, "alt": 2, "ctrl": 4}


def encode(key):
    """The bytes a terminal with the kitty keyboard protocol sends for a key name."""
    if key in NAMED:
        return NAMED[key]
    if len(key) == 1:
        return key.encode()
    *mods, base = key.split("+")
    code = {"enter": 13, "tab": 9, "space": 32, "esc": 27, "backspace": 127}.get(base) or ord(base)
    return b"\x1b[%d;%du" % (code, 1 + sum(MODS[m] for m in mods))


class Terminal:
    def __init__(self, name):
        self.name = name
        self.master, slave = os.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 120, 200, 0, 0))

        def own_terminal():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.client = subprocess.Popen(
            ["hc", "attach", name], stdin=slave, stdout=slave, stderr=slave, preexec_fn=own_terminal
        )
        os.close(slave)
        threading.Thread(target=self.drain, daemon=True).start()
        time.sleep(1)

    def drain(self):
        try:
            while os.read(self.master, 65536):
                pass
        except OSError:
            pass

    def press(self, data):
        os.write(self.master, data)

    def screen(self):
        return subprocess.run(["hc", "read", self.name], capture_output=True, text=True).stdout

    def close(self):
        self.client.terminate()


def agents():
    """Every live agent of the core session koalaty shows: KOALATY_SESSION, else the default one."""
    env = {k: v for k, v in os.environ.items() if k not in ("HC_SESSION", "HC_SOCKET")}
    if os.environ.get("KOALATY_SESSION"):
        env["HC_SESSION"] = os.environ["KOALATY_SESSION"]
    out = subprocess.run(["hc", "ls", "--json"], capture_output=True, text=True, env=env).stdout
    return [t for t in json.loads(out).get("terminals", []) if t.get("status")]


def copied(cast):
    """The text of the last OSC 52 in the recording: what koalaty put on the clipboard."""
    with open(cast) as file:
        file.readline()
        output = "".join(event[2] for event in map(json.loads, file) if event[1] == "o")
    found = re.findall(r"\x1b\]52;[a-z]*;([A-Za-z0-9+/=]+)", output)
    return base64.b64decode(found[-1]).decode() if found else None


def run(terminal, story, log, cast):
    def note(kind, **more):
        log.append({"t": time.time(), "kind": kind, **more})

    def fail(line, why):
        note("end")
        tail = "\n".join(terminal.screen().splitlines()[-42:])
        sys.exit(f"{tail}\n\nstory stopped at `{line}`: {why}")

    def step(line):
        command, _, rest = line.partition(" ")
        rest = rest.strip()
        if command == "key":
            for key in rest.split():
                note("key", label=key, data=encode(key).decode())
                terminal.press(encode(key))
                time.sleep(0.4)
        elif command == "type":
            for char in rest:
                note("type", label=char, data=char)
                terminal.press(char.encode())
                time.sleep(0.07)
            time.sleep(0.3)
        elif command == "paste":
            text = copied(cast)
            if text is None:
                fail(line, "nothing was copied")
            data = f"\x1b[200~{text}\x1b[201~"
            note("key", label="cmd+v", data=data)
            terminal.press(data.encode())
            time.sleep(0.6)
        elif command == "slide":
            title, *rows = [part.strip() for part in rest.split("|")]
            note("slide", title=title, rows=[[side.strip() for side in row.split(" = ", 1)] for row in rows])
        elif command == "sleep":
            time.sleep(float(rest))
        elif command in ("wait", "if"):
            found = re.match(r"/(.*)/\s*(.*)$", rest)
            pattern, after = found.group(1), found.group(2)
            if command == "if":
                if re.search(pattern, terminal.screen()):
                    step(after)
                return
            until = time.time() + float(after or 30)
            while not re.search(pattern, terminal.screen()):
                if time.time() > until:
                    fail(line, "the screen never showed it")
                time.sleep(0.2)
        elif command == "settled":
            folder, *secs = rest.split()
            until = time.time() + float(secs[0] if secs else 120)
            while any(a["status"] == "working" and a.get("cwd", "").endswith(folder) for a in agents()):
                if time.time() > until:
                    fail(line, "an agent there still works")
                time.sleep(0.5)
        elif command == "agent":
            folder, status, *secs = rest.split()
            status = status.split(",")
            until = time.time() + float(secs[0] if secs else 120)
            since = None
            while True:
                have = [a for a in agents() if a["status"] in status]
                mine = [a for a in have if a.get("cwd", "").endswith(folder)]
                if mine:
                    return
                stuck = "blocked" not in status and any(
                    a["status"] == "blocked" and a.get("cwd", "").endswith(folder) for a in agents()
                )
                since = (since or time.time()) if stuck else None
                if since and time.time() - since > 5:
                    fail(line, "the agent there waits for an answer")
                if time.time() > until:
                    fail(line, f"no agent there became {rest}")
                time.sleep(0.5)
        elif command in ("hide", "show", "end"):
            note(command)
        elif command == "fast":
            note("fast", speed=float(rest))
        else:
            sys.exit(f"unknown story command: {line}")

    for line in story.splitlines():
        line = os.path.expandvars(line.split(" #")[0].strip())
        if line and not line.startswith("#"):
            print(line, flush=True)
            step(line)
    note("end")


def main():
    name, story, out = sys.argv[1:4]
    terminal = Terminal(name)
    log = []
    cast = os.path.join(os.path.dirname(out), "raw.cast")
    try:
        run(terminal, open(story).read(), log, cast)
    finally:
        with open(out, "w") as file:
            json.dump(log, file, indent=1)
        terminal.close()


if __name__ == "__main__":
    main()
