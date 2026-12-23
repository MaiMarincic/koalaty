# A feature from start to finish

This page follows one task through a day. The task is a login fix that touches two repos, `webapp` and `backend`. Each task gets its own space.

## 1. Open a space for the fix

```
space      the command list. Pick `Space: add in another folder, with a form`
```

Fill the form and save with `ctrl+s`.

| Field | Type |
| --- | --- |
| Name | `login` |
| Command | `claude` |
| Path | `~/Projects/webapp`, with `tab` to complete |

The space opens and shows at once. Its first pane runs the agent, and you are in input mode.

When a space in `webapp` is on screen already, `a s` opens one more in the same folder without the form, with the same command.

To keep the fix apart from `main`, press `a w` in a space of `webapp` and give a branch. The worktree opens as a space under `webapp`. See [Spaces](spaces.md#a-space-in-a-new-git-worktree).

## 2. Start the agent

The Command of the space runs in the first pane of each of its tabs. Give the agent the task and press `enter`. When the agent starts to work, koalaty goes to normal mode.

With an empty Command the pane is a shell. Start the agent yourself, for example `claude`.

The agent has to report its status for this, and for everything below that shows which agent waits. [Integrations](integrations.md) has the setup.

## 3. Set up the rest of the space

```
a l        add a pane to the right, for a shell next to the agent
ctrl+;     back to normal mode
a t        a second tab, for the dev server
ctrl+;     back to normal mode
r t        rename the tab to "server"
```

`a l` and `a t` put you in input mode, ready to type. `ctrl+;` goes back to normal mode.

The pane from `a l` is a shell. The tab from `a t` starts the Command of the space, here `claude`: quit it for a shell. Or let the command list start the server in a tab of its own: `space`, type `npm run dev`, `enter`.

The sidebar and the bottom row now look like this:

```
 󱜿                           3

   webapp
    main
▌  login                    2▫
▌   main                    ●
   backend
    main
```

```
 NORMAL   1 claude ◫2 ●   2 server
```

The dot in the tab is the agent's status.

## 4. Do the same in the second repo

Open the form again and fill it:

| Field | Type |
| --- | --- |
| Name | `login-backend` |
| Command | `claude` |
| Path | `~/Projects/backend` |

Start a second agent there. Two agents now work in two repos.

## 5. Do something else while they work

Go wherever you like. `s r` and a few letters go to any other space. You do not have to watch the agents.

With many spaces open, `g p` narrows the sidebar to the projects of this task. See [Projects and scope](projects.md).

When one needs you, two places show it:

- Its space in the sidebar shows a red `!`.
- The agents list in the sidebar has it under `Needs you`.

An agent that finished shows a green `●` and is under `Done`.

## 6. Answer the agent

```
n          go to the next agent that waits
```

`n` takes you straight to the pane, in whatever space it is. Press `i` and answer it. Then:

```
ctrl+;     back to normal mode, unless enter did that already
h          back to where you were
```

`n` and `h` together are the core loop of working with several agents: jump to the one that needs you, answer, go back.

From input mode the same loop is `ctrl+alt+n` and `ctrl+alt+h`.

`s r` `enter` does the same for spaces: it goes to the space used before this one, and again flips back.

## 7. Review the work

The second row of the space shows lines added and deleted against the last commit.

```
▌  login                    2▫
▌   main +84 -12            ●
```

Open Neovim over the space with `ctrl+'` to read the diff, and hide it again with the same key. Run the tests in the second pane.

To copy an error message out of the agent's output, press `v`, move to the line, press `y`. See [Copying text](copying.md).

## 8. Finish

After the fix is merged:

```
d w        close the space
```

Koalaty asks whether to close the space and end its terminals. Answer `y`. The folder stays on disk. For a space in a git worktree, `d x` asks too, then closes the space and deletes the worktree.

## The whole thing in ten keys

| Key | Step |
| --- | --- |
| `a s` | new space, like the one on screen |
| `i` | type |
| `ctrl+;` | stop typing |
| `a l` `a t` | add a pane, a tab |
| `s r` | another space |
| `n` | agent that waits |
| `h` | back |
| `s r` `enter` | the space before |
| `ctrl+'` | Neovim |
| `d w` | close the space |
