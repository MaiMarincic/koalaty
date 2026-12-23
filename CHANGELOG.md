# Changelog

What changed in koalaty. While it is 0.x, a release may change keys, config and command output.

## [Unreleased]

### Added

- `koalaty space [<folder>] [--on <machine>]` opens a new space from a shell or an agent, also the first one on another machine.
- `koalaty here`, `tabs`, `agents` and `layout` say what is open: where this pane is, the tabs and panes of a space, every agent with its status, and the core document `herdr-app` as it is.
- `koalaty split`, `rename`, `close`, `pin` and `unpin` change it from a shell or an agent.
- A second skill, `skill/spin-off`, with which an agent hands a topic to another agent in a new tab or worktree. `koalaty --skill spin-off` prints it.

### Changed

- `koalaty --skill` also teaches agent statuses, the default keys and the settings.

## [0.1.0] - 2026-12-23

The first public release. This koalaty matches Herdr app v0.1.21 and herdr-core 0.1.23 (protocol generation 1). `koalaty --version` names both.

### Added

- A terminal UI on herdr-core with three modes: normal for commands, input for typing into the program, visual for copying. Quitting leaves every terminal running.
- Spaces: a folder on a machine with its tabs. `a s` opens one more like the visible space, a form opens one in another folder, and a command opens one on a machine you pick.
- Tabs and split panes, with zoom, resize and moving a pane to another side.
- One layout with the Herdr desktop app: spaces, tabs and splits are read from and written to the core document `herdr-app`, merged when both wrote. Spaces are named as the app names them.
- Agents in the sidebar, grouped as pinned, needs you, done, working and idle, with the labels `herdr.seen` and `herdr.pinned` shared with the Herdr app. `n` and `p` go to the agents that wait, `J` and `K` step through the list, `m` pins.
- Git worktrees as spaces: `a w` makes one under `~/.herdr/worktrees` and lists it under its repository, `d x` closes the space and deletes the worktree. The files koalaty copied into it, such as `.env`, do not keep git from deleting it while they are unchanged.
- Other machines through the core: their spaces in the same sidebar, machine icons, and offline machines that keep their last known spaces.
- Projects and scope: `g p` narrows the sidebar to the projects you pick, `g a` shows every space.
- Search panels: everything (`s a`), agents (`s h`), spaces by machine with digit codes (`s s`), spaces by recent use (`s r`), and commands with their keys (`s k`). A command list on `space` that also runs a shell line in a new tab.
- A jump history: `h` and `l` walk the visited places, `H` and `L` only the ones with an agent.
- A `ctrl+alt` layer that runs any normal-mode key while typing, and `ctrl+h` `j` `k` `l` to focus panes from input mode.
- Visual mode over the whole screen: Vim motions, selection, search in the scrollback, a list of the URLs and files on screen, and yank through OSC 52. Selections follow full-screen programs as they scroll.
- A Neovim per space on `ctrl+'`, loaded in the background, and your own overlays in the config.
- A top row with the space, its git state and status lines from the config. A sidebar with two rows per space, resizable with `r e` and `r E`.
- Actions in `config.toml`: keys that type into the focused agent, run a command in a new tab, or show a status line.
- Key settings on `,`: every normal-mode command can be rebound, saved in `keys.toml`.
- `koalaty spaces`, `koalaty tab` and `koalaty worktree` for agents and scripts, with JSON output, and `koalaty --skill`, which prints a skill that teaches them to coding agents. `KOALATY_SPACE` in every terminal koalaty starts.
- `y y` copies where the focused pane is, as lines to paste to another agent. `y f` copies its folder.
- `ctrl+v` pastes an image from the clipboard into a pane on another machine.
- A copy made by a program in a pane, such as a yank in Neovim, reaches your clipboard (OSC 52).
- `koalaty hooks`: lists the coding agent harnesses koalaty knows and how each reports its status, and installs or removes a status hook for Claude Code, Gemini CLI, GitHub Copilot CLI, goose and Qwen Code. Only the hooks of a settings file change, and the file it replaces is kept beside it. `--dry-run` and `--print` change nothing.
- Terminals another client started are adopted into the layout, as the Herdr app does: a terminal with the labels `herdr.space` and `herdr.tab` gets its tab.
- Plugins: folders in `~/.config/koalaty/plugins` with a `plugin.toml` and, for most, a program koalaty starts and talks to in JSON-RPC over stdio. A plugin adds actions and overlays, commands with keys, text in the top row, the bottom row and the sidebar, pickers and forms, and a panel it draws. Nothing of a plugin loads before it was allowed, and a changed folder asks again. `koalaty plugins` lists, checks and allows them, `--no-plugins` starts without. Four examples are in `examples/plugins`.
- Labels for Ovis, so it names spaces and tabs as koalaty does.
- A check of the core at start: koalaty says which Herdr versions it matches, and only reads the layouts of a machine whose layout is from a newer series.
- A new worktree gets the files git leaves out, such as `.env`, from the checkout it was made from. A copied `.envrc` is allowed in direnv only when the one it came from is.
- A form to open a space in another folder, with tab completion of paths on this machine and on others.
- `--skill agents` prints the skill as a section for `AGENTS.md`.
- Themes: `[theme]` in `config.toml` picks `catppuccin-mocha`, `catppuccin-latte`, `terminal` or `none` and changes any single colour. `NO_COLOR` is followed.
- `[ui] icons` draws with a Nerd Font, with plain Unicode or with ASCII only.
- A log file in `~/.local/state/koalaty`, at warn level by default, with `--debug` and `KOALATY_LOG` for more. It never holds terminal content or typed keys.
- `koalaty doctor`, which checks the setup and prints what a bug report needs, as text or JSON.
- A crash gives the terminal back and writes what happened to the log and to a `crash-<time>.log` of its own.
- An installer, `install.sh`, and release archives for Linux (x86_64 and arm64, static) and macOS (arm64 and x86_64), with checksums and build attestations. A Homebrew formula is in `packaging/`.
- A guide as an mdBook in `docs/`.

### Changed

What works differently than in the builds from before the first release. Keys, modes, the layout and the output of the commands are otherwise the same.

- Agents go by the names the Herdr app uses, such as `Claude Code`, `Codex` and `Gemini`, in the sidebar, the agents panel and what `y y` copies, where they went by what they report as, such as `claude-code`. Claude, Codex, Gemini, Copilot, Cursor, OpenCode, Pi, Amp and Crush have an icon each.
- The frame of an agent's pane that has no title shows the agent's name, not the program in front.
- `d x` deletes a worktree in which only the files koalaty copied in, such as `.env`, are new: copies that are still the same as in the main checkout no longer make git refuse. A copy you changed still does.
- A new worktree's copy of `.envrc` is allowed in direnv only when direnv allows the one it came from. Before, the copy was allowed in any case. When it is left blocked, the bottom row says so, and `koalaty worktree` says so on standard error.
- A terminal that `a t` puts into a space the Herdr app closed in the same moment is ended. It was kept before, in no pane.
- A layout document `herdr-app` with a key `version` at its top is taken for a format made after this koalaty: it is left alone and nothing is started on that machine, until the key is gone. Before, koalaty read it and wrote it.
- A layout document in which a space has no id is left alone in the same way. Before, that space was dropped at the next write.
- A terminal that gets its pane from its labels, in a tab whose last pane is not shown, is placed where the Herdr app places it: beside that last pane.
- A terminal that carries `herdr.launch`, which the Herdr app sets on what it starts, gets a pane from koalaty after about 45 seconds without one, not after 3. The app puts the pane in itself within that time.
- A mistake in `config.toml` or `keys.toml` costs only the setting it is in. Koalaty starts and names the file, the key and the reason, where it ended with status 1 before. `koalaty worktree` no longer fails on such a file either.
- `[keys] layer` with shift in it, such as `alt+shift`, is named as a mistake and `ctrl+alt` is used. Before, it was read as the layer without shift.
- `koalaty tab`, `koalaty worktree`, `koalaty spaces` and `koalaty plugins` answer `--help` and `-h` with their usage and status 0. Before, `tab` and `worktree` ended with an error and `spaces` printed its JSON.
- `koalaty --version` prints three lines: the version as before, then the Herdr versions it matches.
- On a core of a newer series than 0.1 the layouts of that machine are read and shown and not written.
- `NO_COLOR` is followed also without a `[theme]` in the config.
- The folder of a new space is stored without a slash at its end, as tab completion leaves one. Spaces that are stored already stay as they are.
- A worktree of a bare repository at `<project>/.bare` is named after the project, in the sidebar and in the worktree's folder, and `d x` deletes it. Before, it was named after its own folder and counted as the main checkout.
- On Linux without `XDG_RUNTIME_DIR`, as in some ssh logins, the core's socket is looked for in `/run/user/<uid>`, where `hc` puts it, and no longer beside the state folder.
- The key settings are one command, `settings`. A key that `keys.toml` gives to `settings_keys` goes to it.
- A status line of an action is shown without the escape sequences its command prints, such as colours.

### Fixed

- A command whose output goes to a reader that left, as in `koalaty spaces | head -1`, ends quietly with status 0. It was reported as a crash, with status 101 and a crash file.
- SIGTERM, SIGHUP, SIGINT and SIGQUIT end koalaty as `Q` does, within two seconds and with status 143, 129, 130 or 131: the terminal is given back and the core keeps every terminal running. Before, the screen was left as it was.
- `ctrl+\` leaves input mode on a terminal without the kitty keyboard protocol, and the bottom row names the key that terminal can send. Before, the key went to the program.
- The help on `?` lists the keys visual mode has: `zt zz zb` and `ctrl+u d y e`. It listed `H M L` and `ctrl+b f`, which did nothing.
- A space outside git shows its folder in its second row and no branch icon, in the sidebar and in the top row.
- A control character in what a pane shows is drawn as a blank.
- `koalaty hooks install <harness> --print` shows the hooks to add by hand for a settings file it cannot rewrite, as its own message says.
- The bottom row says `adding machine <name>` with a space.

[Unreleased]: https://github.com/MaiMarincic/koalaty/compare/v0.1.0...main
[0.1.0]: https://github.com/MaiMarincic/koalaty/releases/tag/v0.1.0
