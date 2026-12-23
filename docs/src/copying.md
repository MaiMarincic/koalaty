# Copying, searching and opening links

Visual mode copies any text on screen with the keyboard. It works like Vim's visual mode. It also searches a pane and opens the URLs and files a pane shows.

## The short version

```
v          enter visual mode
k k k      move up to the line
y          copy the line
```

The line is on your clipboard and you are back in normal mode. The bottom row says `yanked 1 line`.

## Selecting part of a line

```
v          enter visual mode
           move to the start
v          start selecting
           move to the end
y          copy
```

## Searching

```
v          enter visual mode
/error     type what to find, then enter
n          next match
N          previous match
```

`?` searches back. A search covers the pane under the cursor and its scrollback. Past the last match it starts again at the top. The pane scrolls when the match is not on screen.

Lower case finds both cases: `error` finds `Error`. With an uppercase letter the case has to match. `/` and `enter` with nothing typed searches for the last text again.

With a selection, the search moves its end. In visual mode, `v /word enter y` copies from the cursor up to the word.

## Opening links and files

```
v          enter visual mode
f          list the URLs and files on screen
enter      open the selected one
```

The list has every URL and every existing file or folder the panes show. The one under the cursor is first, so `f` `enter` opens it. Type to filter.

| Key | Does |
| --- | --- |
| `enter` | a URL opens in the browser, a file in the space's Neovim |
| `ctrl+o` | open with the system's default app, `open` on macOS and `xdg-open` on Linux. Not for a file on another machine |
| `ctrl+y` | copy the URL or path |

`gd` opens the URL or file under the cursor at once.

`src/app.rs:120` opens the file at line 120. A relative path is looked up in the space's folder, on the space's machine. `a/` and `b/` before a path in a diff are dropped. A path that wraps onto a second row is not found.

## From normal mode

These keys start visual mode and act at once:

| Key | Does |
| --- | --- |
| `/` | search up from the bottom. `n` goes further up, `N` back down |
| `f` | list the URLs and files on screen |
| `y l` | copy the line of the pane's cursor, and stay in normal mode |

`ctrl+u` and `ctrl+d` scroll the focused pane half a page without visual mode. You stay in normal mode, and `i` shows the end of the pane again. Press `v` on the scrolled pane to copy from there. A full-screen program gets the two keys as mouse wheel events and scrolls itself.

## Copying where a pane is

Two keys of normal mode copy without visual mode.

| Key | Copies |
| --- | --- |
| `y y` | where the focused pane is, for an agent |
| `y f` | the folder the focused pane is in |

`y y` copies lines like these to the clipboard, so you can paste them to another agent:

```
space: koalaty (sp3f2a…)
tab: 2 review (tb91c0…)
terminal: devbox/t7 (read it with `hc read devbox/t7`)
agent: Claude Code working
machine: devbox
folder: /home/me/.herdr/worktrees/koalaty/review
branch: review
worktree of: /home/me/Projects/koalaty
```

| Line | Is there |
| --- | --- |
| `tab`, `terminal` | when the space has a tab, and the pane a terminal |
| `agent` | when the pane runs an agent that reports its status |
| `machine` | always. It reads `this machine` for the one koalaty runs on |
| `branch` | in git |
| `worktree of` | in a worktree |

`y f` copies the folder the pane is in at that moment, so it follows a `cd`.

## Full-screen programs

An agent's full-screen UI, `less` and Neovim draw on the alternate screen, which has no scrollback. The scroll keys go to the program instead, as mouse wheel events when it reads the mouse. A program that does not read the mouse gets arrow keys, when it asked for that the way `less` does. A real terminal does the same.

A selection follows the rows as the program scrolls them, and koalaty keeps the rows that leave the screen. A yank then has everything from one end of the selection to the other, also what is no longer shown. Rows the program keeps in place, such as an agent's input box, are left out.

- With a selection a scroll key moves a third of the pane at most, and waits for the program to show it. Koalaty finds how far the rows went by what both pictures share.
- With a selection, `k` at the top of the pane and `j` at its bottom scroll the program too.
- `gg` and `G` do not reach the program.

## Keys

| Key | Does |
| --- | --- |
| `h` `j` `k` `l`, the arrow keys | move |
| `w` `b` `e` | next word, previous word, end of word |
| `0` `^` `$` | start of line, first character, end of line. `home` and `end` too |
| `zt` `zz` `zb` | top, middle, bottom of the pane |
| `gg` `G` | first, last line |
| `ctrl+u` `ctrl+d` | scroll half a page up, down. `pageup` and `pagedown` scroll a page |
| `ctrl+y` `ctrl+e` | scroll a line up, down |
| `v` | select characters. Again drops the selection |
| `V` | select whole lines |
| `o` | jump to the other end of the selection |
| `y` | copy the selection, or the line without one |
| `/` `?` | search forward, back |
| `n` `N` | next, previous match |
| `f` | list the URLs and files on screen |
| `gd` | open the URL or file under the cursor |
| `esc` | drop the selection. Without one, leave visual mode |
| `q` | leave visual mode |
| `i` | input mode |
| `ctrl+;` | leave visual mode, as it leaves input mode |

## How it behaves

- The panes freeze while you are in visual mode, so output that streams in does not move the text under your cursor.
- The cursor can go anywhere on the frame, the sidebar and status row included.
- Line and word motions stay inside the pane under the cursor.
- A selection stays in the pane it started in. Scroll up past the top and it reads the scrollback, or the rows it kept from a full-screen program.
- Going to another space, or a change of the window's size, leaves visual mode.

## Where the copy goes

Koalaty sends the text to your terminal's clipboard with OSC 52, which also works over ssh. On a local Mac it runs `pbcopy` as well. Your terminal has to allow programs to write the clipboard. See [Compatibility](compatibility.md#terminals).

## Pasting an image into a pane on another machine

A program on another machine cannot read your clipboard. In input mode, with an image on the clipboard, `ctrl+v` in a pane on another machine does this:

1. Koalaty saves the image to a file.
2. It sends the file to that machine with `hc put`.
3. It pastes the file's path into the program.

Claude Code then attaches the image. The message row shows `sending the image to <machine>` meanwhile. The Herdr app does the same.

- In a pane on this machine `ctrl+v` goes to the program, which reads the clipboard itself.
- Without an image on the clipboard `ctrl+v` also goes to the program.
- On macOS koalaty reads the clipboard with `osascript`, and `sips` when the image is not a PNG. On Linux it uses `wl-paste` or `xclip`, and takes a PNG.
- It does not work when you reach koalaty itself over ssh, because that clipboard is not yours.
