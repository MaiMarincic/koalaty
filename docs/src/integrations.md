# Integrations: agent status, Ovis and the Herdr app

## Agent status

Koalaty's status marks, the `n` key and the agent lists all depend on the agent reporting what it is doing. The core reads that from a terminal escape code, OSC 7501.

Most agents write it themselves, Claude Code since 2.1.295. For the others, `koalaty hooks install <harness>` adds a hook that does:

```sh
koalaty hooks                    # every harness, and how it reports
koalaty hooks install gemini     # add the hook where one is needed
```

After that, a session in a pane shows a dot that changes as the agent works, asks and finishes. [Coding agent harnesses](harnesses.md) has every harness, what the hook writes and how to take it out.

A harness starts its hooks without a terminal attached, so the status script writes to the terminal of the harness. Nothing to set up for that.

Any other program works the same way, as long as it emits OSC 7501. The report is one escape sequence, written to the terminal the agent runs in:

```
ESC ] 7501 ; state=working:app=claude-code ESC \
```

The states are `idle`, `working`, `done`, `blocked` and `error`, and `clear` takes the status away. [Extending koalaty](extending.md#agent-status) has more.

## Teaching agents about koalaty

```sh
koalaty --skill
```

This prints a skill file for coding agents. It teaches an agent to open its long-running commands, such as a dev server, as background tabs of the space it is in, to list the spaces with `koalaty spaces`, to open one with `koalaty space`, and to make git worktrees with `koalaty worktree`. The same file is at `skill/koalaty` in the repo, as a folder that skill installers take.

## The Herdr desktop app

The [Herdr app](https://github.com/herdrdev/herdr-app) is a desktop window on the same core. Koalaty and the app share one layout. A space, tab or split made in one shows in the other, and it is the same space, not a copy.

### Where the layout lives

Each machine's core holds one document, `herdr-app`, with the spaces, tabs and splits on that machine. Both clients read it and write it.

```json
{"spaces": [{"id": "sp…", "name": "", "folder": "/home/me/Projects/webapp",
  "koalaty": {"command": "claude"},
  "tabs": [{"id": "tb…", "name": "", "root":
    {"id": "tb…", "type": "row", "children": [
      {"id": "p…", "type": "block", "content": {"terminal": "t4"}, "size": {"weight": 0.5}},
      {"id": "p…", "type": "block", "content": {"terminal": "t7"}, "size": {"weight": 0.5}}]}}]}]}
```

- A space is a folder with its tabs. A tab is a row that holds panes, or columns and rows of panes. A pane names its terminal.
- Koalaty makes ids, splits and sizes the way the app does.
- A terminal carries the labels `herdr.space` and `herdr.tab` with the ids of its space and tab.
- A terminal carries the label `herdr.seen` with the last turn someone looked at, and `herdr.pinned` when its agent is pinned. See the app's `docs/labels.md`.
- Koalaty keeps every key it does not read, at every level, and writes it back.
- What koalaty keeps on a space sits under the optional key `koalaty` of the space: `command`, the program the first pane of each new tab runs, and `nvim`, which keeps a Neovim ready. The app keeps keys it does not read. A space koalaty knows nothing about has no such key.
- A space on another machine is in that machine's document. Koalaty keeps the last copy it read, so the spaces of a machine that is offline stay listed, marked `offline`.

### The app version koalaty matches

The document is the app's own state and has no published format. Its source is the format. This koalaty matches **Herdr app v0.1.21** and **herdr-core 0.1.23** (protocol generation 1). `koalaty --version` names both. What koalaty reads of the document is the same from the app's first release to v0.1.21, and in the app's source up to commit `11ca88f`. The app added keys to a node in that time. Koalaty keeps the keys it does not read.

Koalaty's layout format must match the app's. When the app changes the document, stay on that app version or update koalaty. Koalaty leaves a document alone when it cannot read it, and says why. A Herdr app older than v0.1.15 drops what koalaty keeps on a space when it writes.

The app's document names no format version. Koalaty takes a document with a key `version` at its top for a format made after it, and leaves it alone. It also leaves alone a document in which a space has no id: it writes nothing and starts nothing on that machine, and says `a space has no id`.

Koalaty writes no layout on a herdr-core of a newer series than 0.1. This is decided for each machine by the core there, so one machine can be read-only while the others are not. On a read-only machine:

- The layout is read and shown, and follows what the app changes.
- The document `herdr-app` and the labels `herdr.space` and `herdr.tab` are not written. No tab, pane or space is started there, and no terminal gets a pane from its labels.
- A change made in koalaty to a layout there, such as a name or a moved pane, shows in koalaty only and is not saved.
- `herdr.seen` and `herdr.pinned` are still written, and closing a pane still ends its terminal.

See [Compatibility](compatibility.md).

### Two writers

- Koalaty writes a change with the version it last read. When the app wrote first, koalaty reads the document again, merges its own change into it, and writes only if something is left to write.
- Both changed different things: both stay. Both changed the splits of one tab: the app's layout stays, koalaty's new panes are added to it, and the panes koalaty closed stay closed.
- The app closed a space or a tab while koalaty put a new terminal in it: it stays closed, and that terminal ends.
- Both gave one space or tab a name: koalaty's is written, as the later one.
- The app replaces its layout with the document when the document changes under it.

### What is the same in both

- A pane closes when its terminal ends. A tab closes with its last pane, and a space with its last tab. Closing a pane, tab or space in either client ends its terminals.
- Any number of spaces can be open in one folder.
- A terminal that carries `herdr.space` and is in no pane gets one: in the tab `herdr.tab` names, to the right of its last pane, whether that pane is shown or not, else in a new tab at the end of the space. Koalaty waits about three seconds for the client that started the terminal to place it. For a terminal that carries `herdr.launch`, which the app sets on what it starts, it waits about 45 seconds, since the app places it itself once the start has answered. A space id that no space has makes a new space in the terminal's folder. Both clients do this the same way, with the same ids.
- An agent is `working`, needs you, `done` or `idle` in both. `done` becomes `idle` when someone looked. Koalaty raises `herdr.seen` when you go to input or visual mode in the agent's pane. The app has its own rule for when it does.
- A pin is the same in both. `m` in koalaty sets and clears `herdr.pinned`, and the pin ends with the terminal.
- A space with an empty name shows the same name in both: the folder of the git checkout its first terminal is in, else that terminal's folder, and `~` for the home folder. Koalaty sets a name only when you give one.

### What each client keeps to itself

- The focused pane, the zoom and the tab on screen are each client's own. The document has no place for them.
- The document `koalaty` of the core koalaty runs on holds what is koalaty's: which space and tab this client shows, the focused pane and the zoom of each tab, the order and recency of the spaces, the scope, whether the sidebar shows and how wide it is, machine icons, and the last copy of each machine's layout.
- Overlays such as Neovim are koalaty's. Their terminals carry no `herdr.space` label, so the app shows no tab for them.
- Panes the app fills with something other than a terminal keep their place in the document. Koalaty shows a pane that holds one of the app's mods with the line `this pane holds something only the Herdr app shows`.

## Ovis: your terminals on a phone

[Ovis](https://github.com/devswha/ovis) gives phone and web access to terminals. Set `OVIS_RUNTIME=herdr-core` and it serves the same core as koalaty. It needs no herdr for that.

- Where Ovis runs as a herdr plugin, add `OVIS_RUNTIME=herdr-core` to its env file.
- Without herdr, `curl -fsSL https://ovis.sh/install.sh | OVIS_RUNTIME=herdr-core sh` installs it as a user service.

Ovis reads the same `herdr-app` document, so it shows koalaty's spaces, tabs and splits as they are. It does not write the document.

- Koalaty writes the labels `ovis.workspace` and `ovis.tab` on the terminals of this machine: the name the space shows, and the name you gave the tab. Ovis uses them to name a space or tab that has no name in the document.
- Zoom is each client's own and does not show in Ovis.
- Overlays are in no space. Ovis lists them apart.
- Ovis lists another machine as a separate computer.

Turn the labels off with `[ovis] enabled = false` in the config. Labels that are written already stay.
