#!/bin/sh
# The stage of the demo: throwaway clones and a core session of their own.
#
#   sh docs/demo/stage.sh up <repository>...    clone them into $STAGE and start the session
#   sh docs/demo/stage.sh run <command>...      run a command in the stage's session
#   sh docs/demo/stage.sh down                  end the session, delete the clones and their worktrees
#
# The clones have no remote, so a demo agent cannot push or deploy. The session
# has a clean environment: your own spaces and variables are not in the gif, and
# IS_DEMO keeps your account out of Claude Code's header.
set -eu
STAGE=${STAGE:-$HOME/Projects/demo}
session=koalaty-stage

run() {
    env -i HOME="$HOME" USER="${USER:-}" PATH="$PATH" SHELL="${SHELL:-/bin/sh}" LANG="${LANG:-C.UTF-8}" \
        TERM=xterm-256color COLORTERM=truecolor XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-}" \
        ${CLAUDE_CONFIG_DIR:+CLAUDE_CONFIG_DIR="$CLAUDE_CONFIG_DIR"} \
        ANTHROPIC_MODEL="${DEMO_MODEL:-sonnet}" IS_DEMO=1 CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=false HC_SESSION=$session "$@"
}

case ${1:-} in
up)
    shift
    for repo in "$@"; do
        clone=$STAGE/$(basename "$repo")
        [ ! -e "$clone" ] || { echo "$clone is there already: run down first" >&2; exit 1; }
        git clone --quiet --no-hardlinks --branch main --single-branch "$repo" "$clone"
        git -C "$clone" remote remove origin
    done
    run hc server start >/dev/null
    ;;
run)
    shift
    run "$@"
    ;;
down)
    run hc server stop >/dev/null 2>&1 || true
    for clone in "$STAGE"/*/; do
        [ -d "$clone/.git" ] || continue
        # Only a clone that `up` made has no remote.
        [ -z "$(git -C "$clone" remote)" ] || { echo "$clone has a remote: left alone" >&2; continue; }
        git -C "$clone" worktree list --porcelain | sed -n 's/^worktree //p' | tail -n +2 | while read -r tree; do
            git -C "$clone" worktree remove --force "$tree"
        done
        rm -rf "$clone"
    done
    rmdir "$STAGE" 2>/dev/null || true
    rm -rf "${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$session"
    ;;
*)
    sed -n '2,11p' "$0"
    exit 1
    ;;
esac
