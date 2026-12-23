# Neovim and other overlays

An overlay is a program that fills the whole screen on a key and hides on the same key. It keeps running while hidden, so it comes back in an instant with everything as you left it.

An overlay is in no tab. The Herdr app does not show it.

Use overlays for tools you dip into and out of: an editor, a git client, a task list.

While an overlay shows, it has the whole screen, the bottom row too.

## Neovim

```
ctrl+'     show Neovim for this space
ctrl+'     hide it
```

Each space has its own Neovim. It starts on the space's machine, in the folder the focused pane of the space is in at that moment. It keeps that folder: to move it, `:cd` in Neovim, or `Neovim: close` and open it again. While it shows, every key goes to Neovim, but `ctrl+'` and the keys of your other overlays.

The first `ctrl+'` in a space starts Neovim, which takes a moment, and marks the space to keep Neovim ready.

A space that keeps Neovim ready gets it in the background when koalaty starts and when its machine connects. So `ctrl+'` shows it at once. `a s` and `a w` copy the mark to the new space, and its Neovim starts with the first `ctrl+'`.

`Neovim: keep ready in this space` in the command list sets the mark and starts Neovim in the background, for a space where you have not opened it yet. On a space that has the mark it does the opposite: it takes the mark away and ends Neovim.

`Neovim: close` in the command list ends Neovim and takes the mark away.

`[nvim] command` in the [config](config.md) sets the program, `["nvim"]` by default.

## Your own

Add any program as an overlay in the config file.

```toml
[[overlay]]
name = "lazygit"
key = "ctrl+g"
command = "lazygit"
```

`ctrl+g` now shows lazygit in the space's folder and hides it again. The overlay also appears in the command list, as `Show or hide lazygit`.

A name has letters, digits and `-`. An overlay named `nvim` replaces the built-in Neovim.

Each space gets its own lazygit this way. Two more settings change where an overlay runs:

| Setting | Does |
| --- | --- |
| `local = true` | runs on this machine, also in a space on another one. There it starts in your home folder |
| `global = true` | one terminal for all spaces, started in your home folder on this machine |
