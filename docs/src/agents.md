# Agents

Koalaty treats a coding agent as a program that reports a status. It shows that status everywhere and gives you keys to act on it.

## Status

An agent is in one of four states, the same four the Herdr app shows.

| Mark | State | Meaning |
| --- | --- | --- |
| yellow `●` | working | the agent works |
| red `!` | needs you | the agent is blocked or failed. The pane's frame says `blocked` |
| green `●` | done | the agent finished and nobody has looked at it yet |
| faint `○` | idle | the agent finished and someone looked |

The sidebar shows these marks. The tab bar and the pane's frame show a dot in the state's colour. The frame adds the word: `working`, `blocked`, `done` or `idle`.

For the marks to work, the agent must report its status. See [Coding agent harnesses](harnesses.md) for what each harness needs. A program that reports nothing is not listed as an agent.

## Looking is shared

Koalaty, the Herdr app and the phone app share what you looked at through the terminal label `herdr.seen`. Koalaty marks an agent as seen when you go to input or visual mode in its pane, while koalaty's terminal has the keyboard. `done` then becomes `idle` on every client. Switching to a space and away again in normal mode marks nothing, so an answer you have not read stays `done`. An agent that finishes while you are in input mode in its pane is seen at once.

## Pins

`m` pins the focused pane's agent to the top of the agent lists. `m` again unpins it. The command list has it as `Agent: pin or unpin`. A pinned agent is listed under `Pinned` only, whatever its state.

The pin is the terminal label `herdr.pinned`. The Herdr app shows the same pins, and a pin made in the app shows in koalaty. A pin ends with its terminal.

## In the sidebar

A space shows one mark per agent on its second row, the most urgent first, six at most. The tabs in the bottom row have the dot of their own agent.

Under the spaces, the sidebar lists every agent that reports a status.

```
 AGENTS ─────────────────────
 Pinned 1
   website           2h   ○
    deploy

 Needs you 1
   koalaty           3m   !
    Which test?

 Done 1
   mobile-app       <1m   ●
    Fix the sync

 Working 2
   webapp            5m   ●
    tests
   notes            <1m   ●
    Fix typos

 Idle 1
▌  ~                12m   ○
▌   Claude Code
```

- The groups are `Pinned`, `Needs you`, `Done`, `Working` and `Idle`, in this order, each with its count and an empty row before the next. A group without an agent is left out. Inside a group the agent that changed last is first.
- An agent has two rows. The first has the icon of its program and the space's name. On the right are how long the agent has had its status, the icon of its machine, and the mark. The time reads `<1m`, `5m`, `2h` or `3d`.
- The second row is the tab's name if someone named the tab, else what the agent says it is doing, else its program.
- Claude, Codex, Gemini, Copilot, Cursor, OpenCode, Pi, Amp and Crush have their own icon, and other programs a robot. Claude's and Codex's are at `U+EC82` and `U+EC81` of the font, which an older Nerd Font may lack. See [Compatibility](compatibility.md#fonts).
- The agent in the focused pane is a lighter block with a bar at its left edge, like the visible space.
- The agents have the lower half of the sidebar, as in the Herdr app. The spaces scroll in the upper half. A group that needs more rows than its share takes the ones the others leave. Agents that still do not fit give way to a line `+N more`.
- With the sidebar narrowed to some projects, the list has the agents of the listed spaces. Agents that need you or are done elsewhere are counted in a last line, ` 2 waiting outside the scope`, with the mark of the most urgent. `n` still goes to them. See [Projects and scope](projects.md).

## Going to them

| Key | Does |
| --- | --- |
| `n` | next agent that needs you or is done |
| `p` | previous agent that needs you or is done |
| `m` | pin or unpin the agent in the focused pane |
| `s h` | list of every agent |
| `h` | back to where you were |
| `J` `K` | next, previous agent, in the sidebar's order |
| `H` `L` | back, forward through visited places, agents only |

`n` crosses spaces and machines, whatever the sidebar's scope, and goes around at the end. An agent that is done stops waiting when you go to input or visual mode in its pane. One that needs you waits until it reports something else. Going past it in normal mode leaves it `done`, so `n` comes back to it. With nobody waiting, `n` says `no agent is waiting`.

## Sending a message

In input mode, `enter` in an agent's pane leaves input mode when the agent starts to work. You send the message and are in normal mode, ready for `n` or `h`. See [Modes](modes.md#enter-in-an-agents-pane).

## The agents panel

`s h` lists every agent in the same order, whatever the sidebar's scope. The title counts the ones that need you, are done and work.

```
╭ Agents · 1 need you · 1 done · 2 working ───────────────────────────────╮
│ ❯ type to filter                                                        │
│                                                                         │
│▎1 ● website  Claude Code  ·  deploy  ·  pinned                  idle 2h │
│ 2 ● koalaty@devbox  Claude Code  ·  Which test?            needs you 3m │
│ 3 ● mobile-app  Claude Code  ·  Fix the sync                   done <1m │
│ 4 ● webapp  Claude Code  ·  tests                            working 5m │
│ 5 ● notes  Claude Code  ·  Fix typos                        working <1m │
│ 6 ● ~  Claude Code                                             idle 12m │
╰──────────────────────────────────────────────────────────────────── 6/6 ╯
```

With nothing typed, the digit of a row goes there. A row shows the space, the machine when it is another one, the program the agent reports, the tab's name or what the agent says it is doing, and `pinned`.

## Starting agents by default

Set Command in the New space form to your agent, for example `claude`. The first pane of every new tab in that space then starts it. Leave it empty for a shell.

## Shortcuts that type into the agent

An action in the config can type text or press keys in the focused pane. That turns things you do often in an agent into one key.

```toml
[[action]]
name = "model"
key = "M"
agent = "claude"
send = "/model"
```

`M` in normal mode now types `/model` into the pane and presses enter, if the pane runs `claude`. More in [Config file and your own actions](config.md).

## Tabs that agents open

Every terminal koalaty starts in a space gets the environment variable `KOALATY_SPACE`, the id of its space on that machine.

When an agent starts a core terminal with the label `herdr.space=$KOALATY_SPACE`, that terminal becomes a background tab of the same space, in koalaty and in the Herdr app. A dev server the agent starts is then one `]` away from the agent. Add `herdr.tab=<tab id>` and it becomes a pane of that tab instead, to the right of its last pane.

Koalaty or the Herdr app gives such a terminal its tab about three seconds after it starts. One of them has to run for that. `koalaty tab` below writes the tab itself and needs neither.

## Commands for agents

These commands are for agents and scripts. They print JSON and do not move you to another space, tab or pane.

| Command | Does |
| --- | --- |
| `koalaty spaces` | lists every space |
| `koalaty space [<folder>] [--on <machine>] [--name <name>] [-- command...]` | opens a new space in a folder. The first tab runs the command, or a shell |
| `koalaty tab [--space <id>] [--name <name>] [command...]` | starts a command, or a shell, as a background tab of a space |
| `koalaty worktree <branch> [--base <ref>] [--space <id>] [--name <name>] [-- command...]` | makes a git worktree and opens a space in it. The first tab runs the command, or a shell |
| `koalaty here` | says which space, tab and pane the command runs in |
| `koalaty tabs [--space <id>]` | lists the tabs of a space and the panes in them |
| `koalaty agents` | lists every agent with its status, the most urgent first |
| `koalaty layout [--on <machine>]` | prints the core document `herdr-app` as it is |
| `koalaty split [--beside <target>] [--side right\|down\|left\|up] [--name <name>] [-- command...]` | starts a command, or a shell, in a new pane beside another |
| `koalaty rename space <name> [--space <id>]` | names a space |
| `koalaty rename tab <name> [--tab <target>]` | names a tab |
| `koalaty close <target>` | ends and closes a pane, or a whole tab |
| `koalaty pin [<target>]`, `koalaty unpin [<target>]` | pins an agent, or takes the pin away |

A target is the id of a tab or a pane, or a terminal's address or name. Without one, a command means the pane it runs in. `koalaty close` always needs one.

`koalaty spaces` describes each space with the keys `space`, `name`, `machine`, `path`, `tabs` and `here`. The space of `koalaty tab` defaults to the one of the pane the command runs in. The commands write the layout themselves, so the new tab shows at once in koalaty and in the Herdr app, and is there when no koalaty runs.

`koalaty space` opens a space in a folder that has none, and with `--on` on another machine, also when that machine has no space yet. A folder on another machine is read from its home folder, so `Projects/webapp` is `~/Projects/webapp` there. Every call opens one more space.

`koalaty worktree` does what `a w` does, from the repository the space is in. It prints the new space with the keys of `koalaty spaces`, and `branch`, `created` and `copied`. `terminal` and `terminal_name` are there when it started a tab.

- The worktree is in `~/.herdr/worktrees/<repository>/<branch>`, and its space is listed under the space of the repository.
- A branch that exists is checked out. A new one starts from `--base`, else from where the space is.
- A branch that is checked out already gives the space of that checkout, with `created` false. When no space is open there, one is opened with a first tab. When one is, a command starts as one more tab, and without a command no tab is started.
- The first tab runs the command you give, or a shell. `a w` starts the space's own command instead.
- Flags come before `--`, and the command after it.

The commands also work in a pane on another machine, when koalaty is installed there. They then see the spaces of that machine.

`koalaty --skill` prints a skill file that teaches all of this to coding agents. The same file is in `skill/koalaty` in the repo.

[Extending koalaty](extending.md) has the output of each command and what a script can build on them.
