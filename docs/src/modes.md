# Modes: commands, typing, copying

Koalaty has three modes, like Vim. The bottom row always names the current one, left of the tabs.

| Mode | Your keys go to | Enter it with | Leave it with |
| --- | --- | --- | --- |
| Normal | koalaty | `ctrl+;` | |
| Input | the program in the pane | `i` | `ctrl+;` |
| Visual | a cursor over the screen, for copying, searching and opening links | `v` | `q`, `ctrl+;`, `esc` with nothing selected |

## Why modes

A terminal program has a problem. Every key you press might be meant for it, or for the shell inside it. Most tools solve this with a prefix key before every command.

Koalaty gives commands their own mode instead. In normal mode, a command is one or two plain letters: `j`, `a t`, `s a`. No prefix, no modifier.

## Adding puts you in input mode

Adding a space with `a s`, a tab with `a t`, or a pane with `a h` `a j` `a k` `a l` puts you in input mode, ready to type.

## Enter in an agent's pane

In input mode, `enter` in the pane of an agent leaves input mode when that agent goes from not working to working within three seconds. That is what sending a message does. You are in normal mode while the agent works.

`enter` anywhere else stays in input mode:

- in a shell
- in a picker such as navi or fzf
- in an agent that does not start to work, or that works already
- with a modifier, such as `shift+enter`

The agent must report its status. See [Integrations](integrations.md) for the Claude Code hook.

Turn it off in the [config](config.md):

```toml
[keys]
normal_after_submit = false
```

## Commands without leaving input mode

Switching modes for one command gets old. So there is a shortcut.

**`ctrl+alt` with a key runs that normal-mode key, then puts you back in input mode.** This is the layer.

| While typing | Does |
| --- | --- |
| `ctrl+alt+j` | next space |
| `ctrl+alt+]` | next tab |
| `ctrl+alt+n` | next waiting agent |
| `ctrl+alt+s` then `a` | search everything |
| `ctrl+alt+1` | tab 1 |

A key means the same thing in both places. Learn `j` once and `ctrl+alt+j` comes free.

A key that changes the mode itself, such as `ctrl+alt+v` for visual mode, leaves you in that mode. Some terminals send `ctrl+alt` with a digit as `alt` with the digit, so koalaty takes `alt+1` to `alt+9` for tabs as well.

The layer works from input and normal mode. It does not work in visual mode or while an overlay such as Neovim shows.

## Keys that skip the mode question

A few keys are used so often that they work while you type too.

| Key | Does | Works in |
| --- | --- | --- |
| `ctrl+;` | normal mode | input and visual mode |
| `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` | focus the pane on that side | normal and input mode |
| `ctrl+'` | show or hide Neovim | every mode |

While you type, `ctrl+h` `j` `k` `l` move the focus only when the tab has more than one pane and is not zoomed. In a pane that runs Neovim or Vim the editor gets them, so its own window movement still works. Otherwise the key goes to the program.

A terminal without the kitty keyboard protocol cannot send `ctrl+;`. There `ctrl+\` leaves input and visual mode, and the bottom row names it. `leave_input` in `config.toml` sets a key of your own that such a terminal sends, such as `ctrl+g`: the bottom row then names that one, and `ctrl+\` keeps working. See [Compatibility](compatibility.md#terminals).

## Two-key commands

Some commands take two keys. The first key says what the command does.

| First key | Family | Examples |
| --- | --- | --- |
| `s` | search | `s a` everything, `s h` agents, `s r` spaces last used first |
| `g` | what the sidebar shows | `g p` pick projects, `g a` every space |
| `a` | add | `a t` a tab, `a l` a pane to the right, `a s` a space |
| `d` | delete | `d d` close the pane, `d t` the tab, `d w` the space |
| `y` | copy | `y y` where this pane is, `y f` its folder |
| `r` | resize, rearrange and rename | `r l` moves the pane's border to the right, and `l` again keeps going. `r t` renames the tab |

After the first key, the bottom row shows it next to the mode, so you can see that koalaty waits for the second.

## Digits

A digit goes to that tab of the space: `2` is the second tab.

## Panels and forms

Search panels and forms are not a mode. They open on top, take your keys, and close.

- In a panel, typing filters, `up` and `down` move, `enter` opens the selected row and `esc` closes.
- In a form, `tab` or `enter` goes to the next field, and `ctrl+s` saves from any field.
- The footer of a panel lists its extra commands, such as `^c new space` in the spaces panel. `^` means `ctrl`.
- A yes or no question takes `y` or `enter` for yes, and `n`, `q` or `esc` for no.
