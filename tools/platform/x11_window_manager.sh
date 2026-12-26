#!/usr/bin/env bash
# Run a command on an X server with a window manager, which gives a window the
# system's focus when it appears. Without one no window ever gets it.
#
#   xvfb-run --auto-servernum tools/platform/x11_window_manager.sh COMMAND...
#
# Needs openbox and xprop (Debian packages openbox and x11-utils). They are
# tools of the test machine; nothing of them is in Div. A server that already
# has a window manager, such as somebody's desktop, is refused.
set -euo pipefail

if [ $# -eq 0 ] || [ -z "${DISPLAY:-}" ]; then
  echo "usage: xvfb-run --auto-servernum $0 COMMAND..." >&2
  exit 2
fi

supporting_window() {
  xprop "$@" _NET_SUPPORTING_WM_CHECK 2>/dev/null \
    | sed -n 's/^_NET_SUPPORTING_WM_CHECK(WINDOW): window id # \(0x[0-9a-f]*\).*$/\1/p'
}

# Print the window of a running window manager. The root window names it and it
# names itself (EWMH 1.5, _NET_SUPPORTING_WM_CHECK), so a property that a dead
# one left behind doesn't count.
window_manager() {
  local window
  window=$(supporting_window -root) || true
  [ -n "$window" ] && [ "$(supporting_window -id "$window")" = "$window" ] && echo "$window"
}

if ! xprop -root >/dev/null; then
  echo "x11_window_manager: xprop cannot read display $DISPLAY" >&2
  exit 2
fi
if window_manager >/dev/null; then
  echo "x11_window_manager: display $DISPLAY has a window manager already" >&2
  exit 2
fi

openbox --sm-disable >&2 &
manager=$!
trap 'kill "$manager" 2>/dev/null || true; wait "$manager" 2>/dev/null || true' EXIT

window=
for _ in $(seq 1 150); do
  window=$(window_manager) && break
  if ! kill -0 "$manager" 2>/dev/null; then
    echo "x11_window_manager: openbox ended before it was ready" >&2
    exit 1
  fi
  sleep 0.1
done
if [ -z "$window" ]; then
  echo "x11_window_manager: openbox was not ready within 15 seconds" >&2
  exit 1
fi
echo "x11_window_manager: openbox manages display $DISPLAY (window $window)" >&2

"$@"
