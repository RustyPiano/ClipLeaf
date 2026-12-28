set -eu
export HOME="$QA/home" XDG_RUNTIME_DIR="$QA/run" DISPLAY=:277 XAUTHORITY="$QA/display.auth" GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
touch "$XAUTHORITY"
xauth -f "$XAUTHORITY" add "$DISPLAY" . "$(mcookie)"
Xvfb "$DISPLAY" -screen 0 1360x850x24 -nolisten tcp -nolisten unix -nolock -auth "$XAUTHORITY" -noreset >"$QA/xserver.log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in {1..50}; do if xdpyinfo >/dev/null 2>&1;then break;fi; sleep 0.1; done
xdpyinfo |head -2
dbus-run-session -- "$@"
