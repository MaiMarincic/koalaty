# Plugins

A plugin is a folder that adds to koalaty: actions and overlays, commands with keys, text in the bars, a panel. Others can write one and you can install it without building koalaty.

A plugin is a `plugin.toml`, and for most of them a program beside it. Koalaty starts the program and talks to it in JSON lines. The program can be written in any language.

## Install one

Plugins are folders in `~/.config/koalaty/plugins`, next to `config.toml`:

```
~/.config/koalaty/plugins/
  git-log/
    plugin.toml
    main.py
```

Copy the folder there. Koalaty notices it within two seconds and says `plugins: 1 to review`. Nothing of the plugin loads yet.

Pick `Plugins: status` in the command list, then the plugin. The dialog shows what it adds: its program, its commands and keys, its actions and overlays. Pick `Allow` or `Leave off`.

**A plugin runs as you.** Its program can read your files and run any command, and its actions type into your panes. Read it before you allow it, as you would a shell script.

Koalaty asks again when any file in the plugin's folder changes, comes or goes. What you allow is the folder as it is: koalaty keeps one SHA-256 for each plugin, made from every file in the folder and its path, in `~/.config/koalaty/plugins.toml`. Before it starts the program, runs one of the plugin's actions or its status line, or opens one of its overlays, it reads the folder again, and runs nothing of a folder that differs from what you allowed. The bottom row then says `plugin <name> changed on disk since it was allowed`, and the plugin waits for a new review.

For that to hold, koalaty refuses a folder it cannot vouch for. Such a plugin shows as broken:

- a symbolic link anywhere in the folder. The folder itself may be a link to where you keep the plugin.
- a `command` that names a file outside the folder, with `..` or by its whole path. The first word may be a program of the system, such as `python3` or `/usr/bin/env`.
- a `command` that names a file in the folder's `.git`, or a `.git` that is a link.
- more than 16 MiB, or 2000 files and folders.
- something that is neither a file nor a folder, such as a socket.

A `.git` folder at the top is not read, so that a plugin you cloned does not ask again after every `git fetch`. Nothing in it is part of what you allowed, which is why a `command` may not name a file there. A program should not write into its own folder: a new file there is a change, and koalaty asks again. Koalaty sets `PYTHONDONTWRITEBYTECODE=1` so that Python does not.

The check finds a change. It does not make a plugin safe: what the program does when it runs is up to the program. The look at `command` catches mistakes and is no fence: `sh -c` with a line that reads a file elsewhere passes it, and so does a shell line of an action or an overlay. Read those lines in the review. The review writes a character that draws nothing or turns the reading direction around as its number, such as `<U+202E>`, so a line cannot show one thing and run another.

To remove a plugin, delete its folder.

## The commands

| Command list | |
|---|---|
| `Plugins: status` | Every plugin, whether it is loaded, and what is wrong with it. Enter reviews one. |
| `Plugins: review the next one` | Shown while a plugin waits for your answer. |
| `Plugins: reload` | Reads the folders again. Koalaty also does that on its own when a file changes. |

These rows are there only when the plugins folder has a plugin.

From a shell:

```sh
koalaty plugins                       # every plugin as JSON
koalaty plugins check <folder>        # read one folder and say what is wrong
koalaty plugins check <folder> --run  # also start its program, allowed or not, and greet it
koalaty plugins allow <name>          # allow without the dialog
```

`koalaty --no-plugins`, or `KOALATY_NO_PLUGINS=1`, starts without plugins.

## A plugin without a program

The smallest plugin is a piece of config to share. Its `plugin.toml` takes `[[action]]` and `[[overlay]]` tables, written as in [`config.toml`](config.md):

```toml
api = 0
title = "lazygit"
description = "lazygit on ctrl+g."
version = "0.1.0"

[[overlay]]
name = "lazygit"
key = "ctrl+g"
command = "lazygit"
```

Your own config wins. An action of a plugin loses its key when a built-in command, your config or an earlier plugin has it. The action is then still in the command list. An overlay whose key or name is taken is left out, and an overlay of a plugin cannot be named `nvim`. `Plugins: status` says what was taken.

## plugin.toml

```toml
api = 0                        # required. This koalaty reads api = 0
title = "Git log"
description = "Pick a commit and show it in a new tab."
version = "0.1.0"

[process]
command = ["python3", "main.py"]   # started in the plugin's folder
start = "lazy"                     # "lazy": at first use. "startup": with koalaty
events = ["agent.status"]          # events to hear. With any, it starts with koalaty

[[palette]]                    # a row in the command list
title = "Git: show a commit"
command = "git-log.show"       # <folder name>.<name>: sent to the program
key = "ctrl+alt+o"             # optional
mode = "any"                   # "normal" (default) or "any": also while typing

[[palette]]
title = "Tab: next"
command = "tab.next"           # or any command of the list below, with args
# args = { name = "x" }

[[segment]]                    # a piece of a bar the program fills
id = "waiting"
place = "top"                  # "top", "bottom" or "sidebar"
```

The folder's name is the plugin's name: lowercase letters, digits and `-`.

A field koalaty does not know is skipped. At the top of the file it is also named in `Plugins: status`. `link_handlers` is kept for later: it is read and not used.

**Keys.** A plugin gets a key only when nothing else has it. It cannot take a built-in key: not a key of normal mode or the first key of one, not `ctrl+u`, `ctrl+d` or `ctrl+v`, not `ctrl+h` `j` `k` `l` while `pane_focus` is on, not `alt` with a digit, not the keys of `[keys]` in the config, and not a key of your actions and overlays. A key with `mode = "any"` needs `ctrl` or `alt`, or is a function key, so it never takes a letter from the program you type into. When you give a built-in command a key a plugin had, the plugin loses it.

## The program

Koalaty starts the program with the plugin's folder as its working directory. It writes one JSON object per line to the program's standard input and reads one per line from its standard output. The objects are [JSON-RPC 2.0](https://www.jsonrpc.org/specification): a request has an `id` and gets an answer, a notification has none.

What the program writes to standard error goes to `~/.local/state/koalaty/plugins/<name>.log`, which only you can read. At 1 MiB the log is moved to `<name>.log.1` and a new one starts, so a plugin has two log files at most.

The environment has `KOALATY_PLUGIN` (the name) and `KOALATY_PLUGIN_DIR` (the folder).

A `command` whose first word is a file of the folder runs that file. Any other first word is found as a shell finds it.

A whole plugin in Python:

```python
import json, sys

def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    message = json.loads(line)
    if message.get("method") == "initialize":
        send({"id": message["id"], "result": {"api": 0}})
    elif message.get("method") == "command":
        send({"id": message["id"], "result": None})
        send({"method": "notify", "params": {"body": "hello"}})
    elif message.get("method") == "shutdown":
        break
```

### What koalaty sends

| Method | | |
|---|---|---|
| `initialize` | request | First. Params: `api`, `koalaty` (its version), `plugin` (`name`, `dir`), and the `methods`, `commands`, `topics` and `events` this koalaty knows. Answer `{"api": 0}` within 3 seconds. |
| `command` | request | A palette entry or key of the plugin was used. Params: `name` (without the plugin's name), `args`, `context` (what `focused` gives). Answer within 10 seconds. An error's `message` is shown in the bottom row. |
| `changed` | notification | A topic the program subscribed to has a new value: `topic`, `value`. |
| `event` | notification | An event of `[process] events`. For `agent.status`: `type`, `address`, `status`, `previous`, `agent`. |
| `panel.key` | notification | A key in the program's panel: `panel`, `key`, spelled as in the config (`ctrl+g`, `enter`, `a`). |
| `panel.size` | notification | The panel's content has a new size: `panel`, `width`, `height`. |
| `panel.closed` | notification | The user closed the panel. Params: `panel`, its id. |
| `shutdown` | notification | Koalaty quits or the plugin is unloaded. The program has half a second to end. |

### What the program can ask for

Data, in the shapes of the Herdr app's `herdr` module:

| Method | Gives |
|---|---|
| `spaces` | Every space with its tabs, in the sidebar's order. |
| `agents` | Every agent: `address`, `pane`, `space`, `space_name`, `tab`, `tab_name`, `tab_index`, `status`, `since`, `app` (what it reports as), `program` (an object with `key` and `name`), `title`, `machine`, `pinned`, `focused`. |
| `panes` | Every pane: `pane`, `terminal`, `tab`, `space`, `title`, `cwd`, `status`, `app`, `program` (an object with `key` and `name`), `focused`, `zoomed`. |
| `terminals` | Every terminal koalaty knows, also one without a pane: `address`, `title`, `cwd`, `program`, `status`, `pane`. |
| `focused` | Where the keyboard is: `space`, `tab`, `pane`, `terminal`, `agent`, `cwd`, `machine`, and koalaty's `mode`. Null with no space. |
| `machines` | The machines, the first with `name: null` for this one. Each has `layout`: `ready`, or `unavailable` while its spaces cannot be read. |
| `theme` | The colours by name, as the [theme](config.md#colours) has them: `#rrggbb`, or with a theme of terminal colours a name such as `blue`, a number, or `default`. |
| `subscribe` | Params `topics`: any of `spaces`, `agents`, `panes`, `focused`. Gives each as it is now. From then on a `changed` comes when one differs, at most four times a second. |

Things to do:

| Method | |
|---|---|
| `notify` | `title`, `body`: a message in the bottom row. One a second is shown. |
| `segment.set` | `id`, `text`, `color`: fills a segment of the manifest. Up to 48 columns. An empty text hides it. |
| `run` | `command`, `args`: runs a command of the list below. Gives what it made, or null. Five a second, more are refused. |
| `pick` | `title`, `items`, `placeholder`: the picker. An item is a string or `label`, `value`, `detail`, `hint`, `dot` (a status name, for a coloured dot). Gives the `value`, or null when closed. 1 to 2000 items. |
| `ask` | `title`, `fields` (each `label`, `value`, `hint`; 1 to 8): a form. Gives the values, or null. |
| `confirm` | `question`: gives true or false. |
| `panel.open` | `id`, `title`, `footer`, `width`, `height`, `keys`: a panel over the panes. Without `width` and `height` it takes 0.6 of the screen each way. Gives the `width` and `height` of its content. |
| `panel.draw` | `id`, `lines`, `cursor`: the whole content of the panel. Up to 500 lines of 400 columns are kept. |
| `panel.close` | `id` |

An answer with an error has JSON-RPC's code: `-32601` for a method or command koalaty does not have, `-32602` for arguments that do not fit, `-32000` for anything else. Read `methods` and `commands` of `initialize` to see what a koalaty has.

**Dialogs come only when asked for.** `pick`, `ask`, `confirm` and `panel.open` work for two seconds after you ran a command of the plugin, pressed a key in its panel or answered its dialog. They are refused once you press a key for anything else, and while another dialog, an overlay or another plugin's panel is open. So is `run` with a `koalaty.` or `app.` command, since those open dialogs of koalaty. A plugin cannot put a dialog in front of you out of nowhere, or under your fingers while you type.

### Commands for `run`

The names and arguments are the Herdr app's, where koalaty has the action.

| Command | Arguments |
|---|---|
| `space.new` | `name`, `folder`, `machine`, `argv` |
| `space.select` | `id` or `index` (from 1) |
| `space.next`, `space.prev` | |
| `space.rename` | `id`, `name` |
| `space.close` | `id`, `confirmed`: must be true, it ends the space's terminals |
| `tab.new` | `name`, `space`, `argv`, `focus`. Gives `space`, `tab`, `pane`, `terminal` |
| `tab.select` | `id` or `index` (from 1) |
| `tab.next`, `tab.prev` | |
| `tab.rename` | `id`, `name` |
| `tab.close` | `id` |
| `pane.split`, `pane.go`, `pane.swap`, `pane.resize` | `direction`: `left`, `right`, `up`, `down` |
| `pane.close` | `pane` |
| `pane.focus` | `pane` or `terminal` |
| `agent.focus` | `terminal` |
| `pane.zoom` | |
| `agent.next`, `agent.prev` | |
| `terminal.send_key` | `keys` (one key, such as `ctrl+c`), `terminal`. The terminal has to be on screen |
| `app.palette`, `app.help` | |
| `koalaty.<id>` | Any built-in command, by the id it has in [`keys.toml`](keys.md) |

Without `id`, `space`, `pane` or `terminal`, a command means the focused one. `pane.focus`, `agent.focus`, `space.select` and `tab.select` need one of their arguments. An argument a command does not know is refused, not skipped.

### Segments

A segment is a short text in a bar. The manifest names it and its place, the program fills it with `segment.set`.

- `top`: in the top row, after the statuses of your actions, while the row has room.
- `bottom`: in the bottom row, left of the key hint. A message hides it.
- `sidebar`: a line at the foot of the sidebar. Three lines at most.

`color` is a name of `theme`: `foreground`, `muted`, `dim`, `accent`, `working`, `blocked`, `done`, `idle`, `red`, `green`, `yellow`, `teal`, `violet`, `peach`, `chrome`, `surface`, `selected`, `border`.

### Panels

A panel is a box over the panes that the program draws. One panel is open at a time.

```json
{"id": 1, "method": "panel.open", "params": {"id": "board", "title": "Agents", "width": 72, "height": 0.5}}
{"method": "panel.draw", "params": {"id": "board", "lines": [
  "a plain line",
  [{"text": "working ", "color": "working"}, {"text": "claude", "bold": true}]
]}}
```

`width` and `height` are a share of the screen up to 1, or a count of cells. A line is a string or a list of spans with `text`, `color`, `bg`, `bold` and `dim`. Every `panel.draw` replaces the whole content. `cursor` is `[column, line]`.

While the panel is open its keys go to the program as `panel.key`. The key that leaves input mode (`ctrl+;`) always closes the panel and is never sent. `esc` closes it too, unless the panel was opened with `keys = "all"`. A paste while a panel is open goes nowhere: not to the program, and not to the pane behind it.

## When a plugin misbehaves

A plugin cannot stall koalaty. Its program is read in the background, and koalaty never waits for it before it draws or takes a key. Every question for data is answered from what koalaty holds. `run` is the one request that works through the core, as a key of yours does, which is why a program gets five of them a second.

- A program that does not answer `initialize` in 3 seconds is ended.
- A command without an answer after 10 seconds is reported. Nothing waits for it.
- A program that writes faster than koalaty handles is not read for a while: 100 messages a second get through. Of several drawings of one segment or panel within a frame only the last counts, and of drawings of more than 32 things the oldest are dropped.
- A line over 1 MiB, or five lines in a row that are not JSON-RPC, end the program. So does a program that does not read what koalaty sends.
- Text of a program is drawn without control characters and cut to the room it has.
- A program that dies takes its segments and its panel with it. The bottom row says which plugin stopped and why. One that starts with koalaty is started again after 1, 5 and 30 seconds, then stays off until `Plugins: reload`. A lazy one starts again at its next use.
- When the program ends, everything it started ends with it, also when it ends by itself. A program that closes its standard output is ended.
- A program that changed on disk does not start, not even to start again after it died. It waits for your review.
- A `plugin.toml` that breaks while its plugin is loaded takes nothing away: the actions, overlays and keys of the last good one stay, and the bottom row says so. A program that runs keeps running. A program that does not run is not started until the folder is reviewed again.
- A `plugins.toml` that cannot be read turns every plugin off until it is repaired. Koalaty does not write over it.

## Herdr mods

The Herdr desktop app has mods: views written in JavaScript against its GPUI interface. Koalaty does not run them. A mod draws with pixels, a mouse and widgets that a terminal does not have.

What is shared is the vocabulary. `spaces`, `agents`, `panes` and `focused` give the fields a mod reads, a palette entry has a mod's `title`, `command` and `args`, and `run` takes the app's command names. A mod's logic ports to a plugin without learning new names. Its view has to be written again as a picker, a segment or a panel.

## Examples

The repository has four in `examples/plugins`:

| | Shows |
|---|---|
| `lazygit` | No program: an overlay and an action with a status. |
| `agent-notify` | A segment, a topic, and the `agent.status` event. |
| `git-log` | A command with a key, `pick` and `run`. |
| `agent-board` | A drawn panel with its own keys. |
