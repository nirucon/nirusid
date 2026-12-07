#!/bin/sh
# X11 end-to-end checks in a private Xvfb with HOME and every XDG directory
# in a temporary folder: first frame, memory, idle CPU, the library index
# and its cache, search, play, subtunes, Songlengths and STIL, mute, pause,
# no drawing while hidden, favourites, the playlist and saving it, the live
# theme, handing a file to the running instance, WAV export, the NIRUX
# music collection (Ogg), settings, MPRIS over a private D-Bus, and quit.
# The tunes are written by tests/make-sid.py; audio goes to a file.
#
#   tests/xvfb.sh PATH/TO/nirusid [DISPLAY_NUMBER]
set -eu
BIN=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
HERE=$(cd "$(dirname "$0")/.." && pwd)
D=:${2:-$((70 + $$ % 20))}
SB=$(mktemp -d)
PIDS=""
cleanup() {
    # CI keeps the trace of a failed run (NIRUSID_TEST_LOG).
    if [ -n "${NIRUSID_TEST_LOG:-}" ] && [ -f "$SB/err" ]; then cp "$SB/err" "$NIRUSID_TEST_LOG"; fi
    for p in $PIDS; do kill "$p" 2>/dev/null || true; done
    [ -n "${DBUS_PID:-}" ] && kill "$DBUS_PID" 2>/dev/null || true
    rm -rf "$SB"
}
trap cleanup EXIT INT TERM
fail() { echo "FAIL: $*" >&2; tail -15 "$SB/err" >&2 || true; exit 1; }

export HOME="$SB/home" XDG_CONFIG_HOME="$SB/config" XDG_DATA_HOME="$SB/data" \
    XDG_CACHE_HOME="$SB/cache" XDG_STATE_HOME="$SB/state" XDG_RUNTIME_DIR="$SB/run"
mkdir -p "$HOME/Music/SID" "$XDG_CONFIG_HOME/nirusid" "$XDG_CONFIG_HOME/niruwm" \
    "$XDG_DATA_HOME/nirux/music" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR" "$SB/bin"
chmod 700 "$XDG_RUNTIME_DIR"
unset DBUS_SESSION_BUS_ADDRESS WAYLAND_DISPLAY || true
python3 "$HERE/tests/make-sid.py" "$HOME/Music/SID"
echo 'theme = "niru-forest-vigil"' > "$XDG_CONFIG_HOME/niruwm/config.toml"
# Audio goes to a file; the player paces itself to real time.
printf 'audio = "cat >> %s/pcm.raw"\n' "$SB" > "$XDG_CONFIG_HOME/nirusid/config.toml"
# The NIRUX music: one Ogg file (when ffmpeg can make one) and a fake
# nirudemo that lists it.
OGG=0
if command -v ffmpeg >/dev/null && ffmpeg -loglevel error -f lavfi -i "sine=frequency=330:duration=3" \
    -c:a libvorbis "$XDG_DATA_HOME/nirux/music/nirux-1-ginnungagap.ogg" 2>/dev/null; then
    OGG=1
fi
printf '#!/bin/sh\nprintf "1\\tginnungagap\\tGinnungagap\\t3\\tnirux-1-ginnungagap.ogg\\tD minor, a test tone\\n"\n' > "$SB/bin/nirudemo"
chmod +x "$SB/bin/nirudemo"
export PATH="$SB/bin:$PATH"

# A private session bus for the MPRIS check, when dbus-daemon is there.
if command -v dbus-daemon >/dev/null && command -v dbus-send >/dev/null; then
    out=$(dbus-daemon --session --fork --print-address=1 --print-pid=1 \
        --address="unix:path=$XDG_RUNTIME_DIR/bus" 2>/dev/null || true)
    if [ -n "$out" ]; then
        DBUS_SESSION_BUS_ADDRESS="$(echo "$out" | sed -n 1p)"
        export DBUS_SESSION_BUS_ADDRESS
        DBUS_PID=$(echo "$out" | sed -n 2p)
    fi
fi

Xvfb "$D" -screen 0 1280x900x24 -nolisten tcp >/dev/null 2>&1 &
PIDS="$PIDS $!"
export DISPLAY="$D"
sleep 1

wait_for() { # PATTERN [TENTHS]
    n=0
    while ! grep -q -- "$1" "$SB/err" 2>/dev/null; do
        n=$((n + 1)); [ $n -lt "${2:-60}" ] || fail "no '$1'"; sleep 0.1
    done
}
k() { xdotool key --delay 40 "$@"; sleep 0.3; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat"; }
main_ticks() { awk '{print $14+$15}' "/proc/$A/task/$A/stat"; }

NIRUSID_TIMING=1 NIRUSID_TRACE=1 "$BIN" 2>"$SB/err" &
A=$!
PIDS="$PIDS $A"
wait_for 'first frame after' 50
ms=$(sed -n 's/.*first frame after \([0-9]*\)\..*/\1/p' "$SB/err" | head -1)
[ "$ms" -lt 1000 ] || fail "first frame took $ms ms"
wait_for 'trace|library|5|ready' 100
ls "$XDG_CACHE_HOME"/nirusid/index-*.bin >/dev/null 2>&1 || fail "no index cache"
wait_for 'trace|stil|2'
W=$(xdotool search --pid "$A" | head -1)
xdotool windowmove "$W" 0 0; sleep 0.3
xdotool windowfocus --sync "$W"
rss=$(awk '/VmRSS/ {print $2}' "/proc/$A/status")
[ "$rss" -lt 80000 ] || fail "memory $rss kB"
a=$(ticks $A); sleep 3; b=$(ticks $A)
[ $((b - a)) -le 1 ] || fail "busy while idle: $((b - a)) ticks in 3 s"
echo "first frame ${ms} ms, ${rss} kB, idle $((b - a)) ticks/3 s"

# The command line: header, Songlengths and STIL of a tune.
"$BIN" --info "$HOME/Music/SID/MUSICIANS/T/Tester_Tina/Tiny_Theme.sid" > "$SB/info"
grep -q '^title *Tiny Theme' "$SB/info" || fail "--info title"
grep -q '^lengths *0:04 0:20 1:00' "$SB/info" || fail "--info lengths"
grep -q '^#2 title *Cover Song (from A Game)' "$SB/info" || fail "--info STIL"
grep -q '^hvsc */MUSICIANS/T/Tester_Tina/Tiny_Theme.sid' "$SB/info" || fail "--info HVSC path"
echo "info ok"

# Search and play; the subtune's length comes from Songlengths.
k slash
xdotool type --delay 40 'tiny'; sleep 0.3
wait_for 'trace|search|tiny|1'
k Return
wait_for 'play|sid|.*Tiny_Theme.sid|1'
wait_for 'trace|loaded|1|4500|1'
k bracketright
wait_for 'trace|loaded|2|20000|1'
sleep 1.5
python3 - "$SB/pcm.raw" <<'PY' || fail "no sound in the output"
import sys, array
a = array.array("h"); a.frombytes(open(sys.argv[1], "rb").read()[-88200:])
assert max(a) - min(a) > 2000, (max(a), min(a))
PY
echo "play ok"
k 1
wait_for 'trace|mute|1|true'
k 1
wait_for 'trace|mute|1|false'
# Drawing stops while the window is hidden; the music goes on.
xdotool windowunmap "$W"
wait_for 'trace|visible|false'
sleep 0.5
a=$(main_ticks); sleep 2; b=$(main_ticks)
[ $((b - a)) -le 1 ] || fail "window thread busy while hidden: $((b - a)) ticks"
xdotool windowmap "$W"; sleep 0.5
xdotool windowfocus --sync "$W"
# Pause: nothing runs at all.
k space
sleep 0.5
a=$(ticks $A); sleep 3; b=$(ticks $A)
[ $((b - a)) -le 1 ] || fail "busy while paused: $((b - a)) ticks in 3 s"
k space
echo "hidden and paused ok"

# Favourite, playlist, save the playlist under a name.
k f
grep -q 'Tiny_Theme.sid' "$XDG_DATA_HOME/nirusid/favourites.m3u" || fail "favourite"
k a
grep -q 'Tiny_Theme.sid' "$XDG_DATA_HOME/nirusid/playlist.m3u" || fail "playlist"
k ctrl+s
xdotool type --delay 40 'test mix'; sleep 0.2
k Return
[ -f "$XDG_DATA_HOME/nirusid/playlists/test mix.m3u" ] || fail "saved playlist"
k r s
grep -q 'repeat = "all"' "$XDG_CONFIG_HOME/nirusid/config.toml" || fail "repeat not saved"
grep -q 'shuffle = true' "$XDG_CONFIG_HOME/nirusid/config.toml" || fail "shuffle not saved"
k r r s
echo "lists ok"

# Live theme.
echo 'theme = "niru-nord"' > "$XDG_CONFIG_HOME/niruwm/config.toml"
wait_for 'trace|theme|niru-nord|2e3440'
echo "theme ok"

# A second nirusid hands its file to this one and exits.
t0=$(date +%s%N)
"$BIN" "$HOME/Music/SID/GAMES/A-F/Arcade_Thing.sid" || fail "second instance failed"
t1=$(date +%s%N)
wait_for 'play|sid|.*Arcade_Thing.sid|1'
kill -0 "$A" || fail "first instance gone"
echo "handover ok ($(( (t1 - t0) / 1000000 )) ms)"

# Export the playing tune to WAV (4.5 s long).
xdotool windowfocus --sync "$W"
k e
wait_for 'trace|exported|' 100
f=$(ls "$HOME/Music/NIRUSID/"*.wav | head -1)
head -c 4 "$f" | grep -q RIFF || fail "export is not a WAV file"
echo "export ok"

# The NIRUX music collection.
if [ "$OGG" = 1 ]; then
    i=0
    while ! grep -q 'trace|view|NIRUX MUSIC' "$SB/err"; do
        k Tab; i=$((i + 1)); [ $i -lt 10 ] || fail "no NIRUX music view"
    done
    wait_for 'trace|nirux|1'
    k Home Return
    wait_for 'play|ogg|.*nirux-1-ginnungagap.ogg'
    wait_for 'trace|loaded|1|3000|0'
    echo "nirux music ok"
fi

# The help overlay from the key table: F1 and ? open it, Esc and q close
# it (q does not quit there).
xdotool windowfocus --sync "$W"
k F1
wait_for 'trace|help|open'
k Escape question
[ "$(grep -c 'trace|help|open' "$SB/err")" -ge 2 ] || fail "? did not open the help"
k q
sleep 0.3
kill -0 "$A" || fail "q in the help quit"
echo "help ok"

# Settings open and close.
k F2 Escape
# MPRIS on the private bus.
if [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    wait_for 'trace|mpris|ready|org.mpris.MediaPlayer2.nirusid'
    st=$(dbus-send --session --print-reply --dest=org.mpris.MediaPlayer2.nirusid /org/mpris/MediaPlayer2 \
        org.freedesktop.DBus.Properties.Get string:org.mpris.MediaPlayer2.Player string:PlaybackStatus)
    echo "$st" | grep -q '"Playing"\|"Paused"\|"Stopped"' || fail "MPRIS status: $st"
    dbus-send --session --type=method_call --dest=org.mpris.MediaPlayer2.nirusid /org/mpris/MediaPlayer2 \
        org.mpris.MediaPlayer2.Player.Next
    wait_for 'trace|mpris|Next'
    echo "mpris ok"
fi

xdotool windowfocus --sync "$W"
k q
sleep 0.5
kill -0 "$A" 2>/dev/null && fail "q did not quit"
[ -S "$XDG_RUNTIME_DIR/nirusid.sock" ] && fail "instance socket left behind"
echo PASS
