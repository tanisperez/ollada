#!/usr/bin/env bash
# Regenerates the screenshots of the website into site/img/, light and dark:
#
#   site/screenshots/capture.sh [SHOT...]      (make screenshots takes them all)
#
# The release binary runs in a headless sway of its own, inside bubblewrap with a made-up home and
# the sample landscapes of photos/ as its pictures: nothing shows on the desktop, no real folder can
# appear, and the trash, the clipboard and the settings of the user are never touched.
# Needs sway, wtype, grim, jq, bwrap, ImageMagick, and the pointer of the UI tests
# (~/.local/share/wl-test/wl-input, section 17 of the shared rules) or WL_INPUT=<its path>.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
bin=${OLLADA_BIN:-$root/target/release/ollada}
here=$root/site/screenshots
out=$root/site/img
work=$root/target/screenshots
pointer=${WL_INPUT:-$HOME/.local/share/wl-test/wl-input/target/release/wl-input}
# Logical size of the window and its place. At this scale the images are 1800 x 1125.
width=1200 height=750 scale=1.5 left=100 top=75
all=(hero browse zoom crop info full settings)

die() { echo "capture.sh: $*" >&2; exit 1; }
for tool in sway swaymsg wtype grim jq bwrap magick; do
    command -v "$tool" >/dev/null || die "$tool not found"
done
[[ -x $bin ]] || die "no release binary, run make release first"
[[ -x $pointer ]] || die "no virtual pointer at $pointer"

mkdir -p "$work" "$out"
runtime=$(mktemp -d)
chmod 700 "$runtime"
sway_pid='' app_pid='' pointer_pid=''
cleanup() {
    for pid in $app_pid $pointer_pid $sway_pid; do kill "$pid" 2>/dev/null || true; done
    rm -rf "$runtime"
}
trap cleanup EXIT

# The compositor.
cat >"$work/sway.conf" <<CONF
output HEADLESS-1 resolution 2100x1350 position 0 0 scale $scale
default_border none
default_floating_border none
focus_follows_mouse no
for_window [all] floating enable
CONF
export XDG_RUNTIME_DIR=$runtime
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK DBUS_SESSION_BUS_ADDRESS
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 sway -c "$work/sway.conf" >"$work/sway.log" 2>&1 &
sway_pid=$!
for _ in $(seq 50); do
    sleep 0.1
    SWAYSOCK=$(find "$runtime" -name 'sway-ipc.*.sock' | head -n 1)
    WAYLAND_DISPLAY=$(find "$runtime" -name 'wayland-?' -printf '%f\n' | head -n 1)
    [[ -z $SWAYSOCK || -z $WAYLAND_DISPLAY ]] || break
done
[[ -n $SWAYSOCK && -n $WAYLAND_DISPLAY ]] || die "sway did not start, see $work/sway.log"
export SWAYSOCK WAYLAND_DISPLAY

mkfifo "$runtime/pointer"
"$pointer" <"$runtime/pointer" >"$work/pointer.log" 2>&1 &
pointer_pid=$!
exec 3>"$runtime/pointer"

# point X Y: moves the pointer to a place of the window. wl-input counts a screen of 1600 x 1000.
point() {
    echo "move $((($1 + left) * 1600 / 1400)) $((($2 + top) * 1000 / 900))" >&3
    sleep 0.15
}
press() { echo "$1" >&3; sleep 0.15; }

# keys ARGS: wtype, with a Shift first so the client takes its keymap before the keys that matter.
keys() { wtype -k Shift_L -s 120 "$@"; sleep 0.4; }

# launch THEME PATH: a fresh home and the app on that path of its pictures.
launch() {
    local theme=$1 path=$2 home=$work/run
    swaymsg -q "output HEADLESS-1 resolution 2100x1350"
    rm -rf "$home"
    mkdir -p "$home/.config/ollada" "$home/Pictures/North 2026/"{Drone,Phone}
    cp -a "$here/photos/." "$home/Pictures/North 2026/"
    cp "$here/photos/"{Cliffs,Cove,Dunes}.jpg "$home/Pictures/North 2026/Drone/"
    cp "$here/photos/"{Trail,Sunrise}.jpg "$home/Pictures/North 2026/Phone/"
    cat >"$home/.config/ollada/settings.toml" <<TOML
language = "en"
theme = "$theme"
rounded_corners = false
check_updates = false
grid_size = ${GRID:-250}
TOML
    bwrap --ro-bind / / --dev-bind /dev /dev --proc /proc --tmpfs /tmp --tmpfs /home --tmpfs /run \
        --bind "$home" /home/alex --ro-bind "$bin" /tmp/ollada \
        --bind "$runtime" /tmp/runtime --unshare-pid --die-with-parent --chdir /home/alex \
        --clearenv --setenv HOME /home/alex --setenv PATH /usr/bin --setenv LANG en_US.UTF-8 \
        --setenv XDG_RUNTIME_DIR /tmp/runtime --setenv WAYLAND_DISPLAY "$WAYLAND_DISPLAY" \
        --setenv OLLADA_OPEN "${OPEN:-}" \
        /tmp/ollada "/home/alex/Pictures/North 2026/$path" >"$work/app.log" 2>&1 &
    app_pid=$!
    local _
    for _ in $(seq 60); do
        sleep 0.25
        [[ -z $(rect) ]] || break
    done
    [[ -n $(rect) ]] || die "the window did not open, see $work/app.log"
    # The window may still be opening and miss the first one.
    for _ in $(seq 10); do
        swaymsg -q "[app_id=codes.tanis.ollada] resize set $width $height, move position $left $top"
        sleep 0.4
        [[ $(rect) != "$left,$top ${width}x$height" ]] || break
    done
    [[ $(rect) == "$left,$top ${width}x$height" ]] || die "the window has another size: $(rect)"
    sleep 1.5
}

# The window as grim wants it: X,Y WxH.
rect() {
    swaymsg -t get_tree | jq -r '.. | objects | select(.app_id? == "codes.tanis.ollada")
        | .rect | "\(.x),\(.y) \(.width)x\(.height)"' | head -n 1
}

quit() {
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    app_pid=''
    sleep 0.3
}

# save NAME THEME: captures the window and closes it.
save() {
    grim -g "$(rect)" "$work/$1-$2.png"
    magick "$work/$1-$2.png" -quality 88 -define webp:method=6 "$out/$1-$2.webp"
    echo "$1-$2.webp $(magick identify -format '%wx%h' "$out/$1-$2.webp")"
    quit
}

shot() {
    local name=$1 theme=$2
    case $name in
    hero) launch "$theme" Sunset.jpg ;;
    browse)
        launch "$theme" ""
        keys -k Home && keys -k Right
        ;;
    zoom)
        launch "$theme" Cove.jpg
        keys 1 && keys + && keys +
        ;;
    crop)
        OPEN=edit launch "$theme" Dunes.jpg
        point 980 205 && press click && sleep 0.5
        # In 16:9, smaller from its corner and moved from the middle.
        point 1152 281 && press click && sleep 0.3
        point 911 593 && press down && point 850 560 && point 740 500 && press up
        point 400 300 && press down && point 440 320 && point 500 345 && press up
        ;;
    info)
        OPEN=info launch "$theme" Lighthouse.jpg
        ;;
    full)
        # The whole screen, in the shape of the other images.
        launch "$theme" Sunrise.jpg
        swaymsg -q "output HEADLESS-1 resolution 1800x1125"
        keys -k F11 && sleep 1 && keys t
        point 600 300 && point 640 330
        ;;
    settings) OPEN=settings-image launch "$theme" Sunset.jpg ;;
    *) die "unknown shot $name (${all[*]})" ;;
    esac
    sleep 1.5
    save "$name" "$theme"
}

[[ $# -gt 0 ]] || set -- "${all[@]}"
for name in "$@"; do
    for theme in ${THEMES:-light dark}; do shot "$name" "$theme"; done
done
