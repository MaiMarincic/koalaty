# Other machines

Koalaty runs on one machine, your laptop for example. Other machines are places where it can open terminals, through core and ssh. Spaces of several machines show in one sidebar.

## Adding a machine

Open the command list with `space` and pick `Machine: add`.

| Field | Meaning |
| --- | --- |
| Target | an ssh target, such as `user@host` or a Host from `~/.ssh/config` |
| Name | a shorter name. Empty takes the host name |
| Via | optional. A command to use in place of ssh, such as `wsl.exe -d Ubuntu -e sh -c`. It needs a Name, and no Target |

The core makes the connection, not koalaty, and `hc machine` lists the same machines. The machine needs `herdr-core` installed.

The sidebar lists every machine under `MACHINES`. The icon is green while the machine is connected. Otherwise the row says the state, with a yellow icon while the machine connects and a red one else. `Machine: reconnect` and `Machine: remove` are in the command list too.

## Spaces on a machine

Each machine has its own spaces, saved in that machine's core. Koalaty lists them all in the sidebar.

- A space made on that machine in the Herdr app shows in koalaty.
- `a s` in a space of another machine opens one more space there, in the same folder.
- The `New space` form opens a space on this machine.
- `Space: add on a machine you pick, in its home folder` in the command list opens a space on any machine, with no form.
- `koalaty space <folder> --on <machine>` does it from a shell, in any folder there. See [Extending koalaty](extending.md#koalaty-space).

## How it looks

Once a space is on another machine, each machine has a heading row with its icon, and its spaces under it. The icon is in colour while the machine is up. The names are under `MACHINES` at the bottom of the sidebar.

```
 󱜿                           3

  ──────────────────────────
▌  webapp
▌   main +3 -1
   notes
    main

  ──────────────────────────
   webapp
    main                    ●
```

`j` and `k` walk across both groups. `{` and `}` jump from one machine to the other and land on the space used last there.

Everything in a space of another machine runs there: its tabs and its agents.

A program there cannot read your clipboard. `ctrl+v` in input mode sends an image on the clipboard to that machine and pastes its path. See [Pasting an image into a pane on another machine](copying.md#pasting-an-image-into-a-pane-on-another-machine).

## When a machine is offline

A machine's spaces, tabs and splits are saved in that machine's core. Koalaty keeps the last copy it read. While the machine is offline its spaces stay in the sidebar and its heading row says `offline`. No tab, pane, space, worktree or overlay can be started there, and its spaces cannot be closed. Koalaty says `<machine> is offline`, and for a space you try to close `<machine> is offline: its terminals cannot be ended now`. When the machine connects again, koalaty reads its layout and shows what is there now.

## Machine icons

`Machine: icons` in the command list opens one field per machine. Paste a Nerd Font glyph, or type its code such as `f233`. An empty field gives the default back. The icon heads the machine's spaces in the sidebar, stands before its name under `MACHINES`, and marks its agents. Without one, this machine is a laptop and other machines are a server.

## Limits

- Tab completion for paths works on this machine only.
- The order of the spaces and what you last looked at are saved on the machine koalaty runs on. Two koalaty instances on one core share spaces, tabs and splits, and overwrite each other's order.
- Git state, status lines and worktrees of a space on another machine are worked out there, so `git` has to be installed there. The `koalaty` commands for agents work there only when koalaty is installed there too.
