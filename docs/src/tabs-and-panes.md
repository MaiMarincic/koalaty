# Tabs and panes

## Tabs

| Key | Does |
| --- | --- |
| `a t` | add a tab |
| `r t` | rename the tab |
| `d t` | close the tab |
| `1` to `9` | that tab |
| `[` `]` | previous, next tab |
| `ctrl+alt+1` to `9` | tab by number, while typing. `alt+1` to `9` does the same |

The tab bar is on the bottom row. A new tab goes right after the current one. When the tabs do not fit, `‹` and `›` mark the side that has more.

A new tab or pane starts in the folder the focused pane is in. `cd` somewhere and `a t` opens the next tab there. The Herdr app does the same.

`a t` puts you in input mode, ready to type.

```
 NORMAL   1 claude ◫2   2 server ●   3 tests ◫2 zoom
```

| Mark | Meaning |
| --- | --- |
| `◫2` | the tab has two panes |
| `◫2 zoom` | one of them is zoomed |
| the dot | the most urgent agent status in the tab |

## Panes

| Key | Does |
| --- | --- |
| `a h` `a j` `a k` `a l` | add a pane to the left, below, above, right |
| `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` | focus the pane on that side |
| `r H` `r J` `r K` `r L` | rearrange: move the pane to that side. Normal mode |
| `r h` `r j` `r k` `r l` | resize. Keep pressing the direction to continue |
| `z` | zoom the pane to the whole tab, and back |
| `d d` | close the pane |

`a` and a direction splits the focused pane and puts you in input mode in the added one. `d d` on the last pane of a tab closes the tab, and on the last tab the space.

A lone pane fills the tab with no frame. With two or more, each pane gets a frame with its program, agent status and title in the top edge. The focused pane has a thick frame in the accent colour. A zoomed pane keeps its frame and says `zoom`. Panes follow the Herdr app's layout: the panes of a tab tile the area.

### Resizing

`r` starts a resize, and it stays on while you press directions. `r l` moves the border on the pane's right side to the right. The last pane of a row or column has no border after it, so there the border before it moves.

After a resize the next key is still read as the second key of an `r` command: `e` widens the sidebar and `t` renames the tab. Any other key ends the resize and does nothing else: press it again for its own command.

```
r l l l l     grow to the right four times
```

### Focus and Neovim

`ctrl+h` `j` `k` `l` move the focus in normal mode and while you type. They do nothing in visual mode. While an overlay shows, its program gets them.

While you type they move the focus only when the tab has more than one pane and is not zoomed. In a pane that runs Neovim or Vim the editor gets those keys, so its own window movement still works. In normal mode they always move koalaty's focus.

`pane_focus = false` under `[keys]` in the [config](config.md) turns the four keys off.

## Running a one-off command

`space` opens the command list. Whatever you type is also offered as its last row, `Run in a new tab:`. With text that matches no command it is the only row, and `enter` runs it as a shell line in a new tab of the space. When commands match too, `up` goes to the last row.

```
space
cargo test
enter
```

- The line runs with `sh -c`, in the folder the focused pane is in. When that folder has an `.envrc` and direnv is installed, it runs under `direnv exec`.
- The tab is named after the first word and you are in input mode.
- When the command ends, the tab prints `[exit 0] enter closes this tab` and waits, so you can read the output.

A `run` action of the [config](config.md#run-a-command) starts its tab the same way.

## When a program ends

A pane whose program exits closes. A tab closes with its last pane.

A space closes with its last tab, as in the Herdr app. Its folder stays on disk. To open a space there again, pick `Space: add in another folder, with a form` in the command list.

Every pane has its terminal from the moment it exists. A new tab, pane and space start theirs right away.

If koalaty cannot show a pane's terminal, the pane shows the error and `i or enter retries · d d closes the pane`. `i` goes to input mode and tries again, and so does `enter` in input mode.

A pane the Herdr app filled with something other than a terminal says `this pane holds something only the Herdr app shows`.
