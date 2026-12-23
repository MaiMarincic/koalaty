# agent-notify

Shows `2 waiting` in the top row while agents are blocked or done, and posts a desktop notification when an agent blocks or finishes.

It starts with koalaty, because it listens for the `agent.status` event.

The notification uses `notify-send` on Linux and `osascript` on macOS. Without either, only the count shows.

It needs `python3`. Install: copy this folder to `~/.config/koalaty/plugins/agent-notify`, then pick `Plugins: status` in the command list and allow it.
