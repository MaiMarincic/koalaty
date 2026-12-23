# Spaces

A space is a folder on a machine with its tabs. It is the thing you switch between most.

The sidebar lists every space, this machine first. `s r` switches space, and `j` `k` step through the spaces. `g p` narrows the sidebar to the projects you pick. See [Projects and scope](projects.md).

## What a space is

- A space is an entry of its machine's core document `herdr-app`. The Herdr app shows the same spaces. See [Integrations](integrations.md).
- A space exists while it has a tab. It closes with its last tab.
- A space's folder is where its first tab started. Later tabs and splits start where the focused pane is.
- Any number of spaces can be in one folder.
- A space shows the name you gave it. Without one it shows the folder of the git checkout its first terminal is in, else that terminal's folder. The home folder shows as `~`. The Herdr app uses the same rule, so both list the same names.
- The name follows the terminal. `cd` into another repository in the first pane and the space takes that repository's name within half a minute.
- In a git repository the sidebar adds the branch under the name. Outside git the folder is shown there.

## A new space

```
a s
```

`a s` opens a new space at once. It is like the visible one: the same folder, the same machine, the same command and Neovim setting. Nothing is asked, and you are in input mode. With no space open it starts in your home folder.

Use it for a second task in the same folder, or as the start of a space you then `cd` away in: the space takes the name of the repository its first pane is in.

## A new space in another folder

The `New space` form opens a space anywhere on this machine. The command list has it as `Space: add in another folder, with a form`, and `ctrl+c` in the spaces panel (`s r`) opens it too. It has no key of its own: give it one in the key settings if you want.

```
╭ New space ────────────────────────────────────────────────╮
│                                                           │
│ Name                                                      │
│                                                           │
│ Command                                                   │
│                                                           │
│ Path        ~/Projects/we                                 │
│             tab  webapp/  website/                        │
╰──────────────────── tab next · ctrl+s saves · esc cancels ╯
```

| Field | Meaning |
| --- | --- |
| Name | empty takes the folder's |
| Command | program each tab starts with. Empty for a shell |
| Path | folder to start in. Empty is your home folder |

`tab` completes folders on this machine in Path. The row under the field shows the candidates. When a folder is complete, `tab` moves to the next field. Type a letter to look inside the folder.

| Key | Does |
| --- | --- |
| `tab` | completes, or goes to the next field |
| `enter` | next field. Saves on the last one |
| `down` `up` `shift+tab` | next, previous field |
| `ctrl+s` | saves from any field |
| `ctrl+u` `ctrl+w` | clears the field up to the cursor, deletes a word |
| `esc` | cancels |

Every form has these keys.

The space opens with one tab and shows at once. You are in input mode, ready to type.

## A new space on a machine you pick

`Space: add on a machine you pick, in its home folder` in the command list asks for the machine, then opens a space there at once: a shell in the home folder of that machine. No form. Use it for a machine that has no space yet, where `a s` has nothing to copy. With no other machine the space opens on this one.

## A space in a new git worktree

```
a w
```

```
╭ New worktree of webapp ───────────────────────────────────╮
│                                                           │
│ Branch   feat/login                                       │
│                                                           │
│ Base     what a new branch starts from. empty is main     │
╰──────────────────── tab next · ctrl+s saves · esc cancels ╯
```

`a w` makes a git worktree of the repository the visible space is in, and opens it as a new space. The sidebar lists it under the space of its repository:

```
▌  webapp
▌   main
   └ feat-login
       feat/login
```

The space of the worktree is named after its folder, and its second row has the branch.

| Field | Meaning |
| --- | --- |
| Branch | one that exists, here or on `origin`, is checked out. Another name starts a new branch |
| Base | what a new branch starts from. Empty is where the space is. With a Base, a branch that is only on `origin` is not checked out: a new branch of that name starts from the Base |

- The folder is `~/.herdr/worktrees/<repository>/<branch>` on the space's machine. In the folder's name, each run of characters that are not a letter, a digit, `.`, `_` or `-` becomes one `-`, so `feat/login` is `feat-login`. The Herdr app and the Herdr TUI use the same folder, so a worktree made in one is found by the others. `[worktrees] directory` in the [config](config.md) changes it.
- `.env` and `.envrc` of the checkout the space is in are copied when git does not bring them. `[worktrees] copy` lists the files. direnv allows the copied `.envrc` when it allows the one in that checkout. When it does not, the copy is left blocked and the bottom row says `.envrc was copied and not allowed`: read it, then run `direnv allow` in the worktree. Koalaty never allows an `.envrc` that you did not allow yourself.
- The new space takes the command and the Neovim setting of the space it came from, so a space that starts `claude` gives a worktree that starts `claude`.
- A branch that is checked out already has its space shown, or opened when it has none. Koalaty says where it is checked out.
- `a w` needs a space in a git checkout, on a machine that is connected.
- A worktree whose repository has no space of its own is listed like any other space.

Agents do the same with `koalaty worktree`. See [Agents](agents.md).

## Renaming

```
r s
```

`r s` asks for the name of the visible space. An empty name shows the repository or folder again.

## Closing

```
d w
```

Koalaty asks `Close space webapp and end its terminals?`.

| Answer | Result |
| --- | --- |
| `y` or `enter` | the space closes and its terminals end |
| `n`, `q` or `esc` | nothing happens |

The folder stays on disk.

A space also closes by itself with its last tab. A space on an offline machine cannot be closed: koalaty says that its terminals cannot be ended now.

## Closing a space with its worktree

```
d x
```

`d x` closes the visible space and deletes its git worktree with `git worktree remove`. Koalaty asks first and names the folder: `Close space feat-login and delete the worktree /home/me/.herdr/worktrees/webapp/feat-login?`.

| Case | Result |
| --- | --- |
| a worktree with everything committed | git deletes the folder and the space closes |
| a worktree where only the files koalaty copied in are new, such as `.env` | the copies that are still the same as in the main checkout are taken out first, so git deletes the folder. A copy you changed counts as your change |
| a worktree with uncommitted changes | git refuses and every file stays where it was. Koalaty shows git's message after `git kept the worktree:` and leaves the space open |
| the main checkout of a repository | koalaty refuses. `d w` closes the space |
| a folder outside git | koalaty refuses |

Nothing is forced. The branch stays.

## Order

The sidebar lists the spaces of this machine first, then those of each other machine. `Space: move up in the list` and `Space: move down in the list` in the command list move the visible space among the spaces of its machine. Give them keys in the [key settings](keys.md) if you use them often.

## The spaces panel

```
s r
```

```
╭ Spaces ───────────────────────────────────────────────────╮
│ ❯ type to filter                                          │
│                                                           │
│▎1 ● feat-login  feat/login  ·  2 tabs  ·  1 waiting       │
│ 2   backend  main                                         │
│ 3   notes @devbox                                         │
│ 4   webapp  main                                          │
╰ ^c new space ──────────────────────────────────────── 4/4 ╯
```

- There is one row per space, most recently used first. The visible space is last.
- `enter` alone goes to the space before this one. `s r` `enter` flips between two spaces.
- A row shows the name, the machine when it is another one, the branch, the tab count when there is more than one tab, and how many agents wait.
- Type to filter. With nothing typed, the digit of a row goes there.
- `ctrl+c` opens the New space form.
