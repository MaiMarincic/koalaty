#!/usr/bin/env python3
"""Adds a row with the pressed keys under a recording, puts in the slides, and cuts what the story hid.

    keyrow.py <in.cast> <log.json> <out.cast>

<in.cast> is an asciicast v2 file recorded with --capture-input, and
<log.json> the key log drive.py wrote. The row is one more terminal row under
the recorded screen, so it covers nothing. The time between `hide` and `show`
is cut to nothing, and the time after `fast <n>` runs n times as fast.

A slide is drawn on the alternate screen. Koalaty's own switch to that screen
is taken out, so the recorded picture stays on the main one and is back when
the slide ends.
"""
import json
import re
import sys

SHOWN = 3.0  # seconds a key stays in the row
JOIN = 1.5  # typed characters this close together are one entry
CLEARS = re.compile(r"\x1b\[[23]?J|\x1b\[\?(1049|1047|47)[hl]")
OPEN_ESCAPE = re.compile(r"\x1b(\[[0-9;?<>=]*|\][^\x07\x1b]*|[P^_][^\x1b]*)?$")

BAR = "\x1b[0;38;2;108;112;134;48;2;17;17;27m"
OLD = "\x1b[0;38;2;166;173;200;48;2;49;50;68m"
TITLE = "\x1b[0;1;38;2;137;180;250;48;2;17;17;27m"
TEXT = "\x1b[0;38;2;205;214;244;48;2;17;17;27m"
NEW = "\x1b[0;1;38;2;17;17;27;48;2;137;180;250m"


def is_open(event):
    """Whether a write ends inside an escape sequence."""
    return event[1] == "o" and OPEN_ESCAPE.search(event[2]) is not None


def entries(log, start):
    """The row's entries as [time, text, typed]: a key, or a run of typed text."""
    out = []
    for item in log:
        at = item["t"] - start
        if item["kind"] == "type":
            if out and out[-1][2] and at - out[-1][3] < JOIN:
                out[-1][1] += item["label"]
                out[-1][3] = at
                out[-1][4].append(at)
            else:
                out.append([at, item["label"], True, at, [at]])
        elif item["kind"] == "key":
            out.append([at, item["label"], False, at, [at]])
    return out


def row(shown, cols, line):
    """The escape sequence that draws the row and puts the cursor back."""
    text, used = "", 7
    for index, label in enumerate(shown):
        label = "space" if label == " " else label
        if len(label) > cols - 12:
            label = "…" + label[-(cols - 13) :]
        if used + len(label) + 3 > cols:
            break
        text += f"{NEW if index == len(shown) - 1 else OLD} {label} {BAR} "
        used += len(label) + 3
    return f"\x1b7\x1b[{line};1H{BAR}\x1b[2K keys  {text}\x1b[0m\x1b8"


def key_names(keys):
    """The keys of a slide's row, apart by spaces. `a command` in backticks is one."""
    return [key.strip("`") if len(key) > 1 else key for key in re.findall(r"`[^`]+`|\S+", keys)]


def key_width(keys):
    return sum(len(key) + 3 for key in key_names(keys)) - 1


def slide(item, number, count, cols, lines):
    """The escape sequence that draws a slide: its number, the title, and a line per key."""
    rows = [row if len(row) == 2 else ["", row[0]] for row in item["rows"]]
    gutter = max([key_width(keys) for keys, _ in rows if keys] or [-3]) + 3
    width = max([len(item["title"])] + [gutter + len(what) for _, what in rows])
    left = max(1, (cols - width) // 2 + 1)
    top = max(1, (lines - 4 - 2 * len(rows)) // 2)
    out = f"\x1b[?1049h\x1b[?25l{BAR}\x1b[2J\x1b[{top};{left}H{BAR}{number} / {count}"
    out += f"\x1b[{top + 1};{left}H{TITLE}{item['title']}"
    for index, (keys, what) in enumerate(rows):
        line = top + 4 + 2 * index
        chips = f"{BAR} ".join(f"{NEW} {key} " for key in key_names(keys))
        out += f"\x1b[{line};{left}H{chips}\x1b[{line};{left + gutter}H{TEXT}{what}"
    return out + "\x1b[0m"


def slide_seconds(item):
    return 2.0 + 0.8 * len(item["rows"])


def main():
    source, log_path, target = sys.argv[1:4]
    with open(source) as file:
        header = json.loads(file.readline())
        events = [json.loads(line) for line in file if line.strip()]
    for event in events:
        if event[1] == "o":
            event[2] = event[2].replace("\x1b[?1049h", "").replace("\x1b[?1049l", "")
            event[2] = event[2].replace("\u00a0", " ")  # agg draws a no-break space as a sign
    log = json.load(open(log_path))

    # The clocks meet at the first logged key: its bytes are in the recording as input.
    first = next(item for item in log if item["kind"] in ("key", "type"))
    seen = next(event[0] for event in events if event[1] == "i" and event[2] == first["data"])
    start = first["t"] - seen

    cols, line = header["width"], header["height"] + 1
    header["height"] = line

    # What the row shows, and from when.
    states = [(0.0, [])]
    # Keys of a hidden start are not in the row. Text typed while hidden later is, all at once.
    opening = log[0]["kind"] == "hide"
    shown_from = next((item["t"] for item in log if item["kind"] == "show"), 0) if opening else 0
    keys = entries([item for item in log if item["t"] >= shown_from], start)
    for index, entry in enumerate(keys):
        for at in entry[4]:
            typed = entry[1][: entry[4].index(at) + 1] if entry[2] else entry[1]
            before = [k[1] for k in keys[:index] if at - k[3] < SHOWN]
            states.append((at, before + [typed]))
        after = keys[index + 1][0] if index + 1 < len(keys) else None
        if after is None or after - entry[3] > SHOWN:
            states.append((entry[3] + SHOWN, []))
    states.sort(key=lambda state: state[0])

    out, current, pending = [], [], None
    todo = list(states)
    slides = [item for item in log if item["kind"] == "slide"]
    waiting = [(item["t"] - start, number, item) for number, item in enumerate(slides, 1)]
    for time, kind, data in events:
        while todo and todo[0][0] <= time:
            at, current = todo.pop(0)
            pending = at
        if kind != "o":
            continue
        while waiting and waiting[0][0] <= time and not (out and is_open(out[-1])):
            at, number, item = waiting.pop(0)
            current = []
            out.append([max(at, out[-1][0] if out else 0.0), "slide", (number, item)])
        # The row goes in between two writes of the program, never inside an escape sequence.
        if pending is not None and not (out and is_open(out[-1])):
            out.append([max(pending, out[-1][0] if out else 0.0), "o", row(current, cols, line)])
            pending = None
        out.append([time, "o", data])
        if CLEARS.search(data) and not OPEN_ESCAPE.search(data):
            out.append([time, "o", row(current, cols, line)])
    for at, current in todo:
        out.append([max(at, out[-1][0]), "o", row(current, cols, line)])

    # The gif's clock: hidden time is cut, fast time is divided, and nothing comes after the end.
    marks = sorted((item["t"] - start, item) for item in log if item["kind"] in ("hide", "show", "fast", "end"))
    end = next((at for at, item in marks if item["kind"] == "end"), out[-1][0])

    def clock(time):
        total, last, speed, hidden = 0.0, 0.0, 1.0, opening  # a hidden start hides koalaty's first screen too
        for at, item in marks:
            if at >= time:
                break
            total += 0 if hidden else (at - last) / speed
            last = at
            hidden = {"hide": True, "show": False}.get(item["kind"], hidden)
            speed = item.get("speed", speed)
        return total + (0 if hidden else (time - last) / speed)

    # Writes that share a moment become one, so that no frame can show a hidden screen.
    merged = []
    slid = 0.0  # what the slides before this moment add to the clock
    for time, kind, data in out:
        if time > end:
            break
        at = round(clock(time) + slid, 4)
        if kind == "slide":
            number, item = data
            merged.append([at, "o", slide(item, number, len(slides), cols, header["height"])])
            slid += slide_seconds(item)
            merged.append([round(at + slide_seconds(item), 4), "o", "\x1b[?1049l" + row([], cols, line)])
            continue
        if merged and merged[-1][0] == at:
            merged[-1][2] += data
        else:
            merged.append([at, kind, data])
    with open(target, "w") as file:
        file.write(json.dumps(header) + "\n")
        for event in merged:
            file.write(json.dumps(event) + "\n")


if __name__ == "__main__":
    main()
