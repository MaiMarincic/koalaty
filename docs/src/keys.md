# Changing keys

Every command of normal mode that has a name can have a different key. You change them inside koalaty.

## The key settings

Press `,`. Or pick `Settings: keys` in the command list.

```
╭ Settings · keys of normal mode ────────────────────────────────────────────────────────╮
│ ❯ type a command or a key                                                              │
│                                                                                        │
│     enter asks for the new key. keys with ctrl, such as the layer, are in config.toml  │
│   Search: everything                                                               s a │
│▎  Search: agents, most urgent first  changed. default s h                            x │
│   Search: spaces, last used first                                                  s r │
│   Scope: every space                                                               g a │
╰ ^r default  ^u no key ────────────────────────────────────────────────────────── 75/75 ╯
```

Type to filter by command name or by key.

| Key | Does |
| --- | --- |
| `enter` | asks for the new key |
| `ctrl+r` | gives the command its default key back |
| `ctrl+u` | leaves the command without a key |

## Setting a key

Press `enter` on a command. Then:

- for one key, press it and then `enter`
- for two keys, press both. It saves on the second.
- `backspace` takes a typed key back, and `esc` cancels.
- `enter` with nothing typed leaves the command without a key.

The change works at once. No restart.

## The letter groups

The default two-key commands share a first letter by what they do. Keep to the groups when you add a key, and the second letter stays easy to guess.

| First key | Group | Commands |
| --- | --- | --- |
| `s` | search | `s a` everything, `s h` agents, `s s` spaces by machine, `s r` spaces last used first, `s k` keys |
| `g` | what the sidebar shows | `g p` pick projects, `g a` every space |
| `a` | add | `a s` a space like this one, `a w` a space in a new git worktree, `a t` a tab, `a h` `a j` `a k` `a l` a pane |
| `d` | delete | `d d` the pane, `d t` the tab, `d w` the space, `d x` the space and its git worktree |
| `y` | copy | `y y` where this pane is, `y f` its folder, `y l` the line of the pane's cursor |
| `r` | resize, rearrange and rename | `r h` `r j` `r k` `r l` resize, `r H` `r J` `r K` `r L` move the pane, `r e` `r E` sidebar wider and narrower, `r t` rename the tab, `r s` rename the space |

The [cheat sheet](cheatsheet.md) has every default key.

## Clashes

Koalaty refuses a key that would not work, and says why.

| You try | It says |
| --- | --- |
| a key another command has | `j is taken by Space: next` |
| `m` | `m is taken by Agent: pin or unpin` |
| a key that starts a two-key command, such as `d` | `d w is taken by Space: close` |
| a digit | digits go to tabs |

To swap two keys, clear one with `ctrl+u` first.

## The file

Changes are saved in `keys.toml`, next to `config.toml`. Only keys that differ from the defaults are in it.

```toml
[normal]
search_agents = "x"
next_tab = "t l"
new_tab = "t n"
```

You can edit the file by hand. The names on the left are the command ids, and [Extending koalaty](extending.md#command-ids) lists them. Two keys are written with a space between them. `space` is the space bar. Reload with `Config: reload` in the command list.

Koalaty starts with a `keys.toml` it cannot use. A line with a command id it does not know, or with a key that clashes with another command, is left out, and that command keeps its default key. The bottom row and `koalaty doctor` name the file and the line. Until the file is right the key settings do not write it. See [Mistakes in the file](config.md#mistakes-in-the-file).

## What follows the change

- The `ctrl+alt` shortcut from input mode follows. If agents are on `x`, `ctrl+alt+x` opens them while typing.
- The help on `?` and the command list show your keys.
- An [action](config.md#actions) of the config on the same key comes first.

## Keys that are not here

Keys with `ctrl`, such as `ctrl+;` and `ctrl+'`, are set in `config.toml`. So are overlays and your own actions. See [Config file and your own actions](config.md).

Three keys of normal mode are fixed: a digit goes to that tab, and `ctrl+u` and `ctrl+d` scroll the pane.

Keys inside panels, forms and visual mode are fixed. So is `ctrl+v` in input mode, which [pastes an image into a pane on another machine](copying.md#pasting-an-image-into-a-pane-on-another-machine).
