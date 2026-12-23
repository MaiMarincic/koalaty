# Moving around

There are four ways to get somewhere. Pick by how far away the target is.

| Target is | Use | Keys |
| --- | --- | --- |
| next to you | a step | `j` `k` `{` `}` `[` `]`, a digit |
| somewhere you know the name of | a search | `s` and a letter |
| somewhere you have just been | history | `h` `l`, `H` `L` for agents |
| an agent that waits | attention | `n` `p` |

## Steps

Spaces sit above each other in the sidebar, so `j` and `k` move between them. Tabs have numbers in the tab bar, so a digit goes to one.

| Key | Moves |
| --- | --- |
| `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` | to the pane on that side |
| `1` to `9` | to that tab of the space |
| `[` `]` | to the previous, next tab |
| `j` `k` | to the next, previous space in the sidebar |
| `{` `}` | to the previous, next machine in the sidebar |

`j` and `k` walk every space the sidebar lists, in its order. `g p` narrows the sidebar to the projects you pick, and the steps follow. See [Projects and scope](projects.md). `{` and `}` take bigger steps: they jump a whole machine, and land on the space you used last there. The steps go around at the ends of the list.

`J` and `K` step through the agents of the sidebar's list in the same way.

## The spaces panel and searches

`s` opens a search. The second letter says what to list.

| Keys | Lists | Good for |
| --- | --- | --- |
| `s a` | every pane of every space | "take me to that thing", when you know a word of it |
| `s h` | every agent: pinned ones first, then the ones that wait | seeing what all agents are doing |
| `s s` | the spaces of the sidebar, grouped by machine. This is the navigator | a precise jump |
| `s r` | spaces, most recently used first. This is the spaces panel | switching space |
| `s k` | every command with its key | finding the key for something |

Every search works the same way:

1. Type a few letters. Matching is fuzzy, so `wbap` finds `webapp`. Words match in any order.
2. `up` and `down` move. `enter` opens the selected row.
3. `esc` closes the panel.

### Enter alone goes back

`s r` and `s a` are sorted by recent use, with the place you are in **last**. So the top row is where you were before: in `s r` the space used before, at the tab you left it on, and in `s a` the first pane of that space.

`s r` `enter` flips between your two most recent spaces. No typing needed. The navigator, `s s`, is in the sidebar's order and opens with the space of the place you visited before selected, so after a change of space `enter` alone flips back there too.

`s h` has the order of the sidebar's agents list, and `s k` the order of the command list.

### Search everything

`s a` is the one to learn first. Each row is one pane, and the filter matches the space, the tab name, the program, and what an agent says it is doing.

```
╭ Everything ───────────────────────────────────────────────╮
│ ❯ login                                                   │
│                                                           │
│▎● login   claude  ·  Fixing login                         │
│   login-backend   zsh                                     │
╰───────────────────────────────────────────────────── 2/14 ╯
```

### Row numbers

The short lists, `s r` and `s h`, number their first nine rows while nothing is typed. Press the digit to open that row at once.

The navigator, `s s`, is titled `Go to` and lists the spaces by machine. Every row has a code: the machine's number, then the space's.

```
│ 1     this machine                             │
│ 11     webapp  main                             │
│ 12     login  feat/login                +20 -10 │
│ 2     devbox                                   │
│ 21     backend  main                            │
```

Typing digits keeps the rows whose code starts with them, and a full code that starts no other code opens its row at once: `12` goes to the space `login`. `enter` on a machine's row goes to the space used last there. After a week the codes of your usual places are in your fingers.

The navigator follows the sidebar's scope. `s r` and `s a` list every space.

## History

Koalaty remembers the places you visit. A place is a tab of a space, with its focused pane.

| Key | Goes |
| --- | --- |
| `h` | back through visited places |
| `l` | forward again |
| `H` `L` | the same, stopping only at places with an agent |

Back and forward work like the buttons of a browser. The history holds the last hundred places and starts empty with koalaty. For two places you bounce between, such as an agent and the docs, press back, then forward.

## Attention

| Key | Goes |
| --- | --- |
| `n` | to the next agent that is blocked, failed or done |
| `p` | to the previous one |

These cross spaces and machines, and go around at the end. They are the fastest way to work through a queue of agents: `n`, answer, `n`, answer. With nobody waiting, `n` says `no agent is waiting`.

## From input mode

Every key on this page works while typing, with `ctrl+alt` held for the first key.

| Normal mode | While typing |
| --- | --- |
| `j` | `ctrl+alt+j` |
| `n` | `ctrl+alt+n` |
| `s a` | `ctrl+alt+s`, then `a` |

You land back in input mode after, ready to type in the new place.

## Which one should I use?

A short rule that covers most days:

- **Same space:** a digit for the tab, and `ctrl+h` `j` `k` `l` for the pane.
- **Another space in the sidebar:** `j` `k`.
- **Anywhere else:** `s a` and three letters.
- **Back:** `h`. `H` for the agent before.
- **An agent wants something:** `n`.
