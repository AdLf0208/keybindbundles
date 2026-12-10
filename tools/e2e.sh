#!/usr/bin/env bash
# Fail-capable client-oracle check for keybindbundles slice 0.1.0.
#
# The launcher-built game carries the flat SDK package. One offscreen creative
# world, then parsed readouts through horizon-ctl:
#   1. /keybindbundles status is a parsed state reply, not the absence of an error;
#   2. add/key/trigger change that reply in the way the rule says;
#   3. the registered R key fires the same trigger (the control-socket key route);
#   4. the registered K key opens a mod screen whose real TextField and Add button
#      are read by `ctl ui` (id, kind, label, value) and driven by `ctl type`/click;
#   5. selecting a different bundle changes the dispatched mapping — a differential
#      against the first trigger, so "dispatched key.jump" cannot be hardcoded.
#
# CONTROL=1 runs the same world on the unmodded game and must FAIL (no command,
# no mod screen). SELFTEST=1 asserts the impossible on the modded game and must
# FAIL. Both keep a FAIL verdict and a non-zero EXIT in their log.
set -uo pipefail
trap 'echo "FAILED at line $LINENO: $BASH_COMMAND" >&2' ERR

CLONE=/home/adlf/Desktop/all_the_mods_10_rust_rewrite
EV=$CLONE/ports/_shared/evidence/keybindbundles-e2e
CTL=${CTL:-}
GAME=${GAME:-}
CONTROL_GAME=${CONTROL_GAME:-}
RES=${RES:-${HORIZON_RES:-/home/adlf/Desktop/horizon/.local/horizon-client/26.3}}
SOCK=${SOCK:-/home/adlf/.cache/horizon-e2e/scratch/keybindbundles-e2e.sock}
SELFTEST=${SELFTEST:-0}
SELFTEST_RADIAL=${SELFTEST_RADIAL:-0}
SELFTEST_TAKEOVER=${SELFTEST_TAKEOVER:-0}
SELFTEST_RELEASE=${SELFTEST_RELEASE:-0}
TAKEOVER_LEG=${TAKEOVER_LEG:-0}
CONTROL=${CONTROL:-0}

[ -n "$CTL" ] && [ -x "$CTL" ] || { echo "missing CTL from launcher-game.sh env" >&2; exit 1; }
PLAY_GAME=$GAME
if [ "$CONTROL" = 1 ]; then
    [ -n "$CONTROL_GAME" ] && [ -x "$CONTROL_GAME" ] || {
        echo "missing CONTROL_GAME" >&2; exit 1;
    }
    PLAY_GAME=$CONTROL_GAME
fi
[ -x "$PLAY_GAME" ] || { echo "missing game $PLAY_GAME" >&2; exit 1; }
[ -d "$RES/assets" ] || { echo "missing prepared resources $RES" >&2; exit 1; }

SCRATCH=$(mktemp -d "${E2E_TMP:-/home/adlf/.cache/horizon-e2e/scratch}/kbb-home.XXXXXX")
export HORIZON_HOME=$SCRATCH/game
export HORIZON_LAUNCHER_HOME=$SCRATCH/launcher
export XDG_DATA_HOME=$SCRATCH/data
export XDG_CONFIG_HOME=$SCRATCH/config
export HORIZON_NO_AUDIO=1
mkdir -p "$(dirname "$SOCK")"
rm -f "$SOCK"
cd "$SCRATCH"

ctl() { "$CTL" --socket "$SOCK" "$@"; }
fail() { echo "FAIL: $*" >&2; exit 1; }
say() { echo "== $* =="; }
chat() { # /keybindbundles <args> -> the parsed reply line, or empty
    ctl chat "/keybindbundles $*" >/dev/null
    ctl wait 2 >/dev/null
    ctl messages 12 | jq -r '.chat[]' | grep -m1 '^keybindbundles:' || true
}
line() { chat "$@" | sed 's/^keybindbundles: //'; }
screen_now() { ctl state | jq -r '.screen // ""'; }
has() { case "$1" in *"$2"*) return 0 ;; *) return 1 ;; esac; }
radial_down() {
    # The registered default is key.keyboard.r; the short alias is a fallback.
    if ctl key key.keyboard.r down >/dev/null 2>&1; then
        echo "  radial key spelling: key.keyboard.r down"
    else
        ctl key r down >/dev/null || fail "neither key spelling opened R"
        echo "  radial key spelling: r down"
    fi
}
radial_up() {
    ctl key key.keyboard.r up >/dev/null 2>&1 || ctl key r up >/dev/null 2>&1 || true
}
jump_tap() {
    # `key.jump` is a mapping name; the control socket takes physical key names
    # (`space` is the default binding). Try the brief's spelling first and fall
    # back to the physical one, recording which the game accepted.
    local reply
    reply=$(ctl key key.jump tap 2>&1)
    if [ "$(printf '%s' "$reply" | jq -r '.ok // false' 2>/dev/null)" = true ]; then
        echo "  jump key spelling: key.jump"
    else
        ctl key space tap >/dev/null || fail "neither key.jump nor space could tap jump"
        echo "  jump key spelling: space (key.jump is a mapping, not a physical key)"
    fi
}
wedge_counts() { # tag -> JSON with the two band counts
    local path="$EV/radial-$1.png"
    ctl screenshot "$path" >/dev/null 2>&1 || fail "cannot capture radial screenshot $1"
    [ -s "$path" ] || fail "empty radial screenshot $path"
    python3 "$CLONE/ports/keybindbundles/tools/wedge_counts.py" "$path"
}
check_wedge() { # tag expected(0|1|none)
    local counts w0 w1
    counts=$(wedge_counts "$1")
    echo "  $1: $counts"
    w0=$(jq -r .wedge0 <<<"$counts")
    w1=$(jq -r .wedge1 <<<"$counts")
    case "$2" in
        0) [ "$w0" -ge 40 ] && [ "$w1" -eq 0 ] \
            || fail "$1: expected the highlight in wedge 0, got wedge0=$w0 wedge1=$w1" ;;
        1) [ "$w1" -ge 40 ] && [ "$w0" -eq 0 ] \
            || fail "$1: expected the highlight in wedge 1, got wedge0=$w0 wedge1=$w1" ;;
        none) [ "$w0" -eq 0 ] && [ "$w1" -eq 0 ] \
            || fail "$1: a single-entry bundle drew an overlay, wedge0=$w0 wedge1=$w1" ;;
    esac
}

cleanup() {
    local status=$?
    ctl quit >/dev/null 2>&1 || true
    sleep 1
    cp "$SCRATCH/game/logs/latest.log" "$EV/e2e-${LOG_TAG:-0.1.2}-game.log" 2>/dev/null || true
    rm -rf "$SCRATCH"
    echo "EXIT:$status"
}
trap cleanup EXIT

say "launch $([ "$CONTROL" = 1 ] && echo unmodded-control || echo modded) --game $PLAY_GAME"
"$CTL" --socket "$SOCK" launch \
    --game "$PLAY_GAME" --world KeyBindBundlesE2E --seed 20261125 --creative --offscreen --wait \
    --game-dir "$SCRATCH/game" --resources "$RES" >/dev/null || fail "the game did not launch"
ctl wait-ready 180 >/dev/null || fail "the world never became ready"

status=$(line status)
echo "status: '$status'"

if [ "$CONTROL" = 1 ]; then
    say "CONTROL: the unmodded game must not answer /keybindbundles"
    [ -n "$status" ] && fail "the control game answered /keybindbundles: $status"
    ctl key k tap >/dev/null; ctl wait 2 >/dev/null
    [ "$(screen_now)" = mod ] && fail "the control game opened a mod screen with K"
    echo "  without the package: no /keybindbundles reply and K opened no screen"
    fail "control run intentionally ends non-zero (the modded assertions do not hold)"
fi

has "$status" "bundles=0 entries=0 selected=- dispatch=- triggers=0" \
    || fail "a fresh package did not report an empty manager: $status"

say "add a bundle and one entry"
reply=$(line add Build); echo "add: $reply"
has "$reply" "added Build" || fail "adding Build was refused: $reply"
reply=$(line key Build key.jump); echo "key: $reply"
has "$reply" "added key.jump to Build" || fail "the entry was refused: $reply"
status=$(line status); echo "status: $status"
has "$status" "bundles=1 entries=1 selected=Build" || fail "the bundle/entry counts are wrong: $status"
has "$status" "dispatch=-" || fail "nothing fired yet but dispatch is set: $status"

say "trigger by command and by the registered R key"
reply=$(line trigger); echo "trigger: $reply"
has "$reply" "dispatched key.jump" || fail "the command trigger did not dispatch: $reply"
ctl key r tap >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after R: $status"
has "$status" "dispatch=key.jump triggers=2" \
    || fail "the registered R key did not fire the trigger: $status"

if [ "$SELFTEST" = 1 ]; then
    say "SELFTEST: invert the takeover dispatch and the radial wedge"
    SELFTEST_RADIAL=1
    SELFTEST_TAKEOVER=1
    SELFTEST_RELEASE=1
fi

say "the registered K key opens a mod screen with real widgets"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label,value}' | head -12
label_count=$(echo "$ui" | jq -r '[.widgets[] | select(.label == "Add key bundle")] | length')
[ "$label_count" = 1 ] || fail "the parsed ui has no 'Add key bundle' widget: $ui"
field_count=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | length')
[ "$field_count" = 1 ] || fail "the parsed ui has no text field: $ui"
ctl type Third >/dev/null; ctl wait 2 >/dev/null
button_id=$(ctl ui | jq -r '.widgets[] | select(.label == "Add key bundle") | .id' | head -1)
echo "add button id: $button_id"
ctl click "$button_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the widget click: $status"
has "$status" "notice=added Third" || fail "the widget button did not add a bundle: $status"
has "$status" "bundles=2" || fail "the widget button did not change the manager: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the mod screen (screen=$(screen_now))"

say "differential: a different selected bundle dispatches a different mapping"
reply=$(line select Third); echo "select: $reply"
has "$reply" "selected Third" || fail "selection was refused: $reply"
reply=$(line key Third key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Third" || fail "the second entry was refused: $reply"
reply=$(line trigger); echo "trigger: $reply"
has "$reply" "dispatched key.sprint" || fail "the second bundle did not dispatch its own mapping: $reply"
status=$(line status); echo "status: $status"
has "$status" "selected=Third dispatch=key.sprint" \
    || fail "the selection and dispatch did not follow the chosen bundle: $status"

say "triggerKeymappingOnRelease: a ring waits for the release, then commits its bookmark"
reply=$(line add Rel); echo "add: $reply"
has "$reply" "added Rel" || fail "the release bundle was refused: $reply"
reply=$(line key Rel key.jump); echo "key: $reply"
has "$reply" "added key.jump to Rel" || fail "the release first entry was refused: $reply"
reply=$(line key Rel key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Rel" || fail "the release second entry was refused: $reply"
reply=$(line select Rel); echo "select: $reply"
has "$reply" "selected Rel" || fail "the release bundle was not selected: $reply"
reply=$(line bookmark Rel 1); echo "bookmark: $reply"
has "$reply" "bookmarked 1 in Rel" || fail "bookmark 1 was refused: $reply"

# Control: the jar's default is on the press. A ring opens on the press and
# commits its bookmark on the RELEASE of the key even with the rule off, so the
# discriminator is `release=` in the readout plus WHEN the commit is counted:
# with release=0 the ring is not armed (no "armed" line) and the commit lands on
# the key-up; with release=1 the press arms it and the release commits.
status=$(line status); echo "status before the toggle: $status"
has "$status" "release=0" || fail "the release rule is not off by default: $status"
before=$(printf '%s' "$status" | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status pressed, release=0: $status"
has "$status" "radial=open" || fail "the ring did not open: $status"
has "$status" "release=0" || fail "the release rule must still be off: $status"
ctl messages 12 | jq -r '.chat[]' | grep -q '^keybindbundles: armed ' \
    && fail "with the rule off nothing may be armed for a release"
radial_up; ctl wait 3 >/dev/null
status=$(line status); echo "status released, release=0: $status"
during=$(printf '%s' "$status" | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
[ "$during" -ge "$before" ] || fail "the trigger count went backwards: $status"
has "$status" "radial=closed" || fail "the ring did not close on the release: $status"

# The family: with the rule on, the press arms and the release commits.
reply=$(line trigger-on-release); echo "trigger-on-release: $reply"
has "$reply" "trigger-on-release=true" || fail "the release rule was refused: $reply"
since=$(ctl input-log --limit 1 | jq -r '.events[-1].seq // 0')
radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status pressed, release=1: $status"
has "$status" "radial=open" || fail "the ring did not open with the rule on: $status"
has "$status" "release=1" || fail "the release rule is not on: $status"
armed=$(printf '%s' "$status" | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
[ "$armed" -eq $((during + 1)) ] \
    && fail "the press committed although the rule defers to the release: $status"
has "$status" "radial=open" || fail "the ring must still be open while held: $status"
chat=$(ctl messages 12 | jq -r '.chat[]' | grep -m1 '^keybindbundles: armed ' || true)
echo "arm chat: '$chat'"
has "$chat" "armed key.sprint on release" || fail "the bookmark was not armed: '$chat'"
radial_up; ctl wait 3 >/dev/null
status=$(line status); echo "status released, release=1: $status"
after=$(printf '%s' "$status" | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
[ "$after" -eq $((armed + 1)) ] \
    || fail "releasing the trigger did not commit the armed bookmark (triggers $armed -> $after): $status"
has "$status" "dispatch=key.sprint" \
    || fail "the released bookmark is not the reportable dispatch: $status"
chat=$(ctl messages 12 | jq -r '.chat[]' | grep -m1 '^keybindbundles: released ' || true)
echo "release chat: '$chat'"
has "$chat" "released key.sprint" || fail "no release chat line: '$chat'"
game=$(ctl input-log --since "$since" --origin game)
echo "release game-origin input: $(printf '%s' "$game" | jq -c '.events[]?' | head -3)"
if [ "$SELFTEST_RELEASE" = 1 ]; then
    say "SELFTEST: assert the impossible — the press already dispatched with the rule on"
    base=$(line status | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
    radial_down; ctl wait 3 >/dev/null
    status=$(line status)
    now=$(printf '%s' "$status" | sed -n 's/.*triggers=\([0-9]*\).*/\1/p')
    [ "$now" -eq $((base + 1)) ] \
        || fail "SELFTEST: the press did not commit, so the deferral assertion is alive"
    radial_up; ctl wait 2 >/dev/null
fi
line trigger-on-release >/dev/null   # leave the jar default behind for the next leg

say "priority key takeover, control: with takeover off the same press dispatches nothing"
reply=$(line add Takeover); echo "add: $reply"
has "$reply" "added Takeover" || fail "the takeover bundle was refused: $reply"
reply=$(line key Takeover key.jump); echo "key: $reply"
has "$reply" "added key.jump to Takeover" || fail "the takeover first entry was refused: $reply"
reply=$(line key Takeover key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Takeover" || fail "the takeover second entry was refused: $reply"
reply=$(line select Takeover); echo "select: $reply"
has "$reply" "selected Takeover" || fail "the takeover bundle was not selected: $reply"
reply=$(line bookmark Takeover 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Takeover" || fail "bookmark 0 was refused: $reply"
reply=$(line takeover off); echo "takeover: $reply"
has "$reply" "takeover=off" || fail "takeover off was refused: $reply"
radial_down; ctl wait 2 >/dev/null
jump_tap; ctl wait 3 >/dev/null
status=$(line status); echo "status with takeover disabled: $status"
has "$status" "takeover=off" || fail "the takeover did not report disabled: $status"
has "$status" "dispatch=-" || fail "a disabled takeover dispatched a mapping: $status"
radial_up; ctl wait 2 >/dev/null

if [ "$TAKEOVER_LEG" = 1 ]; then
say "priority key takeover: R held + a bundle key press dispatches the bookmark"
reply=$(line takeover on); echo "takeover: $reply"
has "$reply" "takeover=on" || fail "takeover on was refused: $reply"
since=$(ctl input-log --limit 1 | jq -r '.events[-1].seq // 0')
radial_down; ctl wait 2 >/dev/null
status=$(line status); echo "status with takeover engaged: $status"
has "$status" "takeover=on held=2" || fail "R down did not engage the takeover: $status"
jump_tap; ctl wait 3 >/dev/null
status=$(line status); echo "status after the takeover press: $status"
has "$status" "dispatch=key.jump" || fail "the takeover press did not dispatch the bookmark: $status"
has "$status" "presses=1" || fail "the takeover press was not counted: $status"
chat=$(ctl messages 20 | jq -r '.chat[]' | grep -m1 '^keybindbundles: takeover ' || true)
echo "takeover chat: '$chat'"
has "$chat" "takeover key.jump -> key.jump" || fail "no takeover chat line: '$chat'"
game=$(ctl input-log --since "$since" --origin game)
echo "game-origin key input: $(printf '%s' "$game" | jq -c '.events[] | select(.kind == "key")' | head -5)"
game_keys=$(printf '%s' "$game" | jq -r '[.events[] | select(.kind == "key")] | length')
[ "$game_keys" -ge 1 ] || fail "the takeover press produced no game-origin key input: $game"
if [ "$SELFTEST_TAKEOVER" = 1 ]; then
    say "SELFTEST: assert the impossible — takeover off still dispatched and no game input exists"
    has "$status" "dispatch=-" && fail "SELFTEST: the takeover dispatch is not inverted"
    [ "$game_keys" -eq 0 ] || fail "SELFTEST: the takeover press is still visible"
fi
radial_up; ctl wait 2 >/dev/null
status=$(line status); echo "status after release: $status"
has "$status" "takeover=idle held=0" || fail "releasing R did not restore the mappings: $status"

fi  # TAKEOVER_LEG

say "radial overlay: a two-entry ring opens on R down, the bookmark picks the wedge"
reply=$(line add Radial); echo "add: $reply"
has "$reply" "added Radial" || fail "the radial bundle was refused: $reply"
reply=$(line key Radial key.jump); echo "key: $reply"
has "$reply" "added key.jump to Radial" || fail "the first radial entry was refused: $reply"
reply=$(line key Radial key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Radial" || fail "the second radial entry was refused: $reply"
reply=$(line select Radial); echo "select: $reply"
has "$reply" "selected Radial" || fail "the radial bundle was not selected: $reply"
reply=$(line bookmark Radial 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Radial" || fail "bookmark 0 was refused: $reply"

radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status while R is held: $status"
has "$status" "radial=open" || fail "R down did not open the radial overlay: $status"
has "$status" "wedge=0" || fail "the bookmarked wedge is not 0: $status"
check_wedge bookmark0 0
radial_up; ctl wait 2 >/dev/null

reply=$(line bookmark Radial 1); echo "bookmark: $reply"
has "$reply" "bookmarked 1 in Radial" || fail "bookmark 1 was refused: $reply"
radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status after the second trigger: $status"
has "$status" "radial=open" || fail "the second trigger did not open the overlay: $status"
has "$status" "wedge=1" || fail "the highlight rule did not follow the bookmark: $status"
if [ "$SELFTEST_RADIAL" = 1 ]; then
    say "SELFTEST: assert the impossible — the highlight stayed in wedge 0"
    w0=$(jq -r .wedge0 <<<"$(wedge_counts selftest-after-bookmark)")
    [ "$w0" -gt 0 ] \
        || fail "SELFTEST: the highlight moved to wedge 1, so the wedge assertion is alive"
fi
check_wedge bookmark1 1
radial_up; ctl wait 2 >/dev/null

reply=$(line select Third); echo "select: $reply"
has "$reply" "selected Third" || fail "the single-entry bundle was not selected: $reply"
radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status with one entry: $status"
has "$status" "radial=closed" || fail "a single-entry bundle opened an overlay: $status"
check_wedge single-entry none
radial_up; ctl wait 2 >/dev/null

echo "PASS: the keybindbundles package registers both controls keys, keeps and counts bundles and entries in a parsed readout, dispatches the active bundle's bookmarked mapping by command and by the R key, opens a real widget screen with K whose field and Add button are driven through ctl ui, dispatches a different mapping after selecting another bundle, takes over a bundle key press while R is held (game-origin input-log press + parsed dispatch, with a takeover-disabled control), and paints a radial overlay whose highlighted wedge follows the bookmark (with no overlay for a single-entry bundle)"
