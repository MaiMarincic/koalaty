# Projects and scope

The sidebar lists every space. With many spaces open that is a long list. The scope narrows the sidebar to the projects you work on.

## What a project is

- A project is a git repository by the name of its folder. Its worktrees belong to it, and so does a repository of the same name on another machine.
- A space outside git is its own project, named after its folder. The home folder is `~`.
- Koalaty works the project out from the folder the space's first terminal is in. Nobody registers a project.

## Picking projects

```
g p
```

```
╭ Projects · space marks, enter narrows the sidebar ─────────────────╮
│ ❯ type to filter                                                   │
│                                                                    │
│▎✓ ● koalaty  3 spaces  ·  2 worktrees  ·  @devbox                  │
│     website  1 space                                               │
│     webapp  2 spaces  ·  1 worktree                                │
│     ~  1 space                                                     │
╰─────────────────────────────────────────────────────────────── 4/4 ╯
```

- There is one row per project, last used first.
- A row shows how many spaces and worktrees the project has, and the other machines it is on.
- A dot has the colour of the most urgent agent status in the project.
- The projects of the current scope are marked with `✓` when the panel opens.

| Key | Does |
| --- | --- |
| `enter` | narrows the sidebar to the selected project, when no row is marked |
| `space` | marks the row with `✓` and moves down. Again unmarks it |
| `enter` with marks | narrows the sidebar to all marked projects |
| type | filter |
| `esc` | close and keep the scope |

## Showing every space

```
g a
```

The sidebar lists every space again.

## The narrowed sidebar

```
 󱜿                           3

  ──────────────────────────
▌  koalaty
▌   main
   └ scope
      scope +12 -3

  ──────────────────────────
   koalaty
    docs                    ●

 AGENTS ─────────────────────
 Done 1
    koalaty           2m   ●
    Write the docs
 1 waiting outside the scope !

 MACHINES ───────────────────
    this machine
    devbox
 3/7 spaces  koalaty
```

- The sidebar lists only the spaces of the projects in the scope.
- The visible space is listed too when it is outside the scope.
- `j` `k`, `{` `}` and the agents list follow the scope. So does the navigator, `s s`.
- The bar on top counts the listed spaces, when there is more than one.
- If the visible space is outside the scope you pick, koalaty goes to the space used last inside it.

`s a`, `s h` and `s r` do not follow the scope. They list every space and every agent.

### The last row

The last row of the sidebar says how many spaces are listed of all, then the scope.

```
 4/7 spaces  website, koalaty
```

Without a scope it reads ` 7/7 spaces`. `g a` shows every space again.

### Agents outside the scope

The agents list shows the agents of the listed spaces. Agents that need you or are done in other spaces are counted in its last line, with the mark of the most urgent.

```
 2 waiting outside the scope !
```

`n` still goes to them.

## Where the scope is kept

Koalaty saves the scope in its own core document, `koalaty`. It is still set after a restart. The Herdr app does not see it. Two koalaty instances on one core session share it.
