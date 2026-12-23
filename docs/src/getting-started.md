# Install and first run

## What you need

- Linux, or macOS 13 or later. See [Compatibility](compatibility.md).
- `hc`, the command line tool of [herdr-core](https://github.com/herdrdev/herdr-core), on your PATH. Koalaty starts the core with it when none runs.
- A terminal that speaks the kitty keyboard protocol, such as Ghostty, kitty or WezTerm. Keys like `ctrl+;` need it.
- A [Nerd Font](https://www.nerdfonts.com/) in that terminal, for the icons. Without one, set [`icons = "unicode"`](config.md#icons) under `[ui]`.

## Install a release

```sh
curl -fsSL https://raw.githubusercontent.com/MaiMarincic/koalaty/main/install.sh | sh
```

The script downloads the binary for your system from the [releases](https://github.com/MaiMarincic/koalaty/releases), checks it, and puts `koalaty` in `~/.local/bin`. It needs no Rust and no Zig, and asks for no root. `--version` and `--dir` pick another version and folder:

```sh
curl -fsSL https://raw.githubusercontent.com/MaiMarincic/koalaty/main/install.sh | sh -s -- --version 0.1.0 --dir ~/bin
```

When `koalaty` in that folder is a symbolic link, such as one to a build from source, the script stops and changes nothing. `--force` replaces the link.

The script checks the archive against the `SHA256SUMS` file of the same release. To check where an archive was built, download it and run `gh attestation verify <archive> --repo MaiMarincic/koalaty`.

## Build from source

Needs Rust 1.88 or newer, git, make and curl.

```sh
git clone https://github.com/MaiMarincic/koalaty
cd koalaty
make setup
make release
```

`make setup` fetches the Ghostty submodule and downloads Zig 0.16 to `.scratch/zig`. With a Zig 0.16 of your own, set `ZIG=/path/to/zig` for both commands, or have `zig` on your PATH. Without make, it is `git submodule update --init --depth 1` and `ZIG=/path/to/zig cargo build --release`.

The first build takes a few minutes. It compiles the terminal emulator library, libghostty-vt, from the Ghostty submodule in `vendor/ghostty`, and Zig downloads what that needs.

The binary is `target/release/koalaty`. Put it on your PATH or link it, so `koalaty` starts it from anywhere.

## Run

```sh
koalaty
```

Run it in a plain terminal window, not inside herdr's own terminal UI. Herdr takes `ctrl+alt` keys before koalaty sees them.

The first start opens one space: a shell in your home folder.

`koalaty --help` lists the commands, and `koalaty --version` prints the version.

## The first five minutes

### 1. Look at the bottom row

Left of the tabs it says `NORMAL` or `INPUT`. That is the mode.

- In `INPUT`, your keys go to the program in the pane. `ctrl+;` leaves it.
- In `NORMAL`, your keys are koalaty commands. `i` goes back to typing.

Koalaty starts in normal mode. If the row says `INPUT`, press `ctrl+;`.

### 2. Open a space

A space is a folder with its tabs. `a s` opens one more like the space you are in, at once. For a space in another folder, press `space`, type `another folder` and press `enter`. That opens the form:

```
╭ New space ────────────────────────────────────────────────╮
│                                                           │
│ Name                                                      │
│                                                           │
│ Command                                                   │
│                                                           │
│ Path        ~/Projects/we                                 │
│             tab  webapp/  website/                        │
╰──────────────────── tab next · ctrl+s saves · esc cancels ╯
```

Leave Name and Command empty. Go to Path with `tab` and type the folder you work in. `tab` completes it. The row under the field shows what `tab` would take. Press `ctrl+s` to save.

The space appears in the sidebar under the name of its folder, with one tab. You are in input mode. Press `ctrl+;` for normal mode. In a git repository the sidebar shows the branch under the name. Outside git it shows the folder.

A space opened in the Herdr app shows in the sidebar too.

### 3. Open a second tab and split it

- `a t` adds a tab.
- `a l` adds a pane to the right. `a j` adds one below.
- Each of them puts you in input mode. `ctrl+;` goes back to normal mode.
- `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` move the focus between panes.
- `1` to `9` go to that tab. `h` and `l` go back and forward through the places you visited.

### 4. Type something

Press `i`, run a command, press `ctrl+;` to come back.

### 5. Find the help

- `?` shows the keys.
- `space` lists every command by name. Type a few letters and press `enter`.

If you forget everything else, remember `space`.

### 6. Quit

`Q` quits koalaty. Your terminals keep running. Start koalaty again and they are all there.

## Next

- Make your agents report their status, so koalaty can show which one waits: [Integrations](integrations.md).
- Read [The four things on screen](concepts.md) and [Modes](modes.md).
