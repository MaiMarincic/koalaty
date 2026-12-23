# Koalaty

## Deploy after every change

After a finished change, commit on `main`, push to `origin/main` and deploy on both machines right away. Do not ask first. A koalaty that is running keeps the old binary until it is restarted, so say that a restart is needed.

`~/.local/bin/koalaty` links to `target/release/koalaty` of this checkout on each machine, so a release build is the deploy.

harness-box:

```sh
ZIG=$PWD/.scratch/zig/zig-x86_64-linux-0.16.0/zig cargo +stable test
ZIG=$PWD/.scratch/zig/zig-x86_64-linux-0.16.0/zig cargo +stable build --release
```

Mac, over `ssh mac` in a login zsh (`zsh -lc`), in `~/Projects/koalaty`:

```sh
git pull --ff-only
ZIG=$PWD/.scratch/toolchain/zig-aarch64-macos-0.16.0/zig cargo test
ZIG=$PWD/.scratch/toolchain/zig-aarch64-macos-0.16.0/zig cargo build --release
```

The default Rust toolchain on harness-box is too old for ratatui, hence `+stable`.

`origin` has two push URLs, Forgejo and GitHub, so one `git push` goes to both. `git remote -v` shows them. If one is missing, add it with `git remote set-url --add --push origin <url>`. Branches from before the single first commit must not be merged or pushed: they bring the old history back.

This covers a normal push and the two builds. It does not cover a force push, and it does not cover ending or changing terminals in the `default` core session.

## Skills

`skill/koalaty` and `skill/spin-off` are the source. A change to a command agents use goes into both where it applies. They are for every user of koalaty: nothing personal goes in.

After a change, copy them to `~/.config/skillshare/skills`, commit and push there, run `skillshare sync`, then pull and sync on the Mac. Do not edit the copies.
