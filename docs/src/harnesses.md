# Coding agent harnesses

Koalaty shows what an agent is doing: working, blocked, done or idle. It learns that from the agent's status report, a terminal escape code called OSC 7501 (Program Status Protocol). herdr-core reads the report from the terminal. Koalaty and the Herdr app show it. Neither guesses from the screen, so a program that reports nothing has no status.

Most harnesses write the report themselves. For those that do not, and for older versions of some that do, koalaty installs a hook.

| Harness | Status comes from | Working | Blocked | Done | Checked |
| --- | --- | --- | --- | --- | --- |
| [Claude Code](#claude-code) | itself since 2.1.295, hook before | yes | permission, question | yes | seen live, hook with its events |
| [Codex CLI](#codex-cli) | itself since 0.163.0 | yes | permission, question, login | yes | its source |
| [opencode](#opencode) | itself since 2.0.29 | yes | permission, question | with a setting | its source |
| [pi](#pi-and-oh-my-pi) | itself | yes | question, login | yes | its source |
| [oh-my-pi](#pi-and-oh-my-pi) | itself | yes | yes | yes | its source |
| [Crush](#crush) | itself | yes | permission, question, login | yes | its source |
| [Amp](#amp) | itself | | | | its binary only |
| [goose](#goose) | itself since 1.56.0, hook before | yes | permission, question. Not with the hook | yes | its source, hook with its events |
| [Qwen Code](#qwen-code) | itself since 0.27.0, hook before | yes | permission, question | yes | its source, hook with its events |
| [GitHub Copilot CLI](#github-copilot-cli) | itself since 1.0.107, hook before | yes | permission, question | yes | its changelog, hook with its events |
| [Gemini CLI](#gemini-cli) | hook | yes | permission, question | yes | hook with its events |
| [Cursor CLI](#cursor-cli) | nothing | | | | |
| [Aider](#aider) | nothing | | | | |

Only Claude Code was run for this page. See [How this was checked](#how-this-was-checked).

A harness that reports by itself and through a hook writes every status twice, and the hook's report has less in it. So koalaty installs no hook for a version that reports by itself.

Claude Code, pi, oh-my-pi and Amp first ask the terminal whether it reads status reports, and stay silent without an answer. herdr-core answers. Inside tmux or screen the question gets no answer, and these agents have no status there.

## The hooks command

```sh
koalaty hooks                      # every harness: how it reports, whether it is here, whether the hook is in
koalaty hooks install gemini       # install the hook
koalaty hooks install gemini --dry-run   # say what would change
koalaty hooks install gemini --print     # the same, and print the files as they would be
koalaty hooks uninstall gemini     # take it out again
koalaty hooks script               # install only the script and print its path
```

`koalaty hooks` prints a table, and JSON when piped or with `--json`.

```
HARNESS    NAME                 REPORTS        DETECTED  INSTALLED   NOTE
claude     Claude Code          itself, hook   yes       no          Reports itself since 2.1.295. The hook is for older versions.
codex      Codex CLI            itself         no        -           Reports itself since 0.163.0.
gemini     Gemini CLI           hook           yes       yes
```

- `DETECTED` is yes when the harness's program is on the path or its config folder is there.
- `INSTALLED` is `yes` or `no`. It is `outdated` when a hook of another koalaty is in: install again to repair it. It is `not needed` when the hook is in and the harness reports by itself by now: uninstall it. A harness that takes no hook has `-`.

What install does:

- It writes the status script to `~/.local/share/koalaty/hooks/koalaty-status.sh`, or under `$XDG_DATA_HOME/koalaty`. The script is in the binary, so no checkout is needed.
- It adds the script to the harness's hook settings. Only the value of `hooks` in the settings file is written anew. Every other byte of the file stays: its layout, its numbers, its strings. Other hooks under the same events stay in front of koalaty's.
- It keeps the settings file it replaces beside it, as `settings.json.koalaty.<date>-<time>.bak`. A copy is never written over.
- A second install changes nothing. An install after an update replaces koalaty's entries and adds none twice.
- A harness that reports by itself gets no hook. `--force` installs it anyway. `--dry-run` and `--print` still show what it would be.
- A settings file that is no plain JSON, for example one with comments, is left alone. Koalaty says so. Add the hooks by hand then: `koalaty hooks install <harness> --print` shows them and changes nothing.
- A settings file that is read-only is left alone. One that is a link stays a link: koalaty writes the file it points to. A link to a file in a folder that is not there is refused.
- A new file is as open as your umask lets new files be. A file that was there keeps its mode.
- If the settings have hooks that run a status script koalaty did not install, such as the `claude-status.sh` of before, install says so. They report as well. Take them out by hand.

Uninstall takes out the entries that run koalaty's script, and nothing else. The script stays for the other harnesses.

Restart the harness after an install.

The script is the same for every harness. It prints nothing, since harnesses read what a hook prints. It writes the report to the terminal of the harness, because most harnesses start a hook without a terminal of its own. Outside a herdr-core terminal it does nothing.

Only the program in the terminal's foreground reports. An agent that another agent starts as a helper, such as `claude -p` from a tool call, has the same terminal but is not what you look at, so its hooks report nothing.

## Claude Code

Claude Code 2.1.295 and later reports its status itself, as `claude-code`. Nothing to set up. `koalaty hooks install claude` refuses there, because the hook would report over Claude Code's own, fuller reports. If the hook is still in from before, `koalaty hooks` says `not needed`: take it out with `koalaty hooks uninstall claude`.

For an older Claude Code:

```sh
koalaty hooks install claude
```

It merges into `settings.json` in `$CLAUDE_CONFIG_DIR`, else `~/.claude`.

| Event | Reports |
| --- | --- |
| `SessionStart` | idle |
| `UserPromptSubmit`, `PostToolUse` | working |
| `PreToolUse` | working, or blocked on a question for `AskUserQuestion` and `ExitPlanMode` |
| `Notification` `permission_prompt` | blocked on a permission |
| `Notification` `elicitation_dialog` | blocked on a question |
| `Notification` `idle_prompt` | idle |
| `Stop` | done |
| `SessionEnd` | clears the status |

Limits of the hook:

- Claude Code sends the permission notification after the prompt has waited a few seconds. The pane says working until then.
- A turn you stop with `esc` runs no hook. The pane says working until the next prompt.

If you wired `hooks/claude-status.sh` by hand before, it keeps working. Take those entries out of your settings when you move to a Claude Code that reports itself, or to `koalaty hooks install claude`. Koalaty does not remove them, and with both in, two hooks report for one event.

## Codex CLI

Codex 0.163.0 and later reports its status itself, as `codex`: idle, working, blocked on a permission, a question or a login, done and error. Nothing to install. Koalaty has no hook for older versions.

herdr-core's notes say to start Codex with `--no-daemon`. The Herdr app starts it that way.

## opencode

opencode 2.0.29 and later reports its status itself, as `opencode`: working, and blocked on a permission or a question.

It reports `done` and `error` only with this in its `cli.json`:

```json
{ "experimental": { "terminal-results": true } }
```

Without it a finished turn is reported as idle. Koalaty still tells done from idle once someone has looked at the pane, because it goes by the terminal's turn counter then.

Older versions, opencode 1.x among them, report nothing, and koalaty ships no plugin for them.

## pi and oh-my-pi

pi reports its status itself, as `pi`, since its October 2026 releases. It asks the terminal first, as said above. `PI_PROGRAM_STATUS=1` makes it report without asking.

pi has no permission prompts of its own. It is blocked when an extension asks something, or at a login.

oh-my-pi reports as `omp`. Its setting `terminal.programStatus` turns the reports off. It does not ask the terminal when it thinks it runs inside a multiplexer. Whether it takes a herdr-core terminal for one was not checked.

## Crush

Crush reports its status itself, as `crush`: working, blocked on a permission, a question or a login, done and error. Nothing to install.

## Amp

Amp's program has the code for OSC 7501 reports, and for asking the terminal first. Amp is closed source and was not run for this page, so the name it reports under and what it reports are not confirmed. Koalaty shows an agent under whatever name it reports, with Amp's icon for `amp`.

## goose

goose 1.56.0 and later reports its status itself, as `goose`: working, blocked on a permission or a question, and done. Nothing to set up. `GOOSE_CLI_PROGRAM_STATUS` in goose's config turns the reports off.

For an older goose:

```sh
koalaty hooks install goose
```

goose takes hooks from plugins. Koalaty writes a plugin of its own to `~/.agents/plugins/koalaty-status`, or under `$GOOSE_PATH_ROOT`.

| Event | Reports |
| --- | --- |
| `SessionStart` | idle |
| `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure` | working |
| `Stop` | done |
| `SessionEnd` | clears the status |

Limits of the hook:

- goose's hooks have no event for a permission prompt. The pane says working while goose waits for an approval.
- If goose does not load the plugin, look at the plugin settings in its config.

## Qwen Code

Qwen Code 0.27.0 and later reports its status itself, as `qwen-code`. Nothing to set up.

For an older Qwen Code:

```sh
koalaty hooks install qwen
```

It merges into `settings.json` in `$QWEN_HOME`, else `~/.qwen`. The hook reports as `qwen-code` too.

| Event | Reports |
| --- | --- |
| `SessionStart` | idle |
| `UserPromptSubmit`, `PostToolUse`, `PostToolUseFailure` | working |
| `PreToolUse` | working, or blocked on a question when the tool asks you |
| `PermissionRequest`, `Notification` `permission_prompt` | blocked on a permission |
| `Stop` | done |
| `StopFailure` | error, shown as blocked |
| `Notification` `idle_prompt` | idle |
| `SessionEnd` | clears the status |

The Herdr app has no entry for `qwen-code`. Both clients show it under that word, with the icon of a plain agent.

## GitHub Copilot CLI

Copilot CLI's changelog says that it reports its program status to terminals that read it since 1.0.107. Copilot CLI is closed source and was not run for this page, so the name it reports under is not confirmed. Koalaty installs no hook from that version on.

For an older Copilot CLI:

```sh
koalaty hooks install copilot
```

It writes one file of its own, `~/.copilot/hooks/koalaty.json`, or under `$COPILOT_HOME`. Your settings are not touched. The hook reports as `copilot`.

| Event | Reports |
| --- | --- |
| `sessionStart` | idle |
| `userPromptSubmitted`, `postToolUse`, `postToolUseFailure` | working |
| `notification` `permission_prompt` | blocked on a permission |
| `notification` `elicitation_dialog` | blocked on a question |
| `agentStop` | done |
| `sessionEnd` | clears the status |

Limits of the hook:

- The `notification` event needs Copilot CLI 1.0.18 or later. Before that the pane never says blocked.

## Gemini CLI

```sh
koalaty hooks install gemini
```

It merges into `~/.gemini/settings.json`. With `GEMINI_CLI_HOME` set, the folder is `$GEMINI_CLI_HOME/.gemini`. It reports as `gemini`.

| Event | Reports |
| --- | --- |
| `SessionStart` | idle |
| `BeforeAgent`, `BeforeTool`, `AfterTool` | working |
| `Notification` `ToolPermission` | blocked on a permission, or on a question for `ask_user` and plan approval |
| `AfterAgent` | done |
| `SessionEnd` | clears the status |

Limits:

- Gemini CLI reads its settings as JSON with comments. Koalaty reads plain JSON only: a settings file with comments is left alone, and koalaty says so. Add the hooks by hand then, from `koalaty hooks install gemini --print`.
- Hooks must be on in Gemini CLI. They are by default in current versions.
- Gemini CLI does not wait for the `SessionEnd` hook. herdr-core clears the status anyway when the program ends.

## Cursor CLI

No status. The hooks Cursor documents have no event for waiting on you, so a hook could say working and done at most. Cursor's hook pages now lead to another product's documentation, which leaves open what its command line runs. Koalaty knows the names `cursor`, `agent` and `cursor-agent` and gives them Cursor's icon, should it report one day.

## Aider

No status. Aider can run a command when it waits for you, and nothing when it starts to work. A pane that only ever says done tells nothing.

## Other harnesses

Kimi Code, Mistral Vibe, Factory Droid, Kiro CLI, Junie and Grok Build have hooks that could report a status. Koalaty installs none for them yet. You can wire the script yourself:

```sh
koalaty hooks script    # installs the script and prints its path, also when piped: script=$(koalaty hooks script)
```

Give the harness these commands for its events. `<app>` is a short name for the harness, of letters, digits and `_ . + -`.

```sh
koalaty-status.sh <app> working
koalaty-status.sh <app> blocked permission    # or question, or auth
koalaty-status.sh <app> done
koalaty-status.sh <app> idle
koalaty-status.sh <app> error                 # shown as needing you
koalaty-status.sh <app> clear                 # at the end of the session
```

To try a hook out without a terminal, set `KOALATY_STATUS_FILE` to a file. The script then appends its report to that file.

Two more words read the event's JSON from stdin. `tool` reports working, or blocked on a question when `tool_name` is a question to you. `notify` reports by `notification_type`. Only the event's own field counts, not one of that name inside what the tool was given.

Any program can also write the report itself:

```sh
printf '\033]7501;state=working:app=my-tool\033\\'
```

## Names and icons

An agent goes by the same name in koalaty and in the Herdr app. Koalaty has the app's table of agents: a report from `claude-code` shows as `Claude Code`, one from `github-copilot` as `Copilot`, one from `cursor-agent` as `Cursor`, one from `omp` as `oh-my-pi`. An agent the table does not have shows under the word it reported.

- The sidebar, the agents panel and what `y y` copies show that name. A pane's frame shows it too, while the agent reports a status.
- A terminal you gave a name keeps it. The name is never read as a program's.
- Claude, Codex, Gemini, Copilot, Cursor, opencode, pi, Amp and Crush have an icon. Every other agent has a robot. The icons need a recent Nerd Font.
- `agent = "..."` on an action in the config matches as before: `agent = "claude"` and `agent = "claude-code"` both fire in a Claude Code pane. It also matches by the other names of an agent. `agent = "cursor"` fires in a pane that runs `cursor-agent`, and `agent = "gemini"` in a pane where Gemini CLI runs as `node`, once it has reported.
- In input mode, `enter` leaves input mode when the agent starts to work. That goes by the status alone, so it works for every harness that reports `working`.

## With the Herdr app and the old herdr

herdr-core and the Herdr app install no hooks. They read the same reports, so a hook koalaty installs also gives the app its status, under the same name.

The older `herdr` terminal UI has integrations of its own, files called `herdr-agent-state`. They talk to that program over a socket and write no status report. Koalaty leaves their entries in your settings as they are, and the two do not meet.

## The skill for agents

`koalaty --skill` prints a skill that teaches an agent to open tabs, make worktrees, talk to other panes and change the settings.

```sh
koalaty --skill           # a SKILL.md file
koalaty --skill agents    # a section for AGENTS.md, GEMINI.md or a rules file
koalaty --skill spin-off  # the second skill, also with agents after it
```

- The `SKILL.md` file is in the Agent Skills format. Put it in the skills folder of your harness, for example `~/.claude/skills/koalaty/SKILL.md`.
- For a harness that reads `AGENTS.md`, append the section to that file: `koalaty --skill agents >> AGENTS.md`. The section says first when it applies, because such a file is always read.

The second skill is `spin-off`, in [`skill/spin-off`](https://github.com/MaiMarincic/koalaty/tree/main/skill/spin-off). With it, "spin this off" makes your agent start another one in a new tab or worktree, with a prompt that has what it needs to know. Put it next to the first one, for example in `~/.claude/skills/spin-off/SKILL.md`.

## How this was checked

Only Claude Code was run on the machine this was written on.

- Claude Code 2.1.352 was seen to report by itself in a herdr-core terminal.
- The hooks for Claude Code, Gemini CLI, Copilot CLI, goose and Qwen Code were installed into an empty home folder. Each hook command was then run as the settings name it, without a terminal, with the event's JSON from the harness's documentation on stdin. The status was read back from herdr-core after every event.
- Names, icons, pane frames and `enter` leaving input mode were checked in koalaty with a script that reports under each harness's name.
- The version checks were run against Gemini CLI 0.74.1 and Qwen Code 0.30.6 as installed from npm. Neither was started.
- What Codex, opencode, pi, oh-my-pi, Crush, goose and Qwen Code report is from their source code. Copilot CLI's is from its changelog, Amp's from the text in its program.
- No hook was run by its real harness. Where a harness differs from its documentation, the hook may report less than this page says.
