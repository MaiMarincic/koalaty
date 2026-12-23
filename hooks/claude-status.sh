#!/bin/sh
# `koalaty hooks install claude` replaces this script: it installs koalaty-status.sh and wires it up. This
# one stays for settings that already name it. See docs/src/harnesses.md.
#
# Reports Claude Code's state to the terminal it runs in, as OSC 7501
# (Program Status Protocol). herdr-core reads it; koalaty shows it.
# Usage in a Claude Code hook: claude-status.sh <idle|working|done|blocked|error|clear> [kind]
#
# Claude Code starts hooks without a controlling terminal, so /dev/tty fails
# here. The parent process (claude) still has one: write to that device.
# Outside a core terminal nothing reads the report, so nothing is written.
[ -n "${HC_TERMINAL_ID:-}" ] || exit 0
state=${1:?state}
kind=${2:+:kind=$2}
tty=$(ps -o tty= -p "$PPID" 2>/dev/null | tr -d ' ')
case $tty in '' | '?' | '??') exit 0 ;; esac
{ printf '\033]7501;state=%s%s:app=claude-code\033\\' "$state" "$kind" > "/dev/$tty"; } 2>/dev/null || true
