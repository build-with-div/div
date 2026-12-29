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
  exec python3 -m tools.assistive.read_aloud --reader orca --reader-program /usr/bin/orca \
    --programs out/programs --chrome out/chrome-linux64/chrome --output out/results/orca --only="$ONLY"
fi

export XMODIFIERS=@im=ibus GTK_IM_MODULE=ibus QT_IM_MODULE=ibus
mkdir -p "$HOME/.config/mozc"
cat > "$HOME/.config/mozc/ibus_config.textproto" <<EOF
engines {
  name : "mozc-jp"
  longname : "Mozc"
  layout : "default"
  layout_variant : ""
  layout_option : ""
  rank : 80
}
active_on_launch: True
EOF
gsettings set org.freedesktop.ibus.general preload-engines "['mozc-jp', 'libpinyin']"
ibus-daemon --daemonize --xim --replace
for _ in {1..50}; do
  if ibus list-engine 2>/dev/null | grep -E 'mozc|libpinyin'; then break; fi
  sleep 0.2
done
exec python3 -m tools.assistive.input_methods --languages ja-JP zh-CN
