#!/bin/sh
# Reports a coding agent's state to the terminal it runs in, as OSC 7501
# (Program Status Protocol). herdr-core reads it. Koalaty and the Herdr app
# show it. `koalaty hooks install <harness>` installs this file and wires it
# to the harness's hook events.
#
# Usage: koalaty-status.sh <app> <state> [kind]
#   app    what the agent is called in the report, such as gemini
#   state  idle, working, done, blocked, error or clear, or one of two words
#          that read the event's JSON from stdin:
#            tool    working, or blocked on a question when the tool asks the person
#            notify  by the event's notification_type. Other notifications report nothing
#   kind   with blocked: permission, question or auth
#
# It prints nothing: harnesses read a hook's output.
#
# Outside a core terminal nothing reads the report, so nothing is written.
# KOALATY_STATUS_FILE names a file that gets the report in place of the
# terminal, to try a hook out.
[ -n "${HC_TERMINAL_ID:-}${KOALATY_STATUS_FILE:-}" ] || exit 0
app=${1:?app}
state=${2:?state}
kind=${3:-}

# The value of a string field of the event itself in the JSON on stdin: a
# field of that name inside what a tool was given, or in a string, is not
# the event's, wherever it stands. The text is cut at its quotes, so a piece
# is in turn outside and inside a string, and the braces and brackets of the
# pieces outside say how deep a string is.
field() {
	printf '%s' "$payload" | awk -v want="$1" '
		{ text = text $0 " " }
		END {
			n = split(text, piece, "\"")
			depth = 0
			held = 0
			value = 0
			for (i = 1; i <= n; i += 1) {
				outside = piece[i]
				# The string before this piece is a key of the event when a colon follows it.
				value = 0
				if (held && depth == 1 && outside ~ /^[ \t\r\n]*:[ \t\r\n]*$/) {
					key = string
					value = 1
				}
				depth += gsub(/[{[]/, "", outside)
				depth -= gsub(/[]}]/, "", outside)
				if (i == n) break
				# A quote after an odd count of backslashes is part of the string.
				i += 1
				string = piece[i]
				last = string
				# Only the wanted value is put together again: a long string with many quotes costs nothing.
				wanted = value && key == want
				while (i < n && match(last, /\\+$/) && RLENGTH % 2 == 1) {
					i += 1
					last = piece[i]
					string = wanted ? string "\"" last : ""
				}
				if (wanted) {
					print string
					exit
				}
				held = 1
			}
		}'
}

case $state in
tool)
	payload=$(cat)
	case $(field tool_name) in
	AskUserQuestion | ExitPlanMode | ask_user | ask_user_question | exit_plan_mode) state=blocked kind=question ;;
	*) state=working ;;
	esac
	;;
notify)
	payload=$(cat)
	case $(field notification_type) in
	ToolPermission)
		state=blocked kind=permission
		# Gemini CLI asks its questions through the same prompt. This only tells a
		# question from a permission, so the text is searched as it is.
		case $(printf '%s' "$payload" | tr -d ' \n') in
		*'"type":"ask_user"'* | *'"type":"exit_plan_mode"'*) kind=question ;;
		esac
		;;
	permission_prompt) state=blocked kind=permission ;;
	elicitation_dialog) state=blocked kind=question ;;
	idle_prompt) state=idle ;;
	*) exit 0 ;;
	esac
	;;
esac

case $state in
idle | working | done | error) report="state=$state:app=$app" ;;
blocked) report="state=blocked${kind:+:kind=$kind}:app=$app" ;;
clear) report="state=clear" ;;
*) exit 0 ;;
esac
# Only what the protocol allows in a value. Anything else would end the report early.
case $app$kind in *[!A-Za-z0-9_.+-]*) exit 0 ;; esac

if [ -n "${KOALATY_STATUS_FILE:-}" ]; then
	printf '%s\n' "$report" >>"$KOALATY_STATUS_FILE"
	exit 0
fi

# Most harnesses start a hook without a controlling terminal, so /dev/tty
# fails here. The harness still has one. It is the first process above this
# one that is no shell: harnesses start a hook through `sh -c` or the like.
pid=$(ps -o ppid= -p $$ 2>/dev/null | tr -d ' ')
tries=0
while [ "$tries" -lt 6 ] && [ "${pid:-0}" -gt 1 ]; do
	case $(ps -o comm= -p "$pid" 2>/dev/null | sed 's|.*/||; s/^-//') in
	sh | bash | dash | zsh | ksh | fish | env | timeout | setsid | nohup) ;;
	*) break ;;
	esac
	pid=$(ps -o ppid= -p "$pid" 2>/dev/null | tr -d ' ')
	tries=$((tries + 1))
done
[ "${pid:-0}" -gt 1 ] || exit 0
tty=$(ps -o tty= -p "$pid" 2>/dev/null | tr -d ' ')
case $tty in '' | '?' | '??' | -) exit 0 ;; esac
# A harness that another agent started as a helper has that agent's terminal
# but is not what runs in it. Its status is not the terminal's: only the
# program in the terminal's foreground reports.
set -- $(ps -o pgid= -o tpgid= -p "$pid" 2>/dev/null)
[ -z "${2:-}" ] || [ "$1" = "$2" ] || exit 0
{ printf '\033]7501;%s\033\\' "$report" >"/dev/$tty"; } 2>/dev/null || true
