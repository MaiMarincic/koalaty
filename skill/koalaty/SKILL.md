---
name: koalaty
description: "Work in and set up koalaty, a keyboard-first terminal UI on herdr-core. Use when KOALATY_SPACE is set and the user asks to open, split, rename, pin or close a tab or pane, make a worktree, start another agent, or inspect or message another pane. Also use when the user asks how to do something in koalaty, or to change its config, keys, actions, overlays, plugins or agent status hooks."
---

# Koalaty

Koalaty shows herdr-core terminals as spaces, tabs and panes. A space is a folder on a machine with its tabs. The Herdr desktop app shows the same spaces, tabs and panes. `koalaty` says what is open, opens, names and closes spaces, tabs and panes, makes git worktrees, and prints JSON. The `hc` CLI talks to the terminals in them.

For questions about keys, or changes to the config, go to [Keys](#keys) and [Settings](#settings). Those work anywhere. For everything else check first that you are inside koalaty:

```sh
test -n "${KOALATY_SPACE:-}" && test -n "${HC_TERMINAL_ID:-}"
```

If the check fails, say so and stop.

| Variable | Meaning |
| --- | --- |
| `KOALATY_SPACE` | id of the space this pane is in |
| `HC_TERMINAL_ID` | this pane's terminal |
| `HC_SESSION` | the core session. `hc` reads it |

## Open a tab

A terminal with the label `herdr.space=<id>` becomes a new background tab of that space. A running koalaty or Herdr app gives it the tab, koalaty after about three seconds. While neither runs the terminal has no tab, and gets one when one of them starts. The user's visible tab does not change.

```sh
hc run --bg --name review --label "herdr.space=$KOALATY_SPACE" -- claude
```

`--name` is the handle for later commands, and what the tab shows. Names are unique among live terminals: 1-32 of `a-z 0-9 - _ .`. A terminal without the label is in no tab. Start it in another folder with `--cwd`.

That terminal is your child: it ends when your program ends, and `hc wait --children all` waits for it. Use it for helpers and dev servers.

`koalaty tab` starts a tab that stays when you end, in any space:

```sh
koalaty tab --name review -- claude "Review the diff on this branch."
koalaty tab --space <id from koalaty spaces> --name server -- npm run dev
```

Use it for an agent the user goes on with. It is not your child, so `hc wait --children` does not see it.

It runs on the space's machine. From a pane of that space it starts in your current folder, else in the space's folder. One word with spaces in it runs as a shell line. It prints the keys of the space (see Spaces), and `terminal` and `terminal_name`. It writes the tab itself, so the tab is there at once and no koalaty has to run. Without `--space` it uses yours. Without a command it starts a shell. On another machine the handle is `<machine>/<name>`.

## Spaces

```sh
koalaty spaces   # every space. Yours has "here": true
```

Each space has the keys `space`, `name`, `machine`, `path`, `tabs` and `here`. Pass its `space` to `koalaty tab --space`. `machine` is null on the machine koalaty runs on. A space is gone when its last tab closes. The user's visible space does not change.

Spaces of other machines are listed too, with `<machine>/` before the id.

`koalaty space` opens a new one, for a folder or a machine that has none:

```sh
koalaty space ~/Projects/webapp
koalaty space Projects/webapp --on devbox --name fix -- claude "Fix the failing test."
```

- `--on` takes a machine that `hc machine ls` lists as connected. A folder there is read from its home folder: write it without `~`, which your shell would turn into the home folder here.
- The first tab runs the command, or a shell. The output is that of `koalaty tab`.
- Every call opens one more space. Look in `koalaty spaces` first, and use `koalaty tab --space` when the folder has one.

In a pane on another machine, the `koalaty` commands see the spaces of that machine, and `hc machine ls` the machines it knows.

## What is open

```sh
koalaty here               # your space, tab, pane and terminal
koalaty tabs               # the tabs and panes of your space. --space <id> for another
koalaty agents             # every agent on every machine, the most urgent first
koalaty layout             # the raw core document herdr-app. --on <machine> for another
```

A pane in `koalaty tabs` has `pane`, `terminal`, `terminal_name`, `program`, `title`, `status`, `folder` and `here`. In `koalaty agents` the status `done` means finished and not looked at by the user, and `seconds` is how long it has had its status. Use `koalaty layout` only for what the others leave out, such as how a tab is split.

## Change what is open

```sh
koalaty split -- npm run dev                       # a pane to the right of yours
koalaty split --beside review --side down --name log -- tail -f app.log
koalaty rename tab "Fix login"                     # your tab. --tab <target> for another
koalaty rename space webapp --space <id>
koalaty pin review                                 # top of the agent lists. koalaty unpin review
koalaty close review                               # ends the program and closes the pane
```

A target is the id of a tab or a pane, or a terminal's address or name, with `<machine>/` in front on another machine. Without one it is your own pane.

- `--side` is `right`, `down`, `left` or `up`. A pane made this way stays when you end, as with `koalaty tab`.
- An empty name, `""`, takes a name away. Renaming a tab does not change the terminal's name for `hc`.
- `koalaty close <tab id>` ends every pane of the tab. A space goes with its last tab. It asks nothing and cannot be undone: look with `koalaty tabs` first.

## Git worktrees

`koalaty worktree` makes a git worktree of the repository your current folder is in and opens a space in it. With `--space` it is the repository of that space, on the machine that space is on. The user sees the new space under the repository's space. Do not run `git worktree add` yourself: the folder would be in the wrong place and in no space.

```sh
koalaty worktree feat/login --name login -- claude "Add the login form."
koalaty worktree fix/crash --base origin/main          # a shell in the new space
koalaty worktree feat/login --space <id> -- npm test   # from another space's repository
```

- Flags come before `--`, the command after it. Without a command the first tab is a shell.
- The folder is `~/.herdr/worktrees/<repository>/<branch>` on the space's machine, with `/` in the branch as `-`. The user's config can name another folder. Read `path` from the output.
- A branch that exists, here or on `origin`, is checked out. A new one starts from `--base`, else from the commit your checkout is on. Changes that are not committed stay behind.
- `.env` and `.envrc` are copied from your checkout when git does not bring them. `copied` lists them. direnv allows the copied `.envrc` only when it allows the one in your checkout. Otherwise a line on standard error says so, and the user has to run `direnv allow` there: do not run it yourself.
- A branch that is checked out already gives the space of that checkout, with `created` false. A command then starts as one more tab there. Without a command a space that is open already gets no tab.
- If it fails after the worktree was made, for example because the `--name` is taken, run it again with the cause fixed. It opens the worktree that is there.
- The output has the keys of a space, and `branch`, `created` and `copied`. `terminal` and `terminal_name` are there only when a tab was started: always for a new space, and for a space that was open already only with a command.

## Talk to it

```sh
hc send review "Review the diff on this branch."   # paste text, press enter
hc wait review                                     # until it stops working or needs someone
hc get review                                      # status.state, and its labels
hc read review                                     # screen and history
hc keys review esc                                 # press keys
hc kill review                                     # end it. The tab closes
```

`hc ls` lists live terminals with their labels. Use `hc wait` instead of sleeping. It comes back after 180 seconds at the latest, or after `--timeout`: that is no failure, wait again. Run `hc --help` for exact syntax and `hc --skill` for its manual.

| `status.state` | Meaning |
| --- | --- |
| `working` | in the middle of a turn. `hc send --if idle` does not type then |
| `done`, `idle` | the turn ended. Read what it says: the task may not be finished |
| `blocked` | it asks for a permission or an answer. `hc send` refuses. Tell the user, and do not answer for them or use `--force` |
| `error` | the turn failed. Read why |
| no status | a plain program, or an agent without a status hook (see [Settings](#settings)) |

## Rules

- Never kill, close, send to, or relabel a terminal you did not start, unless the user asks. The same goes for the names and pins of spaces and tabs that are not yours.
- Do not change the `herdr.space`, `herdr.tab`, `herdr.seen`, `herdr.pinned`, `space`, `role` or `app` labels of an existing terminal. Koalaty and the Herdr app own them.
- Do not write the core documents `herdr-app` and `koalaty` yourself. Use the commands above.
- A pane closes when its program ends, and a tab with its last pane. To keep output on screen, end the command with `; read`.
- Create a git worktree only when the user asks for one, or asks for work that has to be apart from this checkout. Never remove one: closing its space is the user's key, `d w`, and `d x` also deletes the space's git worktree.

## Keys

Koalaty's keys are the user's. You cannot press them from a pane, so tell the user which to press. Koalaty starts in normal mode, where these work. While typing, `ctrl+;` goes back to normal mode, and `ctrl+alt` with a key runs it from there.

| Key | Does |
| --- | --- |
| `space` | every command by name |
| `?` | all keys |
| `i` | type into the pane |
| `a t`, `a l`, `a j` | add a tab, a pane to the right, a pane below |
| `a s`, `a w` | add a space, a worktree |
| `j` `k`, `[` `]` | next and previous space, previous and next tab |
| `n`, `s h` | next agent that waits, list of agents |
| `h` | back to where the user was |
| `y y` | copy where the pane is, to paste to an agent |
| `,` | change keys |

These are the defaults. The user's own are in `keys.toml`.

## Settings

The files are in `$XDG_CONFIG_HOME/koalaty`, else `~/.config/koalaty`:

| File | Has |
| --- | --- |
| `config.toml` | `[keys]` with ctrl, `[theme]`, `[ui]`, `[sidebar]`, `[nvim]`, `[worktrees]`, `[[action]]`, `[[overlay]]` |
| `keys.toml` | other keys for normal-mode commands, such as `new_tab = "t n"` under `[normal]` |
| `plugins/<name>/` | plugins |

Neither file has to exist. Read it before you change it, and look a setting up instead of guessing it: the fields are in the [config guide](https://github.com/MaiMarincic/koalaty/blob/main/docs/src/config.md), and the command ids for `keys.toml` in [Extending koalaty](https://github.com/MaiMarincic/koalaty/blob/main/docs/src/extending.md#command-ids).

```toml
[[action]]              # a key that types into the focused agent
name = "compact"
key = "C"
agent = "claude"
send = "/compact"

[[action]]              # a key that runs a command in a new tab
name = "tests"
key = "T"
run = "cargo test"

[[overlay]]             # a full-screen program on a key
name = "lazygit"
key = "ctrl+g"
command = "lazygit"
```

An action's key replaces a built-in one. A letter that starts two-key commands, such as `a`, would take them all away: use a free letter or a capital.

After a change:

1. Run `koalaty doctor`. It lists each setting it could not use, with the reason.
2. Tell the user to pick `Config: reload` in the command list (`space`). No restart is needed.

`koalaty doctor` is also the first step when something does not work.

An agent that shows no status needs a hook. `koalaty hooks` lists the harnesses and what each needs, and `koalaty hooks install <harness>` adds it. It changes that harness's settings file, so show the user `--dry-run` first.

`koalaty plugins` lists the plugins, and `koalaty plugins check <folder>` tests one. A plugin runs with the user's rights: never run `koalaty plugins allow` unless the user asks for it.
