# What koalaty is

Koalaty is a terminal program that holds all your work in one window. Each folder you work in is a space with its own tabs and split panes, and coding agents run in those panes. You move between all of it with the keyboard.

It runs on [herdr-core](https://github.com/herdrdev/herdr-core). Core keeps the terminals alive. Koalaty draws them and handles keys. Quitting koalaty ends nothing: every shell and agent keeps running, and the next start shows them again.

## The problem it solves

Work on a few repos with a few agents and you end up with a pile of terminal windows. Three questions come up all day:

1. Where is the terminal for that branch?
2. Which agent is waiting for me?
3. How do I get back to where I just was?

Koalaty answers each with one or two keys.

| Question | Key |
| --- | --- |
| Where is that thing? | `s a`, then type part of its name |
| Which agent waits? | `n` goes to the next one, `s h` lists them all |
| Where was I? | `h` goes back |

## How it is laid out

```
 󱜿                           4  feat-login    feat/login ↑2 ~3
                              ┏━ Claude Code ● working ━━━━┓╭─ zsh ────────────────╮
   webapp                     ┃                            ┃│                      │
    main                     ┃                            ┃│                      │
▌  └ feat-login               ┃                            ┃│                      │
▌     feat/login +20 -10     ┃                            ┃│                      │
   backend                    ┃                            ┃│                      │
    main                   ● ┃                            ┃│                      │
   notes                      ┃                            ┃│                      │
    main                     ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛╰──────────────────────╯
 4/4 spaces                    NORMAL    1 claude ◫2 ●   2 tests
```

- The **sidebar** on the left lists your spaces, with the git branch of each, and under them the agents.
- The **panes** on the right are the terminals of the visible space.
- The **top row** says where you are and what git thinks of it.
- The **bottom row** shows the mode and the tabs.

## How to read these pages

Koalaty is alpha, for Linux and macOS. [Compatibility](compatibility.md) says what it needs.

Read the three pages under "Start here" in order. They take ten minutes and cover everything needed for daily use. After that, [A feature from start to finish](workflow.md) walks through a real task, and [Moving around](moving-around.md) explains how to switch fast.

Keys are written as you press them. `s a` means `s`, then `a`. `ctrl+;` means both at once.
