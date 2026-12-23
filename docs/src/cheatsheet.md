# Key cheat sheet

These are the default keys. `?` inside koalaty shows the ones you have now, and `s k` lists every command with its key.

## While typing too

| Key | Does |
| --- | --- |
| `ctrl+;` | normal mode, from input and visual mode. `ctrl+\` on a terminal without the kitty keyboard protocol |
| `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` | focus the pane on that side. While you type, a pane that runs Neovim or Vim gets the keys itself |
| `ctrl+'` | Neovim, from every mode |
| `ctrl+alt+1` to `9` | tab n. `alt+1` to `9` too |
| `ctrl+alt+key` | that normal-mode key, then back to typing |

The `ctrl+alt` keys and `ctrl+h` `j` `k` `l` work in normal and input mode.

## Normal mode

The first letter of a two-key command says what it does: `s` searches, `g` sets what the sidebar shows, `a` adds, `d` deletes, `y` copies, `r` resizes, rearranges and renames.

### Single keys

| Key | Does |
| --- | --- |
| `i` | input mode |
| `v` | visual mode, to copy text |
| `space` | every command by name. Other text runs as a shell line in a new tab |
| `?` | help |
| `,` | key settings |
| `e` | show or hide the sidebar |
| `z` | zoom the pane |
| `m` | pin or unpin the agent of the focused pane |
| `q` | your actions from the config |
| `/` `f` | visual mode and search up, open a link |
| `ctrl+u` `ctrl+d` | scroll the pane half a page. Normal mode stays. `i` shows the end again |
| `Q` | quit. Terminals keep running |

### Move

| Key | Does |
| --- | --- |
| `h` `l` | back, forward through visited places |
| `1` to `9` | that tab of the space |
| `j` `k` | next, previous space, in the sidebar's order |
| `{` `}` | the space last used on the previous, next machine |
| `[` `]` | previous, next tab |
| `J` `K` | next, previous agent, in the sidebar's order |
| `H` `L` | back, forward through visited places, agents only |
| `n` `p` | next, previous agent that waits |

### `s` searches

| Key | Lists |
| --- | --- |
| `s a` | everything: every pane of every space |
| `s h` | agents: pinned ones first, then the most urgent |
| `s s` | spaces, grouped by machine, each with a code of digits |
| `s r` | spaces, most recently used first. `enter` alone goes to the space before |
| `s k` | every command with its key |

### `g` sets what the sidebar shows

| Key | Does |
| --- | --- |
| `g p` | pick the projects the sidebar shows |
| `g a` | show every space |

### `a` adds

| Key | Does |
| --- | --- |
| `a s` | a space, in this folder and on this machine |
| `a w` | a space in a new git worktree of this repository |
| `a t` | a tab |
| `a h` `a j` `a k` `a l` | a pane to the left, below, above, right |

### `d` deletes

| Key | Does |
| --- | --- |
| `d d` | close the pane. The tab closes with its last pane, the space with its last tab |
| `d t` | close the tab |
| `d w` | close the space, after a yes or no question |
| `d x` | close the space and delete its git worktree, after a yes or no question |

### `y` copies

| Key | Does |
| --- | --- |
| `y y` | where this pane is, for an agent |
| `y f` | the folder of this pane |
| `y l` | the line of the pane's cursor |

### `r` resizes, rearranges and renames

| Key | Does |
| --- | --- |
| `r h` `r j` `r k` `r l` | resize, again and again until another key |
| `r e` `r E` | sidebar wider, narrower, repeat `e` or `E` to continue |
| `r H` `r J` `r K` `r L` | rearrange: move the pane to that side |
| `r t` | rename the tab |
| `r s` | rename the space |

## Input mode

| Key | Does |
| --- | --- |
| `ctrl+v` | paste an image into a pane on another machine |
| `enter` | in the pane of an agent, leaves input mode when the agent starts to work |

## In a panel

| Key | Does |
| --- | --- |
| type | filter |
| `enter` | open the row |
| `up` `down` | move. `tab` and `shift+tab`, and `ctrl+n` and `ctrl+p`, do the same |
| a digit | open that row, in numbered lists, with nothing typed |
| digits | in the navigator, the row with that code |
| `ctrl+key` | the commands in the footer |
| `esc` | close |

## In a form

| Key | Does |
| --- | --- |
| `tab` | complete, or next field |
| `enter` | next field, save on the last |
| `down` `up` `shift+tab` | next, previous field |
| `ctrl+s` | save from any field |
| `ctrl+u` `ctrl+w` | clear the field up to the cursor, delete a word |
| `esc` | cancel |

## Spaces panel

| Key | Does |
| --- | --- |
| `enter` | go to the space. With nothing typed, the space before this one |
| `ctrl+c` | new space |

## Projects panel

| Key | Does |
| --- | --- |
| `enter` | narrow the sidebar to the project, or to all marked ones |
| `esc` | close and keep the scope |
| `space` | mark or unmark the row and move down |

## Key settings

| Key | Does |
| --- | --- |
| `enter` | asks for the new key |
| `ctrl+r` | default key |
| `ctrl+u` | no key |

## A yes or no question

| Key | Does |
| --- | --- |
| `y` `enter` | yes |
| `n` `q` `esc` | no |

## List of links

`f` in visual or normal mode opens it.

| Key | Does |
| --- | --- |
| `enter` | open the URL in the browser, the file in the space's Neovim |
| `ctrl+o` | open with the system's default app |
| `ctrl+y` | copy the URL or path |

## Visual mode

| Key | Does |
| --- | --- |
| `h j k l` `w b e` `0 ^ $` | move. The arrow keys, `home` and `end` too |
| `zt` `zz` `zb` `gg` `G` | top, middle, bottom of the pane, first and last line |
| `ctrl+u d y e` | scroll half a page, a line. `pageup` and `pagedown` scroll a page |
| `v` `V` `o` | select, select lines, other end |
| `y` | copy |
| `/` `?` `n` `N` | search forward, back, next match, previous match |
| `f` `gd` | open a URL or file on screen, the one under the cursor |
| `esc` `q` | drop the selection, leave |
| `i` | input mode |
| `ctrl+;` | normal mode at once |
