#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
parent=${WAYLAND_DISPLAY:?start from a Wayland desktop}
if [[ "$parent" != /* ]]; then
    parent="${XDG_RUNTIME_DIR:?no parent Wayland runtime directory}/$parent"
fi
[[ -S "$parent" ]] || { echo "Missing parent Wayland socket: $parent" >&2; exit 1; }

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$root/target"}
python3 tools/cargo-scene-backdrop.py build --locked --release --example live_validation
run=$(mktemp -d "${TMPDIR:-/tmp}/gpui-de-wayland.XXXXXXXX")
mkdir -m 700 "$run/"{runtime,config,cache,data}
cp examples/gradient.wgsl "$run/edit.wgsl"
printf 'Edit %s/edit.wgsl to exercise live reload. Logs: %s\n' "$run" "$run"

export XDG_RUNTIME_DIR="$run/runtime" XDG_CONFIG_HOME="$run/config"
export XDG_CACHE_HOME="$run/cache" XDG_DATA_HOME="$run/data"
unset DISPLAY WAYLAND_SOCKET
export WAYLAND_DISPLAY=gpui-de-test
dbus-run-session -- bash -c '
    set -euo pipefail
    kwin_wayland --socket "$WAYLAND_DISPLAY" --wayland-display "$1" \
        --width 1200 --height 900 --no-lockscreen --no-global-shortcuts \
        --no-kactivities > "$2/kwin.log" 2>&1 &
    kwin=$!
    trap '\''kill "$kwin" 2>/dev/null || true; wait "$kwin" 2>/dev/null || true'\'' EXIT
    for attempt in {1..100}; do
        if [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
            "$3" "$2/edit.wgsl" 2>&1 | tee "$2/live.log"
            exit
        fi
        kill -0 "$kwin" 2>/dev/null || break
        sleep 0.05
    done
    cat "$2/kwin.log" >&2
    exit 1
' bash "$parent" "$run" "$CARGO_TARGET_DIR/release/examples/live_validation"
