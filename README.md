# Koalaty

Koalaty is a keyboard-first terminal UI for managing projects and agents. I built it for myself because I was unhappy with the current options for keyboard-first development. It is heavily inspired by Neovim.

<!-- The demo: docs/demo.gif, recorded from docs/demo/demo.story with docs/demo/record.sh. -->
![Koalaty: spaces in the sidebar, tabs and split panes, agents that report their status](docs/demo.gif)

## Why

If you are anything like me, you got into Neovim because you saw that one senior coworker everyone looked up to moving through the codebase, editing code and executing CLI commands with speeds never seen before.

That made you decide to learn Neovim. You then spent more time going through the Vim tutorial, looking up commands and trying to tweak your config while avoiding learning Lua. You watched [Prime](https://www.youtube.com/@ThePrimeagen) or [TJ](https://www.youtube.com/@teej_dv), wrote down the commands they used, copied their configuration, broke your Neovim and repeated that. Eventually you decided to write your own config thanks to [kickstart.nvim](https://github.com/nvim-lua/kickstart.nvim) (thanks TJ), maybe learn jq and so on.

You might have even started using i3, Sway or AeroSpace, installed Vimium in your browser and felt really good about life. Maybe you even purchased a split keyboard. Life was good.

Then development changed. LLMs were able to write decent code, harnesses came into play and most of the time you don't even change the `.env` variable by hand.

I miss that feeling of being fast. I still love the keyboard and avoid using my mouse as much as possible. I tried different agent managers (workmux, the herdr TUI), but none of them felt right to me. There were keyboard shortcuts, but I had to patch one script after another to do what I wanted or go where I wanted to go.

So I built Koalaty. It's a personal project in an early stage, but I use it day to day and I prefer it over everything out there that I am aware of.

## What it does

- **Modes, like Vim.** Normal for commands, input for typing into a program, visual for copying anything on screen.
- **Spaces, tabs and split panes.** A space is a folder with its tabs. `a w` makes a git worktree and opens it as its own space.
- **Agents.** The sidebar shows which ones are working, done or waiting for you. `n` jumps to the next one that waits.
- **Other machines.** Spaces on machines you reach over ssh are in the same sidebar.
- **Neovim in every space** on `ctrl+'`, and your own overlays, such as lazygit, on keys you pick.
- **Your own keys, actions, themes and plugins.** You shouldn't have to patch scripts together to get where you want to go.

It runs on [herdr-core](https://github.com/herdrdev/herdr-core), which keeps the terminals alive, so quitting Koalaty ends nothing. It shares its layout with the [Herdr desktop app](https://github.com/herdrdev/herdr-app), so you can switch between the two.

## Try it

It's alpha: keys, config and commands may still change. You need:

- Linux or macOS
- a terminal with the kitty keyboard protocol, such as Ghostty, kitty or WezTerm
- a [Nerd Font](https://www.nerdfonts.com/), or `icons = "unicode"` under `[ui]` in the config
- `hc` from herdr-core: `curl -fsSL https://releases.herdr.dev/core/install.sh | sh`

Install the latest [release](https://github.com/MaiMarincic/koalaty/releases) to `~/.local/bin` and start it:

```sh
curl -fsSL https://raw.githubusercontent.com/MaiMarincic/koalaty/main/install.sh | sh
koalaty
```

The same command updates it. To compile it yourself, see [Build from source](docs/src/getting-started.md#build-from-source).

You start in normal mode, in a shell in your home folder:

| Press | To |
| --- | --- |
| `space` | list every command |
| `i` | type into the pane. Start an agent, such as `claude` |
| `ctrl+;` | go back to normal mode |
| `a t` | add a tab |
| `a l` | add a pane to the right |
| `ctrl+h` `ctrl+l` | focus the pane to the left, to the right |
| `j` `k` | next, previous space |
| `n` | go to the next agent that waits for you |
| `v` | visual mode: move with `h j k l`, copy with `y` |
| `?` | show the keys |
| `Q` | quit. Everything keeps running |

If something doesn't work, `koalaty doctor` checks the setup. If an agent doesn't show its status, see `koalaty hooks`.

## Docs

The full guide is in [`docs/`](docs/src/SUMMARY.md). Good places to start:

- [Install and first run](docs/src/getting-started.md)
- [A feature from start to finish](docs/src/workflow.md)
- [Key cheat sheet](docs/src/cheatsheet.md)
- [Config file and your own actions](docs/src/config.md)
- [Plugins](docs/src/plugins.md)
- [Questions and fixes](docs/src/faq.md)

## Development

Bug reports, ideas and pull requests are welcome. Changes are in [CHANGELOG.md](CHANGELOG.md).

This is my first project in Rust and I don't know it well. If I messed something up please tell me. It's mostly vibecoded but I kept an eye on it.

## License

Koalaty is licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE).

The binaries link libghostty-vt from [Ghostty](https://github.com/ghostty-org/ghostty), which is under the MIT license. [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) has the licences of everything a binary contains.

Koalaty is not affiliated with the Herdr project.
