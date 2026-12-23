#!/bin/sh
# Draws docs/demo/out/demo.gif from the last recording of record.sh.
set -eu
cd "$(dirname "$0")"
python3 keyrow.py out/raw.cast out/keys.json out/demo.cast
# The colours are Catppuccin Mocha: background, foreground, then the 16 of the palette.
agg --quiet ${FONT_DIR:+--font-dir "$FONT_DIR"} \
    --font-family "JetBrainsMono Nerd Font,JetBrainsMonoNL Nerd Font" --font-size 14 --fps-cap 12 \
    --idle-time-limit 30 --last-frame-duration 4 \
    --theme 1e1e2e,cdd6f4,45475a,f38ba8,a6e3a1,f9e2af,89b4fa,f5c2e7,94e2d5,bac2de,585b70,f38ba8,a6e3a1,f9e2af,89b4fa,f5c2e7,94e2d5,a6adc8 \
    out/demo.cast out/demo.gif
echo "wrote docs/demo/out/demo.gif. Watch it, then copy it to docs/demo.gif"
