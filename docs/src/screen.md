# Reading the screen

The colours are Catppuccin Mocha. The icons need a Nerd Font, in your terminal and, to see them in the drawings here, in your browser. See [Compatibility](compatibility.md#fonts).

## Top row

```
 webapp    feat/login ↑2 ↓1 +1 ~3 ?2   aws 1234           devbox  ~/Projects/webapp
```

On the left: the space's name, the branch with git counts, and the output of your status actions, each after its name. On the right: the machine when it is not this one, and the folder the space was made in. When the row is too narrow, the folder is left out first.

| Mark | Meaning |
| --- | --- |
| `↑2` | two commits ahead of the remote |
| `↓1` | one commit behind |
| `+1` | one staged file |
| `~3` | three changed files |
| `?2` | two untracked files |
| `!1` | one conflicted file |

A count of zero is left out.

## Sidebar

```
 󱜿                          4

  ──────────────────────────
▌  ~
▌  ~
   mobile-app
    main +12 -3          ● ○
   website                 2▫
    main ↑1

  ──────────────────────────
   koalaty
    main +167 -84          !

 AGENTS ─────────────────────
 Needs you 1
   koalaty           3m   !
    Which test?

 Done 1
   mobile-app       <1m   ●
    Fix the sync

 Working 1
   website           5m   ●
    deploy

 Idle 1
▌  ~                12m   ○
▌   Claude Code

 MACHINES ───────────────────
    this machine
    devbox
 4/4 spaces
```

Top to bottom: the bar with the koala, the spaces, the agents, `MACHINES`, and a last row that counts the spaces.

### The bar on top

It has the koala `󱜿` on the left. On the right is the count of listed spaces, when there is more than one. With the sidebar narrowed to some projects, that is fewer than all. See [Projects and scope](projects.md).

### The list

Every space has two rows, this machine's first. Names are bold.

```
   webapp                  2▫
    feat/login ↑2 +20 -10 ● ○
```

| Part | Meaning |
| --- | --- |
| `webapp` | the space's name: the one you gave it, else the folder of the git checkout its first terminal is in, else its folder |
| `2▫` | the space has two tabs. A space with one tab shows nothing here |
| ` feat/login` | the git branch of its folder |
| `↑2` | commits ahead of the remote. `↓` counts the ones behind |
| `+20 -10` | lines added and deleted against the last commit. `!` counts conflicted files |
| `● ○` | one mark per agent in the space, the most urgent first, six at most |

Until koalaty has read the git state of a space, the second row shows the space's folder instead. A space outside git has no branch, so its second row stays the folder. A machine that goes offline keeps what was read last.

A space in a git worktree is listed under the space of its repository, after a `└`.

The marks:

| Mark | Meaning |
| --- | --- |
| red `!` | an agent needs you: it is blocked or failed |
| green `●` | an agent is done and nobody has looked at it yet |
| yellow `●` | an agent works |
| faint `○` | an agent is idle |

### Machines

When a space is on another machine, each machine has a heading row with its icon, and its spaces under it. The icon is in colour while the machine is up. The heading of a machine that is down has a grey icon and says `offline` on the right. The names of the machines are under `MACHINES` at the bottom.

```
 󱜿                          3

  ──────────────────────────
▌  webapp
▌   main +3 -1
   notes
    main

  ─────────────────  offline
   webapp
    main
```

### The visible space

The space on screen is a lighter block with a bar down its left edge.

### Agents

Under the spaces is the `AGENTS` heading. Every agent that reports a status is listed under it.

- The groups are `Pinned`, `Needs you`, `Done`, `Working` and `Idle`, in this order, each with its count and an empty row before the next. A group without an agent is left out. Inside a group the agent that changed last is first.
- An agent has two rows. The first has the icon of its program, such as Claude's, and the space's name. On the right are how long the agent has had its status, the icon of its machine, and the mark.
- The second row is the tab's name if someone named the tab, else what the agent says it is doing, else its program.
- The agent in the focused pane is a lighter block with a bar at its left edge.
- The agents have the lower half of the sidebar, as in the Herdr app. The spaces scroll in the upper half. A group that needs more rows than its share takes the ones the others leave. Agents that still do not fit give way to a line `+N more`.
- Claude, Codex, Gemini, Copilot, Cursor, OpenCode, Pi, Amp and Crush have their own icon, and other programs a robot.

With the sidebar narrowed, a last line counts the agents that need you or are done outside the scope: ` 2 waiting outside the scope`.

`m` pins the focused pane's agent to the top, or unpins it. More in [Agents](agents.md).

### Lower section

`MACHINES` near the bottom lists every machine, once you have added one. The icon is green for a connected machine. Otherwise the row says the state on the right, with a yellow icon while the machine connects and a red one else.

### The last row

The last row says how many spaces the sidebar lists, of all there are.

```
 7/7 spaces
```

With the sidebar narrowed by `g p`, it adds the scope.

```
 4/7 spaces  website, koalaty
```

More in [Projects and scope](projects.md).

### Width

`r e` makes the sidebar wider and `r E` narrower, two columns at a time, between 16 and 60 columns. `e` or `E` again keeps going, until another key. The width is saved, and comes before `[sidebar] width` of the config.

`e` hides the sidebar and shows it again. Koalaty hides it by itself when the window has fewer than 40 columns left for the panes.

## Bottom row

```
 NORMAL  a   1 claude ◫2   2 server ●   3 tests ◫2 zoom          space commands  ·  ? keys
```

| Part | Meaning |
| --- | --- |
| `NORMAL` | the mode: `NORMAL`, `INPUT` or `VISUAL`. An overlay has the whole screen, this row too |
| `a` | the first key of a two-key command, while koalaty waits for the second |
| the tabs | the current one is highlighted |
| `◫2` | number of panes, for a tab with more than one |
| `zoom` | a pane is zoomed |
| the dot | the most urgent agent status in the tab |
| right end | the last message, for six seconds. Else what koalaty is doing, such as `worktree feat/login …`. Else a hint: `ctrl+; normal` while you type, and `space commands  ·  ? keys` |

## Pane frames

A lone pane has no frame. With several, each has a frame, and the top edge carries the program, a dot with the agent's status, and the title. The focused pane's frame is thick and in the accent colour. A zoomed pane says `zoom`.
