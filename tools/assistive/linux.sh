#!/usr/bin/env bash
# A fresh desktop for each driver. Share DISPLAY with D-Bus activated services.
set -euo pipefail
[ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || exit 2
if [ "$1" != session ]; then
  export XDG_RUNTIME_DIR
  XDG_RUNTIME_DIR=$(mktemp -d)
  export LANG=C.UTF-8 LC_ALL=C.UTF-8 GDK_BACKEND=x11 WINIT_UNIX_BACKEND=x11
  if [ "$1" = orca ]; then
    # Ubuntu restricts user namespaces. Permit Chrome's sandbox for this executable.
    sudo apparmor_parser -r <<EOF
abi <abi/4.0>,
include <tunables/global>
profile div-chrome "$PWD/out/chrome-linux64/chrome" flags=(unconfined) {
  userns,
}
EOF
  fi
  exec xvfb-run -a -s "-screen 0 1440x1080x24" dbus-run-session -- \
    bash tools/platform/x11_window_manager.sh bash "$0" session "$1"
fi

if [ "$2" = orca ]; then
  gsettings set org.gnome.desktop.interface toolkit-accessibility true
  for property in IsEnabled ScreenReaderEnabled; do
    gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
      --method org.freedesktop.DBus.Properties.Set org.a11y.Status "$property" '<true>'
  done
  gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
    --method org.a11y.Bus.GetAddress
  ready="$XDG_RUNTIME_DIR/observer"
  python3 -m tools.assistive.atspi_events "$ready" >out/results/atspi-events.jsonl &
  observer=$!
  trap 'kill "$observer" 2>/dev/null || true' EXIT
  for _ in {1..40}; do
    [ -e "$ready" ] && break
    sleep 0.1
  done
  [ -e "$ready" ] || echo "::warning::AT-SPI observer unavailable"
  python3 -m tools.assistive.read_aloud --reader orca --reader-program /usr/bin/orca \
    --programs out/programs --chrome out/chrome-linux64/chrome --output out/results/orca --only="$ONLY"
  exit 0
fi

export XMODIFIERS=@im=ibus GTK_IM_MODULE=ibus QT_IM_MODULE=ibus
unset IBUS_ADDRESS
export DIV_TRACE_IME=1
install -Dm644 tools/assistive/ibus_config.textproto "$HOME/.config/mozc/ibus_config.textproto"
engines="['xkb:us::eng', 'mozc-jp', 'libpinyin']"
gsettings set org.freedesktop.ibus.general preload-engines "$engines"
gsettings set org.freedesktop.ibus.general engines-order "$engines"
if gsettings list-keys org.freedesktop.ibus.general | grep -x use-global-engine; then
  gsettings set org.freedesktop.ibus.general use-global-engine true
fi
gsettings set org.freedesktop.ibus.general.hotkey triggers "['<Control>space']"
dbus-update-activation-environment DISPLAY XAUTHORITY XDG_RUNTIME_DIR XMODIFIERS GTK_IM_MODULE QT_IM_MODULE
gsettings list-recursively org.freedesktop.ibus.general
ibus-daemon --xim --replace --verbose > >(tee out/results/ibus-daemon.txt) 2>&1 &
daemon=$!
trap 'kill "$daemon" 2>/dev/null || true' EXIT
for _ in {1..50}; do
  if ibus list-engine >out/results/ibus-engines.txt && grep -q mozc-jp out/results/ibus-engines.txt && grep -q libpinyin out/results/ibus-engines.txt; then
    cat out/results/ibus-engines.txt
    if ! timeout 35s python3 -u -m tools.assistive.portal_probe 2>&1 | tee out/results/ibus-portal.txt; then
      echo "::warning::IBus portal probe failed. Continue to record the actual fallback."
    fi
    python3 -u -m tools.assistive.input_methods --languages ja-JP zh-CN 2>&1 | tee out/results/ibus-trials.txt
    exit 0
  fi
  sleep 0.2
done
cat out/results/ibus-engines.txt
echo "IBus did not list both engines, continuing with diagnostics" >&2
python3 -u -m tools.assistive.input_methods --languages ja-JP zh-CN 2>&1 | tee out/results/ibus-trials.txt
exit 1
