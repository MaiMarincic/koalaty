# Compatibility

Koalaty is alpha. This page says what it is made for and tested with, and what it does not support.

## Herdr

| Part | Version | Why it matters |
| --- | --- | --- |
| Herdr desktop app | v0.1.21 | koalaty and the app share the layout document `herdr-app`. It is the app's own state and has no published format, so koalaty follows the app's source |
| herdr-core, `hc` | 0.1.23 | koalaty is a client of the core. It is built and tested with this release |
| Ghostty | the commit herdr-core 0.1.23 uses | koalaty draws the panes with the same terminal emulator library as the core, libghostty-vt, so both read a program's output the same way |

This koalaty matches Herdr app v0.1.21 and herdr-core 0.1.23 (protocol generation 1). `koalaty --version` names both. The layout document was compared with the app's source up to commit `11ca88f`.

### A newer or older Herdr app

Koalaty does not need the app. With the app on the same core, both write one document.

- Koalaty keeps every key of the document it does not read and writes it back. So an app that only adds keys keeps working with this koalaty.
- When the app changes the shape of the layout, koalaty cannot read the document. It then says why, writes nothing and starts no terminal on that machine. Nothing is lost. Update koalaty, or stay on the app version above.
- A Herdr app older than v0.1.15 drops what koalaty keeps on a space when it writes.
- The labels `herdr.space`, `herdr.tab`, `herdr.seen` and `herdr.pinned` are the app's. Koalaty reads and writes them the way the app's `docs/labels.md` says.

[Integrations](integrations.md#the-herdr-desktop-app) has the format and the rules for two writers.

### A newer or older core

Koalaty asks the core for its version and protocol generation at start.

| The core | Koalaty |
| --- | --- |
| 0.1.23 or a newer 0.1 release | works as usual |
| older than 0.1.23, with every method koalaty calls | works, and says the core is older. Update it with `hc update` |
| lacks a method koalaty calls | does not start, and names what is missing |
| speaks another protocol generation | does not start. Update koalaty |
| a newer series than 0.1, or a version it cannot read | reads and shows the layouts there and writes none. [Integrations](integrations.md#the-app-version-koalaty-matches) says what read-only leaves out |

This is decided for each machine by the core there. When something fails after `hc update`, say which `hc --version` you have in the report.

Koalaty and `hc` have to talk to the same core: both read `HC_SESSION` and `HC_SOCKET`.

## Platforms

| Platform | State |
| --- | --- |
| Linux, x86_64 and aarch64 | supported. The released binaries are static and need no particular libc |
| macOS, Apple silicon and Intel | supported |
| Windows | not supported |
| WSL | untested. It is Linux, so it may work |

Koalaty talks to the core over a Unix socket, and that is why it does not run on Windows itself. The core can reach a Windows machine as another machine, through `Via` in `Machine: add`. That is untested with koalaty too.

Building from source needs Rust 1.88 or newer and Zig 0.16. See [Install and first run](getting-started.md#build-from-source).

## Terminals

Koalaty needs a terminal with:

| Feature | Used for | Without it |
| --- | --- | --- |
| the kitty keyboard protocol | `ctrl+;`, `ctrl+'`, and telling `ctrl+alt` keys apart | Keys with `ctrl` and a symbol do not arrive. Input mode ends on `ctrl+\`, see below |
| 24-bit colour | the Catppuccin Mocha colours | the colours are off. `name = "terminal"` under `[theme]` uses the terminal's own |
| OSC 52 | copying in visual mode, also over ssh | nothing is copied, except on a local Mac, where `pbcopy` does it |
| focus events | marking an agent as seen only while koalaty's window has the keyboard | agents are marked as seen while the window is in the background |
| bracketed paste | pasting text into a pane as one piece | a paste arrives as typed keys |

It is developed in Ghostty. Terminals that have the kitty keyboard protocol, such as kitty, WezTerm, foot and recent versions of Alacritty and iTerm2, are expected to work. Some of them have the protocol off until you turn it on in their settings. Tell us what you find.

Known limits:

- Terminal.app on macOS has no kitty keyboard protocol.
- Without the protocol `ctrl+;` cannot be sent. `ctrl+\` leaves input mode there, and the bottom row names it. `leave_input = "ctrl+g"` under `[keys]` in `config.toml` gives input mode a key of your own that such a terminal sends, next to `ctrl+\`. `ctrl+'` for Neovim and the `ctrl+alt` layer stay out of reach.
- tmux and screen do not pass the kitty keyboard protocol through by default. Koalaty does the job of a multiplexer itself, so run it outside them.
- Inside herdr's own terminal UI, herdr takes the `ctrl+alt` keys.
- Over ssh everything works but two things: `pbcopy` is not used, and `ctrl+v` does not send images, because the clipboard koalaty could read is not yours.
- Koalaty does not use the mouse. A click or a wheel turn goes to your terminal.

## Fonts

The font of your terminal has to be a [Nerd Font](https://www.nerdfonts.com/), or have one as a fallback. Without it the icons show as boxes. Without such a font, `icons = "unicode"` or `icons = "ascii"` under `[ui]` in the [config](config.md#icons) draws with characters the font has.

| Icon | Code | Where |
| --- | --- | --- |
| koala | `U+F173F` | the bar on top of the sidebar |
| branch | `U+E0A0` | git branches |
| laptop, server | `U+F109`, `U+F233` | machines, by default |
| Claude, Codex | `U+EC82`, `U+EC81` | agents in the sidebar |
| robot | `U+F06A9` | other agents |

The icons of Claude and Codex are new. Nerd Fonts v3.5.1 has them. With an older font the two may show as boxes, and everything else is right.

`Machine: icons` in the command list sets another icon per machine.

## Other programs

Koalaty runs these when they are there. Only `hc` is required.

| Program | For | Where |
| --- | --- | --- |
| `hc` | starting the core, and `hc put` for images | this machine |
| `git` | branches and counts in the sidebar, worktrees | the machine of the space |
| `direnv` | the environment of status lines and `run` actions, and `direnv allow` for a copied `.envrc` whose source is allowed | the machine of the space |
| `nvim` | the Neovim overlay | the machine of the space |
| `pbcopy`, `osascript`, `sips`, `open` | clipboard, images and opening links on macOS | this machine |
| `wl-paste` or `xclip`, `xdg-open` | images and opening links on Linux | this machine |

## Agents

Any program runs in a pane. Koalaty lists a program as an agent once it reports a status to the core with OSC 7501. Most agents do that themselves. `koalaty hooks install <harness>` adds a hook for Claude Code, Gemini CLI, GitHub Copilot CLI, goose and Qwen Code where they need one. See [Coding agent harnesses](harnesses.md).

## Not supported

- Windows as the machine koalaty runs on.
- The mouse.
- A terminal without the kitty keyboard protocol, beyond the `ctrl+\` fallback above.
- Panes the Herdr app fills with something other than a terminal. They keep their place and koalaty does not show what is in them.
- Other layouts than the Herdr app's. Koalaty has no layout format of its own.
