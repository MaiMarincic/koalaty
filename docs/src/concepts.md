# The four things on screen

Koalaty has four nested things. Once these are clear, every key makes sense.

```
machine           this machine
└─ space          webapp       (a folder with its tabs)
   └─ tab         1 claude
      └─ pane     claude │ zsh
```

## Pane

A pane is one terminal. It runs a shell, an agent, or any program.

## Tab

A tab is a screen of panes. One pane fills it, or several tile it. A space usually has a few tabs: one for the agent, one for tests, one for a server.

## Space

A space is **one folder with its tabs**. This is the thing you switch between most.

Spaces, tabs and panes are shared with the Herdr desktop app. One made there shows here, and the other way round. See [Integrations](integrations.md).

`a s` opens one more space like the one you are in: in the folder that space was made in, on its machine. The command list has a form for a space in another folder. A space exists while it has a tab, and closes with its last one.

Think of a space as "everything I have open for this task".

The sidebar lists every space.

```
 󱜿                           4

▌  webapp
▌   main +3 -1
   └ feat-login
      feat/login +20 -10
   backend
    main                    ●
   notes
    main
```

A space shows its name. Under it is the git branch, or the folder when the space is outside git. Until you give it a name, that is the folder of the git checkout its first terminal is in, else that terminal's folder. A git worktree is listed under the space of its repository. See [Spaces](spaces.md).

## Machine

A machine is a computer that holds spaces. Koalaty runs on one, called `this machine`. Another machine is a computer that core reaches over ssh. Once a space is open on another machine, the sidebar groups the spaces by machine. See [Other machines](machines.md).

## How the keys map to this

| Level | Step through | Jump to |
| --- | --- | --- |
| Pane | `ctrl+h` `ctrl+j` `ctrl+k` `ctrl+l` | |
| Tab | `[` `]` | `1` to `9` |
| Space | `j` `k` | `s r`, `s s` |
| Machine | `{` `}` | |
| Anything | | `s a` |

`j` and `k` move between spaces, as the sidebar is drawn. `[` `]` and the digits move between the tabs of a space.
