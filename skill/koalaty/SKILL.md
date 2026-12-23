---
name: koalaty
description: "Open tabs, make git worktrees, start agents and read other panes in koalaty, a terminal UI on herdr-core. Use only when KOALATY_SPACE is set and the user asks to open a tab, make a worktree, start another agent, or inspect or message another pane."
---

# Koalaty

Koalaty shows herdr-core terminals as spaces, tabs and panes. A space is a folder on a machine with its tabs. The Herdr desktop app shows the same spaces, tabs and panes. `koalaty` lists spaces, opens tabs, makes git worktrees and prints JSON. The `hc` CLI talks to the terminals in them.

Check that you are inside koalaty before anything else:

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

It runs on the space's machine. From a pane of that space it starts in your current folder, else in the space's folder. It prints the keys of the space (see Spaces), and `terminal` and `terminal_name`. It writes the tab itself, so the tab is there at once and no koalaty has to run. Without `--space` it uses yours. Without a command it starts a shell. On another machine the handle is `<machine>/<name>`.

## Spaces

```sh
koalaty spaces   # every space. Yours has "here": true
```

Each space has the keys `space`, `name`, `machine`, `path`, `tabs` and `here`. Pass its `space` to `koalaty tab --space`. `machine` is null on the machine koalaty runs on. A space is gone when its last tab closes. The user's visible space does not change.

In a pane on another machine, `koalaty spaces` and `koalaty tab` see the spaces of that machine.

## Git worktrees

`koalaty worktree` makes a git worktree of the repository your space is in and opens a space in it. With `--space` it is the repository of that space, on the machine that space is on. The user sees the new space under the repository's space. Do not run `git worktree add` yourself: the folder would be in the wrong place and in no space.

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
- The output has the keys of a space, and `branch`, `created` and `copied`. `terminal` and `terminal_name` are there only when a tab was started: always for a new space, and for a space that was open already only with a command.

## Talk to it

```sh
hc send review "Review the diff on this branch."   # paste text, press enter
hc wait review                                     # until it stops working
hc read review                                     # screen and history
hc keys review esc                                 # press keys
hc kill review                                     # end it. The tab closes
```

`hc ls` lists live terminals with their labels. Use `hc wait` instead of sleeping. Run `hc --help` for exact syntax.

## Rules

- Never kill, send to, or relabel a terminal you did not start, unless the user asks.
- Do not change the `herdr.space`, `herdr.tab`, `herdr.seen`, `herdr.pinned`, `space`, `role` or `app` labels of an existing terminal. Koalaty and the Herdr app own them.
- Do not write the core documents `herdr-app` and `koalaty`.
- A pane closes when its program ends, and a tab with its last pane. To keep output on screen, end the command with `; read`.
- Create a git worktree only when the user asks for one, or asks for work that has to be apart from this checkout. Never remove one: closing a space is the user's key, `d w`, and `d x` also deletes the space's git worktree.
