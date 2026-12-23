---
name: spin-off
description: "Move a topic to an independent agent in koalaty, in a new tab, a new git worktree or on another machine, and hand over what it needs to know. Use when the user asks to spin off work, move a topic to another agent, or check or follow up on an earlier spin-off."
---

# Spin off

Start an agent that takes over a topic and that the user talks to directly. It is independent: it does not end with you and does not report to you. You write the handoff, check that it arrived, and go on with your own work.

For a helper whose result you need yourself, do not spin off. Start a child with `hc run --bg`.

## Check

```sh
test -n "${KOALATY_SPACE:-}" && test -n "${HC_TERMINAL_ID:-}" && koalaty spaces
```

If this fails, say what is missing and stop. `koalaty spaces` lists every space as JSON, yours with `"here": true`.

The request to spin off covers making the tab or worktree and starting the agent. Do not ask again.

## Pick the place

A place the user names wins. Otherwise:

| The work | Place |
| --- | --- |
| goes on in this checkout, or needs its uncommitted changes | a tab in your space |
| changes the repository while you or others keep editing it | a new worktree |
| belongs to another project or machine | a tab in its space, a new space when it has none, or a worktree from it |

- **A tab in the same checkout** shares its files and the git index. Say in the handoff which files belong to whom, and do not edit the other agent's files afterwards.
- **A worktree** starts from a commit. Uncommitted changes stay behind. See [Take uncommitted changes along](#take-uncommitted-changes-along).
- **Another machine** has only what is in its own checkout. `hc machine ls` lists the machines you can reach from here. Unpushed commits do not travel: ask before you push for this. The agent has to be installed there.

## Write the handoff

The new agent knows nothing of this conversation. Write the prompt as a task, starting with the work itself:

- the task, and what is true when it is done
- what you found, what was decided and why, what was ruled out
- constraints the user gave
- what is done already, and the next step
- open questions
- files to read, as paths that exist in the new place
- branch and base, and whether the checkout is shared

Leave out the story of this conversation, and anything the agent reads by itself, such as `AGENTS.md` or `CLAUDE.md`. End with: "Continue this task and its follow-up discussion here." Do not mention spinning off, or the agent may do it again.

## Start it

Use the kind of agent the user asks for, else your own kind. Pass on a model the user asked for. Never add flags that skip permissions.

Write the handoff to a file with a quoted heredoc, so the shell changes nothing in it. Do this and the start in one shell call:

```sh
handoff=$(mktemp)
cat > "$handoff" <<'HANDOFF'
Fix the crash when the config file is empty.
...
HANDOFF

# one of these
koalaty tab --name fix-config -- claude "$(cat "$handoff")"
koalaty tab --space <id> --name fix-config -- claude "$(cat "$handoff")"
koalaty space Projects/webapp --on devbox --name fix-config -- claude "$(cat "$handoff")"
koalaty worktree fix/empty-config --base origin/main --name fix-config -- claude "$(cat "$handoff")"
```

- `claude` and `codex` take the first prompt as an argument. For another agent look in its `--help` for the option that starts an interactive session with a prompt. If it has none, start it bare, wait until `hc read` shows its prompt, then use `hc send`.
- `--name` is the tab's name and the handle for `hc`: 1-32 of `a-z 0-9 - _ .`, not used by a live terminal.
- Without `--base` a new branch starts from the commit your checkout is on. Fetch before you name a branch of `origin`.
- `--space <id>` makes the worktree from that space's repository, on its machine.
- `koalaty space` opens a new space each time. Use it when `koalaty spaces` shows none for that folder. `--on` is for another machine, where the folder is read from the home folder there: write it without `~`. Leave `--on` out for this machine.
- If `koalaty worktree` fails after it made the worktree, for example because the name is taken, run it again with the cause fixed. It finds the worktree and opens it.
- `created` false means the branch was checked out already, and the agent now shares that checkout.
- The user's visible tab does not change.

For a worktree of a repository that has no space, run the command from its folder: `cd <folder> && koalaty worktree ...`. On another machine open a space in the repository first, then use its id with `--space`.

### Take uncommitted changes along

Only when the task needs them, and only the files it needs. Make the worktree without a command, copy, then start the agent in it:

```sh
koalaty worktree fix/empty-config                       # note space, path and terminal
git diff --binary HEAD -- <files> | git -C <path> apply
koalaty tab --space <space> --name fix-config -- claude "$(cat "$handoff")"
hc kill <terminal>                                      # the empty shell of the first tab
```

This starts from your current commit, so the changes fit. Copy untracked files with `cp`. Your own checkout stays as it is: no stash, reset or branch switch.

## Check that it arrived

A started terminal is not a started task.

```sh
hc wait fix-config --timeout 15    # comes back early when it stops or needs someone
hc get fix-config                  # status.state
hc read fix-config
```

| You see | Do |
| --- | --- |
| `working`, or an answer to the handoff | done |
| `blocked` | an agent in a new folder often asks whether to trust it. Do not answer. Tell the user what it asks |
| an empty prompt | the handoff did not arrive. Send it with `hc send` |
| an error, or no terminal | say what happened |

Read before you send anything a second time. On another machine use the printed `terminal`, or `<machine>/<name>`.

Then tell the user, in a few lines: the name, the space, the branch and folder if they are new, whether the checkout is shared, and whether the agent works or waits. In koalaty `s h` lists the agents, and `n` goes to the next one that waits.

Do not watch it, merge its work or clean up after it unless the user asks.

## Follow up

`koalaty agents` lists every agent with its status, space and tab, for when you do not know the name. Names are used again after a terminal ends. Check with `hc get` that it is still the same agent and folder.

```sh
hc get fix-config
hc read fix-config --lines 120
hc send --if idle fix-config "Also cover a config with only comments."
```

- To see how it goes, only read. Send when the user asks for it.
- `--if idle` does not type while it works. Do not interrupt it unless the user asks.
- `hc send` refuses while the agent is blocked, because the text would answer its question. Never use `--force` for that. Tell the user.
- A finished turn is not a finished task. Read what it says before you call it done.
- The topic stays with that agent. Do not start doing its work here.
