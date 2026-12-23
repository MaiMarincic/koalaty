# Config file and your own actions

The config is `~/.config/koalaty/config.toml`, or `$XDG_CONFIG_HOME/koalaty/config.toml` when that variable is set. Every setting is optional. Without the file, koalaty uses the defaults shown here. [`config.example.toml`](https://github.com/MaiMarincic/koalaty/blob/main/config.example.toml) in the repo is a file to start from.

After a change, pick `Config: reload` in the command list. It reads `config.toml` and `keys.toml` again.

A mistake costs the setting it is in, not the start. See [Mistakes in the file](#mistakes-in-the-file).

Actions and overlays can also come from a [plugin](plugins.md), a folder to share.

## Keys with ctrl

```toml
[keys]
leave_input = "ctrl+;"          # input mode to normal mode
nvim_toggle = "ctrl+'"          # show or hide Neovim
layer = "ctrl+alt"              # with a key: that normal-mode key, from any mode
pane_focus = true               # ctrl+h/j/k/l focus panes
normal_after_submit = true      # enter that sets an agent to work leaves input mode
```

Set `layer` to `""` to turn it off. That also turns off `ctrl+alt` and `alt` with a digit for tabs. Shift cannot be part of the layer, because a key with shift is another key: `layer = "alt+shift"` is named as a mistake and `ctrl+alt` is used.

A key is written as `ctrl+;`, `ctrl+alt+p`, `shift+tab`, `f5` or `M`. The modifiers are `ctrl`, `alt`, `shift` and `super`, and the named keys `enter`, `esc`, `tab`, `space`, `backspace`, `delete`, `insert`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown` and `f1` to `f12`.

With `normal_after_submit`, `enter` in the pane of an agent leaves input mode when the agent starts to work. `false` keeps you in input mode. See [Modes](modes.md#enter-in-an-agents-pane).

Normal-mode keys are not in this file. Change them in the [key settings](keys.md).

## Looks and programs

```toml
[sidebar]
width = 30                         # columns, 16 to 60

[nvim]
command = ["nvim"]

[ovis]
enabled = true

[worktrees]
directory = "~/.herdr/worktrees"   # a w makes <directory>/<repository>/<branch>
copy = [".env", ".envrc"]         # files a new worktree gets from its checkout
```

`r e` and `r E` change the sidebar's width while koalaty runs. That width is saved and comes before `[sidebar] width`.

`[nvim] command` is a list: the program and its arguments. `[ovis]` is explained under [Integrations](integrations.md#ovis-your-terminals-on-a-phone), and `[worktrees]` under [Spaces](spaces.md#a-space-in-a-new-git-worktree).

## Colours

Koalaty draws its own parts in Catppuccin Mocha: the sidebar, the top and the bottom row, the frames and the dialogs. `[theme]` picks another theme and changes single colours. What a program in a pane draws keeps that program's colours.

```toml
[theme]
name = "catppuccin-latte"   # a built-in theme to start from
accent = "#8839ef"          # then any colour by its key
faint = "bright-black"
```

| `name` | Is |
| --- | --- |
| `catppuccin-mocha` | the default, for a dark terminal |
| `catppuccin-latte` | for a light terminal |
| `terminal` | the 16 colours of your terminal's own palette, so koalaty follows whatever theme the terminal has. Backgrounds are the terminal's: what is selected shows by its bar and its bold text |
| `none` | no colours at all |

A colour is written in one of four ways.

| Written as | Is |
| --- | --- |
| `"#rrggbb"` | that colour |
| `"blue"`, `"bright-black"` | one of the terminal's 16: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, and each with `bright-` in front |
| `208` | one of the terminal's 256, by number |
| `"default"` | the terminal's own text or background colour |

Every colour koalaty uses has a key.

| Key | Colours |
| --- | --- |
| `text` | names, values and most of what is read |
| `bright` | text on the highlight of the tab and the space you are in |
| `muted` | details, labels, what an agent is doing |
| `faint` | hints, counts, idle agents |
| `accent` | the focused pane's frame, the dialogs' frames, normal mode, what is selected or matched |
| `violet` | visual mode, the branch in the top row |
| `green` | done and connected, input mode, lines added |
| `yellow` | working and connecting, pending keys, the keys in the help |
| `red` | blocked and offline, lines deleted, conflicts |
| `teal` | machines that are up, commits ahead and behind |
| `peach` | the icon of some agents |
| `on_accent` | text on a mode badge and on the bar on top of the sidebar |
| `on_accent_muted` | the count on that bar |
| `sidebar_bg` | the sidebar |
| `bar_bg` | the top row, the bottom row and the dialogs |
| `panel_bg` | the space and the agent you are in, in the sidebar. A field of a form |
| `select_bg` | the selected row of a list. The field of a form you type in |
| `here_bg` | the tab you are in, in the bottom row |
| `title_bg` | the bar on top of the sidebar |
| `frame` | the frame of a pane that is not focused |
| `rule` | the lines after the headings of the sidebar |

Without a `[theme]`, koalaty follows [`NO_COLOR`](https://no-color.org): when that variable is set and not empty, it draws without colours. A `[theme]` in your config counts for more than the variable.

## Icons

```toml
[ui]
icons = "nerd"   # "nerd", "unicode" or "ascii"
```

| `icons` | Draws with |
| --- | --- |
| `nerd` | the default. It needs a [Nerd Font](https://www.nerdfonts.com/) for the branch, the koala, the machines and the agents |
| `unicode` | characters most fonts have. Every agent has the same icon, in its own colour |
| `ascii` | only what every terminal and font can show. Frames are `+`, `-` and `\|`, and the focused pane's frame has `=` and `#` |

An icon you picked for a machine shows when the set can draw it: any in `nerd`, none of a Nerd Font's own in `unicode`, a plain letter or sign in `ascii`.

## Overlays

```toml
[[overlay]]
name = "lazygit"
key = "ctrl+g"
command = "lazygit"
# local = true     # run on this machine, also in a space on another one
# global = true    # one terminal for all spaces instead of one per space
```

See [Neovim and other overlays](overlays.md).

## Actions

An action is your own command. It can do three things, in any mix.

| Fields | Does |
| --- | --- |
| `key` with `send` or `keys` | types into the focused pane |
| `key` with `run` | runs a shell line in a new tab |
| `status` with `show = true` | shows a line of output in the top row |

### Type into the pane

```toml
[[action]]
name = "model"
key = "M"
agent = "claude"
send = "/model"
```

`M` in normal mode types `/model` and presses enter. That is how `/model` or a change of effort gets a shortcut.

`agent` limits the action to panes that run that program. The word is looked for, in any case, in the program the agent reports, in the program that runs in the pane, and in the terminal's title. In another pane the key means what it means without the action: `M` does nothing in a plain shell.

`keys` presses keys. With `send` too, the text is typed first.

```toml
[[action]]
name = "permission mode"
key = "ctrl+alt+p"
mode = "any"
agent = "claude"
keys = ["shift+tab"]
```

`mode = "any"` makes the key work in input mode too. Without it, or with `mode = "normal"`, the key works in normal mode only.

### Run a command

```toml
[[action]]
name = "tests"
key = "T"
run = "cargo test"
```

The command runs in a new tab, in the focused pane's folder. When that folder has an `.envrc` and direnv is installed, it runs with the direnv environment. The tab stays open after the command ends, until you press `enter`.

### Show a status

```toml
[[action]]
name = "aws"
status = "aws sts get-caller-identity --query Account --output text 2>/dev/null || echo logged out"
show = true
interval = 120
key = "A"
run = "aws sso login"
spaces = ["backend"]
```

This one does two things. Every 120 seconds it runs the `status` line and shows its first line of output in the top row. And `A` runs the login in a new tab.

- The status runs for the visible space, in the folder the space was made in, on the space's machine. It runs under the folder's direnv too, so a folder with its own `AWS_PROFILE` gets its own answer.
- `interval` is in seconds. Without it the status runs every 30 seconds. The least is 2.
- The top row shows the action's name and the first line of output, cut to 48 columns. Escape sequences in it, such as colours, are left out. A command that prints nothing and fails shows `failed`.
- A status that takes longer than 20 seconds is stopped and shows `unreachable`.

`spaces` limits an action to the spaces with those names, as the sidebar shows them.

### Which key wins

- An action on a normal-mode key replaces the built-in command on that key.
- An action on a `ctrl+alt` key replaces what that key would run from input mode.
- An action's key is looked up before the built-in keys, so an action on a letter that starts two-key commands, such as `a`, takes them all away. Use a free letter or a capital.

An action that types or runs needs a `key`. Only an action that shows a status can be without one.

Every action is in the list on `q`, and in the command list on `space` as `Action: <name>`. Picked from there it runs whatever `agent` and `spaces` say.

### Every field

| Field | Meaning |
| --- | --- |
| `name` | the label in the top row, in `q` and in the command list |
| `description` | a message the bottom row shows after the action typed. It is the name when there is no `name` |
| `key` | the key, such as `M` or `ctrl+alt+p` |
| `mode` | `"normal"`, the default, or `"any"` |
| `agent` | only in panes that run this program |
| `spaces` | only in the spaces with these names |
| `send` | text to type, followed by enter |
| `keys` | keys to press |
| `run` | a shell line to run in a new tab |
| `status` | a shell line whose first line of output is the status |
| `show` | `true` shows the status in the top row |
| `interval` | seconds between two runs of `status` |

## Mistakes in the file

Koalaty starts with a config that has a mistake in it. It leaves out what it cannot use, keeps the rest, and says so.

| Mistake | What happens |
| --- | --- |
| a key koalaty does not know, such as `[keys] leave = "x"` | the key is left out |
| a value of the wrong kind, or a key that is no key, such as `pane_focus = "yes"` or `leave_input = "hyper+x"` | that setting has its default |
| an `[[action]]` or `[[overlay]]` that cannot work | that one is left out, the others stay |
| a table koalaty does not know | the table is left out |
| a line of `keys.toml` that names no command, or a key another command has | that command keeps its default key |
| a `keys.toml` that is not TOML | the default keys are used |
| a file that is not TOML at all, such as a missing quote | koalaty does not start, and says the file, the line and what is wrong. Nothing of such a file can be read, so nothing of it is guessed |

The bottom row says how many mistakes there are and names the first, when koalaty starts and after `Config: reload`. It stays until you press a key. Each one is written to the [log](#the-log), and `koalaty doctor` lists them all with the file, the key and the reason:

```text
warn  config  ~/.config/koalaty/config.toml
              not used: keys.leave: unknown field `leave`, expected one of `leave_input`, ...
              not used: [[action]] 2 (M): action "M" needs `send`, `keys`, `run` or `status`
```

While `keys.toml` has a mistake, the [key settings](keys.md) do not write it: the file holds lines koalaty did not use, and writing the keys it runs with would delete them. A change of a key is refused with a message that names the file and the mistake. Fix the file, then pick `Config: reload`.

## The log

Koalaty writes what went wrong to `~/.local/state/koalaty/koalaty.log`, or `$XDG_STATE_HOME/koalaty/koalaty.log` when that variable is set. It is the file to add to a bug report.

| Level | Writes | Set with |
| --- | --- | --- |
| `warn` | the default: errors and warnings. A koalaty that runs well writes nothing | |
| `debug` | everything: each call to the core by name, each read, write and merge of a layout, machines that connect | `koalaty --debug` or `KOALATY_LOG=debug` |
| `info`, `error` | in between | `KOALATY_LOG=info`, `KOALATY_LOG=error` |
| `off` | nothing | `KOALATY_LOG=off` |

The log holds what koalaty did with the core, the layouts, the machines and the config, with the names of spaces, machines and folders. It never holds what a terminal shows, what you type, or what a call to the core carried. A message the bottom row shows may quote such things, a search word or the output of git, so those messages are not logged: the log has the failed step by its name. Only you can read the file.

At 1 MiB the file becomes `koalaty.log.1` and a new one starts, so the two take about 2 MiB at most.

When koalaty crashes, it gives the terminal back and writes what happened with a backtrace, whatever the level is: to the log, and to a file of its own next to it, `crash-<time>.log`, which later logging does not push out. It says where that file is. The newest five are kept.

A `kill` (SIGTERM) and a closed terminal window (SIGHUP) end koalaty as `Q` does: it gives the terminal back and every terminal keeps running in the core. It ends within two seconds, also when the core does not answer, with status 143 or 129. `kill -INT` and `kill -QUIT` do the same, with status 130 and 131. `ctrl+c` and `ctrl+\` are keys, not signals, while koalaty has the terminal.

## Checking the setup

`koalaty doctor` checks what koalaty needs and prints what a bug report needs.

```text
$ koalaty doctor
koalaty doctor

ok    koalaty      0.1.0, made for Herdr app v0.1.21 and herdr-core 0.1.23, on linux x86_64
ok    hc           hc 0.1.23 at ~/.local/bin/hc
ok    core         herdr-core 0.1.23 at $XDG_RUNTIME_DIR/herdr-core/default.sock
ok    machines     2 other machines: 1 connected (0.1.23), 1 offline
ok    terminal     TERM=xterm-ghostty, TERM_PROGRAM=ghostty, version 1.2.0, COLORTERM=truecolor, 180x50
ok    keyboard     the terminal speaks the kitty keyboard protocol
ok    config       ~/.config/koalaty/config.toml
ok    keys         ~/.config/koalaty/keys.toml (not there: the defaults are used)
info  look         theme catppuccin-mocha, the default. Icons: nerd
                   Boxes or question marks in the sidebar mean the font is no Nerd Font: set icons = "unicode" or "ascii" under [ui].
ok    log          ~/.local/state/koalaty/koalaty.log, level warn
                   --debug or KOALATY_LOG=debug logs everything. Add this file to a bug report.
info  clipboard    text is copied through the terminal (OSC 52). No wl-paste or xclip
                   Pasting an image into a pane on another machine needs wl-paste (Wayland) or xclip (X11).
info  hooks        claude (hook no)
                   `koalaty hooks list` has the whole table.
info  plugins      none in ~/.config/koalaty/plugins
info  environment  XDG_RUNTIME_DIR is set

Everything koalaty needs is there.
```

| Mark | Means |
| --- | --- |
| `ok` | as it should be |
| `info` | a fact for the report, nothing to do |
| `warn` | koalaty runs, with something missing or different. The line under it says what to do |
| `fail` | koalaty cannot run as it is. `doctor` then ends with status 1 |

On a terminal it prints this text. Piped, or with `--json`, it prints JSON with the same checks and their fields.

The output can be pasted as it is. It has counts, states and versions, and no names: other machines are counted, a variable is only said to be set, the home folder is written as `~`, and a folder a variable such as `XDG_CONFIG_HOME` points at is written as that variable. Plugins are listed by the names of their folders.

`koalaty doctor --debug` also sets the log to `debug` for that run. `doctor` starts no core and changes nothing, apart from one line in the log that shows the log can be written.

## Which core

`HC_SESSION` and `HC_SOCKET` select the herdr-core session, as they do for `hc`.
