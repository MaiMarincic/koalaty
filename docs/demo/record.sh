#!/bin/sh
# Records docs/demo.gif: plays docs/demo/demo.story into koalaty and draws the pressed keys under it.
#
#   OTHER=~/Projects/<a second repository> sh docs/demo/record.sh
#
# It records the koalaty on PATH with a real Claude Code, on a stage of its own
# (stage.sh): throwaway clones of this repository and of OTHER, in a core
# session apart from yours. The stage is gone after, unless KEEP=1. Agents
# answer differently each time, so watch the gif before you publish it.
#
# Needs asciinema, agg, hc, claude, python3 and a Nerd Font. FONT_DIR names a
# folder with the font when it is not installed.
#
# asciinema runs in a terminal of a third core session (koalaty-rec), so the
# recording is not in a space. drive.py types into it and logs each key,
# keyrow.py adds the key row and the slides and cuts what the story hides, agg
# draws the gif.
set -eu
cd "$(dirname "$0")/../.."
repo=$PWD
stage=$repo/docs/demo/stage.sh
for tool in asciinema agg hc claude python3 koalaty; do
    command -v "$tool" >/dev/null 2>&1 || { echo "$tool is not on PATH" >&2; exit 1; }
done
[ -n "${OTHER:-}" ] || { echo "set OTHER to a second repository, such as ~/Projects/website" >&2; exit 1; }

# The story's names. This may be a worktree: the project is the repository it belongs to.
project=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
export STAGE=${STAGE:-$HOME/Projects/demo}
export PROJECT_NAME=${project##*/} OTHER_NAME=${OTHER##*/}
export STAGE_SHOWN=$(printf '%s\n' "$STAGE" | sed "s|^$HOME|~|")
export KOALATY_SESSION=koalaty-stage

out=$repo/docs/demo/out
mkdir -p "$out"
sh "$stage" down
sh "$stage" up "$project" "$OTHER"
[ -n "${KEEP:-}" ] || trap 'sh "$stage" down' EXIT

rec() { env -u HC_SOCKET -u HC_TERMINAL_SOCKET HC_SESSION=koalaty-rec "$@"; }
rec hc kill rec >/dev/null 2>&1 || true
rec hc run --bg --name rec --cwd "$HOME" -- asciinema rec --overwrite --output-format asciicast-v2 \
    --capture-input --window-size 140x38 -c "sh $stage run koalaty" "$out/raw.cast" >/dev/null
status=0
rec python3 docs/demo/drive.py rec docs/demo/demo.story "$out/keys.json" || status=$?
sleep 1
rec hc kill rec >/dev/null 2>&1 || true
rec hc server stop >/dev/null 2>&1 || true
[ "$status" = 0 ] || { echo "the story stopped: no gif. $out/raw.cast has what was recorded" >&2; exit "$status"; }
sh docs/demo/render.sh
