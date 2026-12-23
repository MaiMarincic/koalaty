# Extending koalaty

Koalaty has a handful of places where your own commands, programs and scripts plug in. This page lists them, and what each can and cannot do. [Plugins](plugins.md) have a page of their own.

| You want | Use | Where |
| --- | --- | --- |
| a key that types into the agent | an action with `send` or `keys` | `config.toml` |
| a key that runs a command | an action with `run` | `config.toml` |
| a line of your own in the top row | an action with `status` | `config.toml` |
| a full-screen tool on a key | an overlay | `config.toml` |
| other keys for the built-in commands | the key settings | `keys.toml` |
| a script or an agent that opens tabs, spaces and worktrees | the `koalaty` commands | any shell in a pane |
| a program that shows up as an agent | a status report, OSC 7501 | the program itself |
| to read or mark what koalaty shows | the core's labels and `hc` | any shell |
| commands, pickers, text in the bars or a panel from a program of yours, or a set of actions to share | a [plugin](plugins.md) | a folder in `~/.config/koalaty/plugins` |

## Actions

An `[[action]]` in `config.toml` is a command of your own. It gets a key, a row in the list on `q` and a row in the command list. [Config file and your own actions](config.md#actions) has every field.

```toml
# A key that types into the focused agent.
[[action]]
name = "compact"
key = "C"
agent = "claude"
send = "/compact"

# A key that runs a command in a new tab, in the focused pane's folder.
[[action]]
name = "tests"
key = "T"
run = "cargo test"
```

What an action cannot do: read the screen, ask a question, or act on another pane than the focused one. For that, let `run` start a script that uses the commands below. The script runs in a tab of the space, so it has `KOALATY_SPACE`.

```toml
[[action]]
name = "review in a worktree"
key = "R"
run = "koalaty worktree review/$(date +%s) -- claude 'Review the last commit.'"
```

## Status lines

An action with `status` and `show = true` puts the first line a command prints into the top row, and runs it again every `interval` seconds.

```toml
[[action]]
name = "k8s"
status = "kubectl config current-context 2>/dev/null || echo none"
show = true
interval = 60
```

- It runs for the visible space, in the folder the space was made in, on the space's machine, under that folder's direnv.
- The top row shows `k8s` and the line, cut to 48 columns.
- Give the same action a `key` and `run`, and the status has a key that acts on it. The `aws` action in [`config.example.toml`](https://github.com/MaiMarincic/koalaty/blob/main/config.example.toml) logs in that way.
- `spaces = ["backend"]` keeps it to the spaces of that name.

Keep the command cheap. It runs for as long as the space is on screen.

## Overlays

An `[[overlay]]` is a program that fills the screen on a key and hides on the same key, running on. Use it for a tool with a screen of its own: a git client, a task list, a log viewer, a database shell.

```toml
[[overlay]]
name = "lazygit"
key = "ctrl+g"
command = "lazygit"
```

- Each space gets its own, started in the space's folder on the space's machine. `global = true` makes it one for all spaces, and `local = true` runs it on this machine.
- A per-space overlay gets `KOALATY_SPACE`, so it can call the commands below.
- An overlay named `nvim` replaces the built-in Neovim. `[nvim] command` is the shorter way to give Neovim other arguments.

More in [Neovim and other overlays](overlays.md).

## Rebinding keys

`,` opens the key settings, and [Changing keys](keys.md) explains them. The changes are in `keys.toml` next to `config.toml`, by command id:

```toml
[normal]
search_agents = "x"
new_tab = "t n"
```

A key is one character or two, written with a space between them. `space` is the space bar. A command with an empty key, `""`, has none.

### Command ids

Every command of normal mode, in the order of the command list.

| Id | Command | Default key |
| --- | --- | --- |
| `search_all` | Search: everything | `s a` |
| `search_agents` | Search: agents, most urgent first | `s h` |
| `search_projects` | Search: spaces, last used first | `s r` |
| `scope_all` | Scope: every space | `g a` |
| `scope_projects` | Scope: pick projects | `g p` |
| `search_spaces` | Search: spaces by machine | `s s` |
| `search_keys` | Search: keys and commands | `s k` |
| `settings` | Settings: keys | `,` |
| `next_agent` | Agent: next that waits | `n` |
| `previous_agent` | Agent: previous that waits | `p` |
| `agent_next` | Agent: next in the sidebar | `J` |
| `agent_previous` | Agent: previous in the sidebar | `K` |
| `agent_back` | Agent: back, to the agent visited before | `H` |
| `agent_forward` | Agent: forward, to the agent visited after | `L` |
| `pin_agent` | Agent: pin or unpin | `m` |
| `alternate` | Previous place |  |
| `back` | Back: the place visited before | `h` |
| `forward` | Forward: the place visited after | `l` |
| `next_space` | Space: next | `j` |
| `previous_space` | Space: previous | `k` |
| `next_group` | Space: next machine | `}` |
| `previous_group` | Space: previous machine | `{` |
| `move_space_down` | Space: move down in the list |  |
| `move_space_up` | Space: move up in the list |  |
| `new_space` | Space: add, in this folder and on this machine | `a s` |
| `new_global_space` | Space: add in another folder, with a form |  |
| `new_machine_space` | Space: add on a machine you pick, in its home folder |  |
| `new_worktree` | Space: add a git worktree of this repository | `a w` |
| `rename_space` | Space: rename | `r s` |
| `remove_space` | Space: close | `d w` |
| `remove_worktree` | Space: close and delete its worktree | `d x` |
| `copy_info` | Copy: where this pane is, for an agent | `y y` |
| `copy_folder` | Copy: the folder of this pane | `y f` |
| `add_machine` | Machine: add |  |
| `machine_icons` | Machine: icons |  |
| `connect_machine` | Machine: reconnect |  |
| `remove_machine` | Machine: remove |  |
| `next_tab` | Tab: next | `]` |
| `previous_tab` | Tab: previous | `[` |
| `new_tab` | Tab: add | `a t` |
| `rename_tab` | Tab: rename | `r t` |
| `close_tab` | Tab: close | `d t` |
| `focus_left` | Pane: focus left |  |
| `focus_down` | Pane: focus down |  |
| `focus_up` | Pane: focus up |  |
| `focus_right` | Pane: focus right |  |
| `split_right` | Pane: add to the right | `a l` |
| `split_down` | Pane: add below | `a j` |
| `split_left` | Pane: add to the left | `a h` |
| `split_up` | Pane: add above | `a k` |
| `move_left` | Pane: move left | `r H` |
| `move_down` | Pane: move down | `r J` |
| `move_up` | Pane: move up | `r K` |
| `move_right` | Pane: move right | `r L` |
| `resize_left` | Pane: resize left | `r h` |
| `resize_down` | Pane: resize down | `r j` |
| `resize_up` | Pane: resize up | `r k` |
| `resize_right` | Pane: resize right | `r l` |
| `zoom` | Pane: zoom | `z` |
| `close_pane` | Pane: close | `d d` |
| `sidebar` | Sidebar: show or hide | `e` |
| `sidebar_wider` | Sidebar: wider | `r e` |
| `sidebar_narrower` | Sidebar: narrower | `r E` |
| `actions` | Actions: pick one from the config | `q` |
| `visual` | Copy text: visual mode | `v` |
| `visual_search` | Visual: search the pane, up from the bottom | `/` |
| `visual_links` | Visual: open a URL or file on screen | `f` |
| `visual_yank` | Visual: copy the line of the pane's cursor | `y l` |
| `nvim_ready` | Neovim: keep ready in this space |  |
| `nvim_close` | Neovim: close |  |
| `commands` | Commands: every command by name | `space` |
| `input` | Input mode | `i` |
| `normal` | Normal mode |  |
| `help` | Help: keys | `?` |
| `quit` | Quit koalaty | `Q` |

Digits, `ctrl+u` and `ctrl+d` are not commands with an id. They are fixed.

The keys with `ctrl`, which are `leave_input`, `nvim_toggle`, the `layer` and the keys of overlays and actions, are in `config.toml`.

## The `koalaty` commands

These commands are made for scripts and coding agents. They print JSON, do not move you to another space, tab or pane, and work when no koalaty runs, because they write the layout themselves. Each answers `--help`. One whose output goes to a reader that left, as in `koalaty spaces | head -1`, ends quietly with status 0.

```sh
koalaty spaces
koalaty space [<folder>] [--on <machine>] [--name <name>] [-- command...]
koalaty tab [--space <id>] [--name <name>] [command...]
koalaty worktree <branch> [--base <ref>] [--space <id>] [--name <name>] [-- command...]

koalaty here
koalaty tabs [--space <id>]
koalaty agents
koalaty layout [--on <machine>]

koalaty split [--beside <target>] [--side right|down|left|up] [--name <name>] [-- command...]
koalaty rename space <name> [--space <id>]
koalaty rename tab <name> [--tab <target>]
koalaty close <target>
koalaty pin [<target>]
koalaty unpin [<target>]
```

A target is the id of a tab or a pane, or a terminal's address or name, such as `t7`, `review` or `devbox/review`. Without one, a command means the pane it runs in.

### `koalaty spaces`

Lists every space, as an array.

```json
[
  {
    "here": true,
    "machine": null,
    "name": "webapp",
    "path": "/home/me/Projects/webapp",
    "space": "sp3f2a9c0e5b7d41f8a6c2e9b4d7f1a3c5",
    "tabs": 2
  }
]
```

| Key | Meaning |
| --- | --- |
| `space` | the id. A space on another machine has `<machine>/<id>` |
| `name` | the name the sidebar shows |
| `machine` | the machine's name, and `null` for the one the command runs on |
| `path` | the folder the space was made in |
| `tabs` | how many tabs it has |
| `here` | whether it is the space of this pane, which is the one `KOALATY_SPACE` names |

### `koalaty space`

Opens a new space in a folder. Its first tab runs the command, or a shell. The space does not come to the front.

```sh
koalaty space ~/Projects/webapp
koalaty space Projects/webapp --on devbox --name fix -- claude "Fix the failing test."
```

- `--on` names a machine that `hc machine ls` lists as connected. The machine needs no space yet.
- On this machine a folder is read from where you are. On another one it is read from the home folder there. Write it without `~`, which your shell would turn into your own home folder. Without a folder it is the home folder.
- Every call opens one more space, also when the folder has one. `koalaty spaces` shows what is there.
- `--name` names the terminal and the tab, not the space.
- It prints the keys of the space, and `terminal` and `terminal_name`.

### `koalaty tab`

Starts a command, or a shell, as a new tab at the end of a space. The tab does not come to the front.

```sh
koalaty tab --name server -- npm run dev
koalaty tab --space sp3f2a9c0e5b7d41f8a6c2e9b4d7f1a3c5 --name review -- claude "Review the diff."
```

- Without `--space` it uses the space of the pane it runs in.
- `--name` names the terminal and the tab. The core wants names of live terminals to be unique.
- Flags end at the first word that is not one, or at `--`. One word with spaces in it runs as a shell line.
- From a pane of that space, the tab starts in the folder you are in. Otherwise it starts in the space's folder.
- It prints the keys of the space, and `terminal`, the address for `hc`, and `terminal_name`.

### `koalaty worktree`

Makes a git worktree of the repository a space is in and opens a space in it, as `a w` does.

```sh
koalaty worktree feat/login --name login -- claude "Add the login form."
```

- It prints the keys of the space, and `branch`, `created` and `copied`, the list of files it copied. `terminal` and `terminal_name` are there when it started a tab.
- When direnv does not allow the `.envrc` of the checkout, the copy is left blocked and a line on standard error says so. Run `direnv allow` there yourself.
- A branch that is checked out already gives the space of that checkout, with `created` false.
- It reads `[worktrees]` from `config.toml`.

[Agents](agents.md#commands-for-agents) has the rules for branches and folders.

### `koalaty here`, `tabs`, `agents` and `layout`

They only read.

- `here` prints the keys of the space, and `tab`, `tab_name`, `pane`, `terminal` and `terminal_name`. It goes by the layout, so it also works in a terminal the Herdr app started.
- `tabs` prints an array of tabs with `tab`, `name`, `space`, `here` and `panes`. A pane has `pane`, `terminal`, `terminal_name`, `program`, `title`, `status`, `folder` and `here`.
- `agents` prints an array over every space and machine, with `agent`, `status`, `seconds` since the status changed, `pinned`, `title`, `here`, and the terminal, pane, tab and space it is in. `status` is the word the sidebar uses: `blocked`, `done`, `working` or `idle`.
- `layout` prints the document `herdr-app`, also one koalaty cannot read. Ids and terminals in it are without the machine's name. Its format is the Herdr app's and may change with it, so prefer the other three.

```sh
koalaty agents | jq -r '.[] | select(.status == "blocked") | .terminal'
```

### `koalaty split`, `rename`, `close` and `pin`

They change the layout, and koalaty and the Herdr app show it at once.

- `split` puts the new pane to the right of the target, or on the `--side` you name. Beside a tab is beside its last pane. It prints the tab, as `tabs` does.
- `rename` with an empty name, `""`, takes the name away. The name of a terminal, which `hc` uses, stays.
- `close` ends the program of a pane. The tab goes with its last pane, and the space with its last tab. With the id of a tab it closes all of the tab's panes. It asks nothing, always needs a target, and refuses the pane it runs in.
- `pin` and `unpin` set the pin that `m` sets.

### Errors

A command that fails prints `Error:` and the reason to stderr, and exits with a code that is not zero.

| It says | Why |
| --- | --- |
| `name the space with --space: this pane is in none` | `KOALATY_SPACE` is not set |
| ``no space <id> (see `koalaty spaces`)`` | no space has that id |
| `the saved state is from an older koalaty. Start koalaty once to convert it` | see the [FAQ](faq.md#the-saved-state-is-from-an-older-koalaty) |
| `no folder "<folder>" on <machine>` | `koalaty space` with a folder that is not there |
| ``no machine <name> (see `hc machine ls`)`` | `--on` names a machine the core does not have, or one that is not connected |
| ``no tab, pane or terminal <target> (see `koalaty tabs` and `koalaty agents`)`` | nothing open has that id, address or name |
| `this terminal is in no pane` | a command without a target, in a terminal that koalaty does not show |
| `this command runs in there` | `koalaty close` on its own pane or tab |
| `<folder> is in no git repository` | `koalaty worktree` outside git |
| a sentence that the layouts are read-only, or that a layout has a shape koalaty cannot read | koalaty writes no layout on that machine. See [Compatibility](compatibility.md#a-newer-or-older-core) |

### On another machine

In a pane on another machine the commands talk to that machine's core. They need `koalaty` installed there, and they see the spaces of that machine. Ids are then without the machine's name, and `machine` is `null`.

## `KOALATY_SPACE` and the core's variables

| Variable | Set by | Meaning |
| --- | --- | --- |
| `KOALATY_SPACE` | koalaty | the id of the space the terminal was started in |
| `HC_TERMINAL_ID` | the core | the terminal the program runs in |
| `HC_SESSION`, `HC_SOCKET` | you, or the core | which core `hc` and koalaty talk to |

Koalaty sets `KOALATY_SPACE` on every pane, tab and per-space overlay it starts, and on what `koalaty space`, `koalaty tab` and `koalaty worktree` start. A terminal the Herdr app started does not have it. A script that needs the space there reads the label `herdr.space` of its terminal with `hc get "$HC_TERMINAL_ID"`.

A check that a script runs inside koalaty:

```sh
test -n "${KOALATY_SPACE:-}" && test -n "${HC_TERMINAL_ID:-}"
```

## The core's labels

The core keeps labels on every terminal. `hc ls` shows them, and `hc label <terminal> key=value` sets one. Koalaty and the Herdr app use these:

| Label | Value | Meaning |
| --- | --- | --- |
| `herdr.space` | a space id | the terminal belongs to this space |
| `herdr.tab` | a tab id | the terminal belongs to this tab |
| `herdr.seen` | a number | the last turn of the agent someone looked at |
| `herdr.pinned` | `1` | the agent is pinned |
| `ovis.workspace`, `ovis.tab` | names | what Ovis calls the space and the tab |
| `app=koalaty`, `role`, `space` | | an overlay's terminal: the overlay's name and its space |

What you can build on them:

- **A background tab.** Start a terminal with `herdr.space` and it becomes a tab of that space, in koalaty and in the Herdr app.

  ```sh
  hc run --bg --name server --label "herdr.space=$KOALATY_SPACE" -- npm run dev
  ```

  The terminal is a child of the program that started it and ends with it. `koalaty tab` starts one that stays. Koalaty or the app has to run to give the terminal its tab, about three seconds after it starts.

- **A pane in a tab you know.** Add `herdr.tab=<tab id>` and the terminal becomes a pane of that tab, to the right of its last pane. `y y` copies the ids of the focused pane's space and tab.

- **A pin from a script.** `hc label <terminal> herdr.pinned=1` pins an agent, and `herdr.pinned=` unpins it.

Leave the labels of terminals you did not start alone, and do not write the documents `herdr-app` and `koalaty` yourself. Both clients write them with a version check, and a write of your own can drop a change of theirs.

## Agent status

Koalaty shows a program as an agent when the core has a status for its terminal. The core reads it from an escape sequence the program, or a hook of it, writes to its terminal:

```sh
printf '\033]7501;state=%s:app=%s\033\\' working my-agent
```

| Field | Values |
| --- | --- |
| `state` | `idle`, `working`, `done`, `blocked`, `error`. `clear` takes the status away |
| `app` | the program's name. The agents panel shows it, and the sidebar picks the icon by it |
| `kind` | optional. What blocks the agent, such as `permission` |

- `blocked` and `error` show as needs you. `working` shows as working. Any other state shows as done until someone looked, and as idle after.
- Send it only inside a core terminal, which is when `HC_TERMINAL_ID` is set.
- A hook that has no terminal of its own writes to the terminal of its parent process. `koalaty hooks script` installs a script that does that and prints its path. [Coding agent harnesses](harnesses.md#other-harnesses) says how to wire it to another agent.

## What agents are taught

`koalaty --skill` prints a skill file that teaches a coding agent the commands and labels of this page. The same file is in `skill/koalaty`. `koalaty --skill agents` prints it as a section for `AGENTS.md`, and `koalaty --skill spin-off` prints a second skill, for handing a topic to another agent. Give it to your agent, and "start a second agent to review this in a worktree" works.

## What is not there

- Nothing of yours runs inside koalaty's process. A [plugin](plugins.md)'s program is a process of its own that koalaty talks to.
- No scripting language. A plugin is written in whatever its program is written in.
- No events outside a plugin. `hc events` follows the core's events, and `hc wait` waits for an agent.
- No change to how panes are drawn. Colours come from [`[theme]`](config.md#colours), and a plugin draws in its segments and its panel.
- Herdr mods do not run. [Plugins](plugins.md#herdr-mods) says what is shared with them.

If you need one of these, open a feature request and say what you are building.
