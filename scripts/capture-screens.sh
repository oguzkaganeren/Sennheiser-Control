#!/usr/bin/env bash
# Captures one screenshot per tab using KDE Spectacle (active window mode).
# Usage: scripts/capture-screens.sh [tab ...]   (default: all tabs)
set -u
cd "$(dirname "$0")/.."
BIN=target/debug/sennheiser-control
mkdir -p screens
TABS=("$@")
[ ${#TABS[@]} -eq 0 ] && TABS=(overview noise eq controls connections)
for tab in "${TABS[@]}"; do
  SENNHEISER_CONTROL_TAB=$tab "$BIN" >/dev/null 2>&1 &
  pid=$!
  sleep 4
  spectacle --background --nonotify --activewindow --delay 300 --output "screens/$tab.png"
  sleep 1
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
  echo "captured screens/$tab.png"
done
