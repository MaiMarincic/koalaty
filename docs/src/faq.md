# Questions and fixes

## Questions

### I quit by accident. Is my work gone?

No. `Q` closes koalaty only. Core keeps every terminal running. Start koalaty again and every space, tab and pane is back.

### I do not remember a key

- `?` shows the keys.
- `space` lists every command by name with its key next to it. Run it from there.
- `s k` lists every command with its key, to look one up.

### How do I get a plain shell in a space that starts an agent?

The space's Command runs in the first pane of each tab. Add a pane with `a l` and it is a shell.

### Can two people, or two windows, share one core?

Two koalaty instances on the same core session show the same spaces, tabs and splits, and each follows what the other changes. While both run, each has its own focus, zoom and visible tab.

Both save what is koalaty's own into one document, and the one that saves last wins. That covers the order of the spaces, the scope, the sidebar's width and the machine icons, so change those in one of them. For a second independent set of terminals, start koalaty with another `HC_SESSION`.

### Can I use koalaty and the Herdr app at the same time?

Yes. They share one layout, so a space, tab or split made in one shows in the other. The app has to be a version koalaty matches. See [Compatibility](compatibility.md).

### Where is my data?

| What | Where |
| --- | --- |
| Spaces, tabs, splits | the core document `herdr-app` of the machine they are on, shared with the Herdr app |
| Which agents you looked at, and the pins | labels on the terminals, `herdr.seen` and `herdr.pinned` |
| The order of the spaces, the scope, the sidebar's width, machine icons, what you last looked at | the core document `koalaty` |
| Settings | `~/.config/koalaty/config.toml` |
| Changed keys | `~/.config/koalaty/keys.toml` |
| Plugins, and which of them you allowed | `~/.config/koalaty/plugins/` and `~/.config/koalaty/plugins.toml` |
| The log, crash files and the logs of plugins | `~/.local/state/koalaty/` |
| The status script of `koalaty hooks` | `~/.local/share/koalaty/hooks/koalaty-status.sh` |

With `XDG_CONFIG_HOME`, `XDG_STATE_HOME` or `XDG_DATA_HOME` set, these files are in `koalaty` under that folder.

## Troubleshooting

### Koalaty does not start

| It says | Do |
| --- | --- |
| ``cannot run `hc server start`; is herdr-core installed?`` | install [herdr-core](https://github.com/herdrdev/herdr-core) and put `hc` on your PATH |
| ``no core at <path>`` | `hc server start` ran but nothing listens on that socket. Check `HC_SESSION` and `HC_SOCKET`, and run `hc ls` to see whether `hc` reaches the core |
| `herdr-core <version> is too old for koalaty: it has no ...` | update the core with `hc update` |
| `herdr-core <version> speaks protocol generation ...` | the core is of another generation than this koalaty. Update koalaty |
| `koalaty needs a terminal` | start it in a terminal window, not through a pipe |
| `in <path>/config.toml: ...` | the config is not TOML, such as a missing quote. The message names the line. Fix it, or move the file away to start with the defaults. A wrong key or value does not stop the start: see [Mistakes in the file](config.md#mistakes-in-the-file) |
| `unknown argument` | `koalaty --help` lists the commands |

### My keys go into the shell

You are in input mode. Press `ctrl+;` for normal mode. The bottom row names the mode.

### `ctrl+;` does nothing

Your terminal does not speak the kitty keyboard protocol, so it cannot send `ctrl+;`. Use `ctrl+\` to leave input mode: the bottom row names it on such a terminal. Or switch to a terminal that supports the protocol, such as Ghostty, kitty or WezTerm. To have a key of your own, set `leave_input` in `config.toml` to one that terminal sends, such as `ctrl+g`. `koalaty doctor` says whether the terminal speaks the protocol.

The same terminal cannot send `ctrl+'` for Neovim. Set `nvim_toggle` under `[keys]` in the [config](config.md) to a key it can send, or pick `Show or hide nvim` in the command list.

tmux and screen do not pass the protocol on by default. Run koalaty outside them. See [Compatibility](compatibility.md#terminals).

### `ctrl+alt` keys do nothing

Something outside koalaty takes them first.

- Inside herdr's terminal UI, herdr takes `ctrl+alt` keys. Run koalaty in a plain terminal window.
- A window manager or the desktop may use them. `ctrl+alt+t` opens a terminal on many Linux desktops. Change `layer` under `[keys]` in the [config](config.md), for example to `alt+super`. `shift` cannot be part of the layer.
- Some terminals send `ctrl+alt+digit` as `alt+digit`. Koalaty accepts both for tabs.
- On macOS, the terminal has to send Option as Alt. In Ghostty that is `macos-option-as-alt`.
- They work in normal and input mode, not in visual mode or over Neovim.

### `alt+1` no longer reaches my program

Koalaty takes `alt` with a digit for tabs while the layer is on. `layer = ""` under `[keys]` turns the layer off, and these keys with it.

### Icons show as boxes or question marks

The font of your terminal is not a Nerd Font, or an old one. The icons of Claude and Codex need a recent release. See [Compatibility](compatibility.md#fonts).

Without a Nerd Font, set the icons koalaty draws with in the [config](config.md#icons):

```toml
[ui]
icons = "unicode"   # or "ascii"
```

### The colours are hard to read

The default colours are made for a dark terminal. On a light one, or to follow your terminal's own palette, pick a theme in the [config](config.md#colours):

```toml
[theme]
name = "catppuccin-latte"   # or "terminal"
```

`NO_COLOR=1 koalaty` draws without colours.

### A setting in my config does nothing

Koalaty leaves out a setting it cannot use and starts with the rest. The bottom row says how many such mistakes there are and names the first, until you press a key. `koalaty doctor` lists them all, each with the file, the key and the reason. See [Mistakes in the file](config.md#mistakes-in-the-file).

### Koalaty crashed

It gives the terminal back and names a file, `crash-<time>.log` in `~/.local/state/koalaty`. That file has what happened and where. Add it to an issue, with the output of `koalaty doctor`. Your terminals keep running in the core: start koalaty again and they are back.

### Copying does nothing

`y` sends the text to your terminal with OSC 52. The terminal has to allow programs to write the clipboard. In tmux that is `set -g set-clipboard on`. See [Where the copy goes](copying.md#where-the-copy-goes).

### The dot next to my agent never changes, or the agent is not listed

The agent is not reporting its status. Run `koalaty hooks` to see how your agent reports, and `koalaty hooks install <harness>` when it needs a hook. See [Coding agent harnesses](harnesses.md). `hc ls` shows the status the core has for each terminal. An agent that was started before the hook was set up reports after a restart.

### `n` keeps coming back to the same agent

It still waits. An agent that is done stops waiting when you go to input or visual mode in its pane. Going past it in normal mode does not count as looking.

### A pane or a tab closed by itself

Its program ended, or someone closed it in the Herdr app. Both clients show the same spaces, tabs and panes.

### A space disappeared

Its last tab closed, here or in the Herdr app. A space exists while it has a tab. Its folder is still on disk. Open a space there again with `Space: add in another folder, with a form` in the command list.

### A pane says `starting` and stays empty, or shows an error

Koalaty could not attach to the pane's terminal. `i` tries again, and `d d` closes the pane. `hc ls` shows whether the terminal still runs.

### `the layout of <machine> has a shape koalaty cannot read`

The Herdr app wrote a layout this koalaty does not know, most likely a newer app. The message names the reason in brackets. Koalaty leaves the document alone and starts nothing on that machine. Update koalaty, or use the app version on the [Compatibility](compatibility.md) page.

### Koalaty says the layouts of a machine are read-only

The core there is of a newer series than this koalaty knows. Koalaty shows the layout and follows what the Herdr app changes, and starts no tab, pane or space there. Update koalaty. See [Compatibility](compatibility.md#a-newer-or-older-core).

### `the saved state is from an older koalaty`

The `koalaty` commands for agents say this when the state was saved by a koalaty from before the shared layout. Start koalaty once. It converts the state and keeps the old one in the core document `koalaty-before-shared-layout`.

### Tab completes nothing in a path field

Completion reads folders on this machine only.

### A machine stays `offline`

The core makes the connection. `hc machine ls` shows its state, and `Machine: reconnect` in the command list tries again. The machine needs herdr-core installed, and your ssh has to reach it without asking for a password.

### `a w` or `d x` refuses

| It says | Why |
| --- | --- |
| `this space is in no git checkout` | the space's folder is outside git |
| `this is the main checkout of <repository>, not a worktree. d w closes the space` | `d x` deletes worktrees only |
| `git kept the worktree: ...` | git refused, most often because of changes that are not committed. Commit or drop them, then `d x` again |
| `<machine> is offline` | the space is on a machine that is not connected |

### Pasting an image does nothing

`ctrl+v` sends an image only to a pane on another machine. It needs `wl-paste` or `xclip` on Linux, and it does not work when you reach koalaty itself over ssh. See [Copying](copying.md#pasting-an-image-into-a-pane-on-another-machine).

### A plugin does nothing

`Plugins: status` in the command list says whether it is loaded, waits for a review or is broken, and why. A plugin whose files changed waits for a new review. `koalaty --no-plugins` starts without plugins, to see whether one of them is the cause. See [Plugins](plugins.md).

### `.envrc was copied and not allowed`

The new worktree got a copy of the `.envrc` of the checkout it was made from, and direnv does not allow that one. Koalaty allows a copy only when you allowed the original. Read the file, then run `direnv allow` in the worktree. See [Spaces](spaces.md).

### Something else

Run `koalaty doctor`. It checks `hc`, the core, the terminal, the config files and more, and says what to do about what it finds. See [Checking the setup](config.md#checking-the-setup).

To see what koalaty does, start it as `koalaty --debug` and read `~/.local/state/koalaty/koalaty.log`. See [The log](config.md#the-log).

Then open an issue at <https://github.com/MaiMarincic/koalaty/issues> with the output of `koalaty doctor`, and the log when it says something. `doctor` prints no names: machines are counted, variables are only said to be set, and folders are written as `~` or as the variable that points at them. The log does name your folders, spaces and machines, so read it first. Neither has what a terminal showed or what you typed.
