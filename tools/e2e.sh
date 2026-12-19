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

CLONE=${CLONE:-$PWD}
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
SELFTEST_STRICT=${SELFTEST_STRICT:-0}
SELFTEST_ENTRY=${SELFTEST_ENTRY:-0}
SELFTEST_GESTURE=${SELFTEST_GESTURE:-0}
SELFTEST_CCW=${SELFTEST_CCW:-0}
SELFTEST_TITLE=${SELFTEST_TITLE:-0}
SELFTEST_ICON=${SELFTEST_ICON:-0}
SELFTEST_PERSIST=${SELFTEST_PERSIST:-0}
SELFTEST_PICK=${SELFTEST_PICK:-0}
SELFTEST_EDITBOX=${SELFTEST_EDITBOX:-0}
SELFTEST_CONFIRM=${SELFTEST_CONFIRM:-0}
SELFTEST_FONT=${SELFTEST_FONT:-0}
TAKEOVER_LEG=${TAKEOVER_LEG:-0}
CONTROL=${CONTROL:-0}

[ -n "$CTL" ] && [ -x "$CTL" ] || { echo "missing CTL from hosted workflow env (gh-slice.sh)" >&2; exit 1; }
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
fail() { # every SELFTEST failure carries the marker the hosted inverted leg accepts
    if [ "$SELFTEST" != 0 ]; then
        if [ "$SELFTEST" = 1 ]; then
            echo "FAIL: $* (selftest, must fail)" >&2
        else
            echo "FAIL: $* (selftest: must fail)" >&2
        fi
        exit 1
    fi
    echo "FAIL: $*" >&2
    exit 1
}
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
    mkdir -p "$EV"
    local path="$EV/radial-$1.png"
    ctl screenshot "$path" >/dev/null 2>&1 || fail "cannot capture radial screenshot $1"
    [ -s "$path" ] || fail "empty radial screenshot $path"
    # Campaign layout (CLONE/ports/<mod>/tools) locally; hosted, the repo
    # root IS the port root (CLONE/tools).
    if [ -f "$CLONE/ports/keybindbundles/tools/wedge_counts.py" ]; then
        python3 "$CLONE/ports/keybindbundles/tools/wedge_counts.py" "$path"
    else
        python3 "$CLONE/tools/wedge_counts.py" "$path"
    fi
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
    SELFTEST_STRICT=1
    SELFTEST_ENTRY=1
    SELFTEST_GESTURE=1
    SELFTEST_CCW=1
    SELFTEST_TITLE=1
    SELFTEST_ICON=1
    SELFTEST_PERSIST=1
    SELFTEST_PICK=1
    SELFTEST_EDITBOX=1
    SELFTEST_CONFIRM=1
    SELFTEST_FONT=1
else
    # A family name runs the whole script normally and inverts only that
    # family's readout (the workflow's selftest_name input).
    case "$SELFTEST" in
        icon) SELFTEST_ICON=1 ;;
        persist) SELFTEST_PERSIST=1 ;;
        title) SELFTEST_TITLE=1 ;;
        pick) SELFTEST_PICK=1 ;;
        editbox) SELFTEST_EDITBOX=1 ;;
        confirm) SELFTEST_CONFIRM=1 ;;
        font) SELFTEST_FONT=1 ;;
        *) : ;;
    esac
fi

say "the registered K key opens a mod screen with real widgets"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label,value}' | head -12
label_count=$(echo "$ui" | jq -r '[.widgets[] | select(.label == "Add key bundle")] | length')
[ "$label_count" = 1 ] || fail "the parsed ui has no 'Add key bundle' widget: $ui"
field_count=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | length')
[ "$field_count" = 4 ] || fail "the parsed ui does not have the name, mapping, title and icon text fields: $ui"
ctl type Third >/dev/null; ctl wait 2 >/dev/null
button_id=$(ctl ui | jq -r '.widgets[] | select(.label == "Add key bundle") | .id' | head -1)
echo "add button id: $button_id"
ctl click "$button_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the widget click: $status"
has "$status" "notice=added Third" || fail "the widget button did not add a bundle: $status"
has "$status" "bundles=2" || fail "the widget button did not change the manager: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the mod screen (screen=$(screen_now))"

say "key-selection overlay: Pick key offers the nine reachable mappings and fills the mapping field"
reply=$(line add Pick); echo "add: $reply"
has "$reply" "added Pick" || fail "the picker bundle was refused: $reply"
reply=$(line select Pick); echo "select: $reply"
has "$reply" "selected Pick" || fail "Pick was not selected: $reply"
status=$(line status); echo "status before the picker leg: $status"
has "$status" "selected=Pick" || fail "Pick is not active: $status"
pick_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
pick_key_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Pick key") | .id' | head -1)
echo "pick-key button id: $pick_key_id"
[ -n "$pick_key_id" ] || fail "the screen has no Pick key widget: $ui"
ctl click "$pick_key_id" >/dev/null; ctl wait 3 >/dev/null
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label}' | head -14
picker_count=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "button")] | length')
[ "$picker_count" = 10 ] \
    || fail "the overlay must offer nine mappings and Back, got $picker_count buttons: $ui"
for mapping in key.attack key.use key.forward key.left key.back key.right key.jump key.sneak key.sprint; do
    echo "$ui" | jq -e --arg m "$mapping" '.widgets[] | select(.label == $m)' >/dev/null \
        || fail "the overlay does not offer $mapping: $ui"
done
echo "$ui" | jq -e '.widgets[] | select(.label == "not.a.mapping")' >/dev/null \
    && fail "the overlay offered a mapping the pin cannot dispatch: $ui"
jump_button_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "key.jump") | .id' | head -1)
ctl click "$jump_button_id" >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] \
    || fail "choosing a mapping closed the whole screen instead of returning to the edit screen (screen=$(screen_now))"
status=$(line status); echo "status after picking key.jump: $status"
has "$status" "notice=picked key.jump" || fail "choosing a mapping did not fill the field: $status"
picked_status=$status
ui=$(ctl ui)
add_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Add entry") | .id' | head -1)
[ -n "$add_entry_id" ] || fail "the edit screen did not come back after picking: $ui"
ctl click "$add_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the picked Add entry: $status"
has "$status" "notice=added key.jump" || fail "the picked mapping did not land in the field: $status"
after_pick=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$after_pick" -eq $((pick_entries + 1)) ] \
    || fail "the picked add did not grow entries by exactly one ($pick_entries -> $after_pick): $status"
if [ "$SELFTEST_PICK" = 1 ]; then
    say "SELFTEST: assert the impossible - the overlay noticed the unpicked key.sprint"
    case "$picked_status" in
        *"notice=picked key.sprint"*) ;;
        *) fail "SELFTEST: the overlay noticed the picked key.jump, so the pick assertion is alive" ;;
    esac
fi
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the picker screen (screen=$(screen_now))"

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

say "entry title editing: typed title + Set title renames the bookmarked entry (mapping key immutable)"
reply=$(line add Tit); echo "add: $reply"
has "$reply" "added Tit" || fail "the title bundle was refused: $reply"
reply=$(line key Tit key.jump); echo "key: $reply"
has "$reply" "added key.jump to Tit" || fail "the title entry was refused: $reply"
reply=$(line select Tit); echo "select: $reply"
has "$reply" "selected Tit" || fail "Tit was not selected: $reply"
reply=$(line bookmark Tit 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Tit" || fail "bookmark 0 was refused: $reply"
status=$(line status); echo "status before the title leg: $status"
has "$status" "title=key.jump" || fail "the default title is the mapping name itself: $status"
has "$status" "selected=Tit" || fail "Tit is not active: $status"
tit_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
title_field_id=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | sort_by(.bounds[1]) | .[2] | .id')
set_title_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Set title") | .id' | head -1)
echo "title field id: $title_field_id, set-title button id: $set_title_id"
[ -n "$title_field_id" ] || fail "the screen has no title field: $ui"
[ -n "$set_title_id" ] || fail "the screen has no Set title widget: $ui"
ctl click "$title_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type Leap >/dev/null; ctl wait 2 >/dev/null
ctl click "$set_title_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Set title: $status"
has "$status" "title=Leap" || fail "the status title readout did not become Leap: $status"
has "$status" "notice=titled key.jump" || fail "the title set did not notice the titled mapping: $status"
after_tit=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$after_tit" -eq "$tit_entries" ] \
    || fail "titling changed the entry count ($tit_entries -> $after_tit): $status"
if [ "$SELFTEST_TITLE" = 1 ]; then
    say "SELFTEST: assert the impossible — the title still reads key.jump"
    observed_title=$(printf '%s' "$status" | sed -n 's/.*title=\([^ ]*\).*/\1/p')
    case "$status" in
        *"title=key.jump"*) ;;
        *) fail "SELFTEST: the title read '$observed_title', not the old key.jump, so the title assertion is alive" ;;
    esac
fi
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the screen (screen=$(screen_now))"
reply=$(line trigger); echo "trigger after titling: $reply"
has "$reply" "dispatched key.jump" \
    || fail "the mapping key must be immutable under a title change: $reply"
reply=$(line takeover off); echo "takeover: $reply"

say "entry icon editing: typed item id + Set icon updates the bookmarked entry (unresolved id clears it)"
reply=$(line select Tit); echo "select: $reply"
has "$reply" "selected Tit" || fail "Tit was not reselected for the icon leg: $reply"
reply=$(line bookmark Tit 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Tit" || fail "bookmark 0 was refused: $reply"
status=$(line status); echo "status before the icon leg: $status"
has "$status" "icon=minecraft:stone" || fail "the command route's default icon is stone: $status"
has "$status" "title=Leap" || fail "the title leg's Leap must survive into the icon leg: $status"
icon_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
icon_field_id=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | sort_by(.bounds[1]) | last | .id')
set_icon_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Set icon") | .id' | head -1)
echo "icon field id: $icon_field_id, set-icon button id: $set_icon_id"
[ -n "$icon_field_id" ] || fail "the screen has no icon field: $ui"
[ -n "$set_icon_id" ] || fail "the screen has no Set icon widget: $ui"
ctl click "$icon_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type minecraft:diamond >/dev/null; ctl wait 2 >/dev/null
ctl click "$set_icon_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Set icon: $status"
has "$status" "icon=minecraft:diamond" \
    || fail "the status icon readout did not become the typed item: $status"
has "$status" "notice=iconed key.jump" || fail "the icon set did not notice the iconed mapping: $status"
has "$status" "title=Leap" || fail "icon editing changed the title: $status"
after_icon=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$after_icon" -eq "$icon_entries" ] \
    || fail "icon editing changed the entry count ($icon_entries -> $after_icon): $status"
ctl click "$icon_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type nope:nope >/dev/null; ctl wait 2 >/dev/null
ctl click "$set_icon_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the unresolved item id: $status"
has "$status" "icon=-" \
    || fail "an unknown item id must clear the icon (upstream parse-or-AIR): $status"
has "$status" 'notice=cleared key.jump icon: "nope:nope" is not an item' \
    || fail "the icon clear must name the refused id in the readout: $status"
if [ "$SELFTEST_ICON" = 1 ]; then
    say "SELFTEST: assert the impossible - the icon still reads minecraft:diamond"
    observed_icon=$(printf '%s' "$status" | sed -n 's/.*icon=\([^ ]*\).*/\1/p')
    case "$status" in
        *"icon=minecraft:diamond"*) ;;
        *) fail "SELFTEST: the icon read '$observed_icon', not the old minecraft:diamond, so the icon assertion is alive" ;;
    esac
fi
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the screen (screen=$(screen_now))"

say "counter-clockwise move: shift+Move wraps the bookmarked entry backward; plain Move is the forward differential"
reply=$(line add Ccw); echo "add: $reply"
has "$reply" "added Ccw" || fail "the CCW bundle was refused: $reply"
reply=$(line key Ccw key.jump); echo "key: $reply"
has "$reply" "added key.jump to Ccw" || fail "the CCW first entry was refused: $reply"
reply=$(line key Ccw key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Ccw" || fail "the CCW second entry was refused: $reply"
reply=$(line key Ccw key.attack); echo "key: $reply"
has "$reply" "added key.attack to Ccw" || fail "the CCW third entry was refused: $reply"
reply=$(line select Ccw); echo "select: $reply"
has "$reply" "selected Ccw" || fail "Ccw was not selected: $reply"
reply=$(line bookmark Ccw 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Ccw" || fail "bookmark 0 was refused: $reply"
status=$(line status); echo "status before the CCW leg: $status"
has "$status" "selected=Ccw" || fail "Ccw is not active: $status"
has "$status" "wedge=0" || fail "the bookmark must start on key.jump (wedge=0): $status"
has "$status" "mods=0" || fail "no screen press yet, mods must read 0: $status"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
move_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Move entry") | .id' | head -1)
remove_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Remove entry") | .id' | head -1)
[ -n "$move_entry_id" ] || fail "the screen has no Move entry widget: $ui"
ctl key shift down >/dev/null; ctl wait 2 >/dev/null
ctl click "$move_entry_id" >/dev/null; ctl wait 2 >/dev/null
ctl key shift up >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after shift+Move: $status"
has "$status" "mods=1" \
    || fail "synthetic shift did not reach the screen press as modifiers=1 (readback): $status"
has "$status" "notice=moved key.jump" || fail "the CCW move did not notice the moved mapping: $status"
has "$status" "wedge=2" \
    || fail "the counter-clockwise wrap must carry key.jump to wedge=2: $status"
if [ "$SELFTEST_CCW" = 1 ]; then
    say "SELFTEST: assert the impossible — shift+Move moved clockwise to wedge=1"
    case "$status" in
        *"wedge=1"*) ;;
        *) fail "SELFTEST: shift+Move read $(printf '%s' "$status" | sed -n 's/.*\(wedge=[0-9-]*\).*/\1/p'), not the clockwise wedge=1, so the CCW assertion is alive" ;;
    esac
fi
ctl click "$move_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after plain Move (forward differential): $status"
has "$status" "mods=0" || fail "a plain click must read modifiers=0: $status"
has "$status" "wedge=0" \
    || fail "the plain clockwise move must wrap key.jump forward to wedge=0: $status"
ctl click "$remove_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after removing the bookmarked jump: $status"
has "$status" "notice=removed key.jump" || fail "the CCW-leg remove noticed the wrong mapping: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
reply=$(line bookmark Ccw 1); echo "bookmark: $reply"
has "$reply" "bookmarked 1 in Ccw" || fail "bookmark 1 was refused: $reply"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
ui=$(ctl ui)
remove_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Remove entry") | .id' | head -1)
ctl click "$remove_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after removing the bookmarked attack: $status"
has "$status" "notice=removed key.attack" || fail "the second remove noticed the wrong mapping: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
reply=$(line trigger); echo "trigger after CCW-differential removes: $reply"
has "$reply" "dispatched key.sprint" \
    || fail "the trigger must report key.sprint, the sole remaining entry: $reply"
reply=$(line takeover off); echo "takeover: $reply"

say "edit-screen gestures: Remove entry deletes the bookmarked entry (bookmark clamps), Move entry swaps it clockwise"
reply=$(line add Gest); echo "add: $reply"
has "$reply" "added Gest" || fail "the gesture bundle was refused: $reply"
reply=$(line key Gest key.jump); echo "key: $reply"
has "$reply" "added key.jump to Gest" || fail "the gesture first entry was refused: $reply"
reply=$(line key Gest key.sprint); echo "key: $reply"
has "$reply" "added key.sprint to Gest" || fail "the gesture second entry was refused: $reply"
reply=$(line select Gest); echo "select: $reply"
has "$reply" "selected Gest" || fail "Gest was not selected: $reply"
reply=$(line bookmark Gest 1); echo "bookmark: $reply"
has "$reply" "bookmarked 1 in Gest" || fail "bookmark 1 was refused: $reply"
status=$(line status); echo "status before the gesture leg: $status"
has "$status" "selected=Gest" || fail "Gest is not active: $status"
has "$status" "wedge=1" || fail "the bookmark must start on key.sprint (wedge=1): $status"
gest_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
remove_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Remove entry") | .id' | head -1)
move_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Move entry") | .id' | head -1)
echo "remove-entry button id: $remove_entry_id, move-entry button id: $move_entry_id"
[ -n "$remove_entry_id" ] || fail "the screen has no Remove entry widget: $ui"
[ -n "$move_entry_id" ] || fail "the screen has no Move entry widget: $ui"
ctl click "$remove_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after removing the bookmarked entry: $status"
has "$status" "notice=removed key.sprint" || fail "the remove did not notice the removed mapping: $status"
after_remove=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$after_remove" -eq $((gest_entries - 1)) ] \
    || fail "the remove did not shrink entries by exactly one ($gest_entries -> $after_remove): $status"
if [ "$SELFTEST_GESTURE" = 1 ]; then
    say "SELFTEST: assert the impossible — the remove shrank no entries"
    [ "$after_remove" -eq "$gest_entries" ] \
        || fail "SELFTEST: the screen remove shrank entries $gest_entries -> $after_remove, so the count assertion is alive"
fi
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the screen (screen=$(screen_now))"
reply=$(line key Gest key.sprint); echo "key sprint back: $reply"
has "$reply" "added key.sprint to Gest" || fail "re-adding the removed mapping was refused: $reply"
status=$(line status); echo "status after re-adding (bookmark must have clamped to 0): $status"
has "$status" "wedge=0" \
    || fail "the bookmark did not clamp to index 0 after the last-index removal: $status"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not reopen the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
move_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Move entry") | .id' | head -1)
remove_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Remove entry") | .id' | head -1)
ctl click "$move_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after moving the bookmarked entry: $status"
has "$status" "notice=moved key.jump" || fail "the move did not notice the moved mapping: $status"
has "$status" "wedge=1" \
    || fail "the bookmark must follow key.jump to index 1 after the clockwise move: $status"
ctl click "$remove_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after removing the moved bookmarked entry: $status"
has "$status" "notice=removed key.jump" || fail "the second remove noticed the wrong mapping: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
reply=$(line trigger); echo "trigger after move+remove: $reply"
has "$reply" "dispatched key.sprint" \
    || fail "the trigger must report the other mapping after move+remove: $reply"
reply=$(line takeover off); echo "takeover: $reply"
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
ui=$(ctl ui)
remove_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Remove entry") | .id' | head -1)
ctl click "$remove_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after removing the last Gest entry: $status"
has "$status" "notice=removed key.sprint" || fail "the boundary remove noticed the wrong mapping: $status"
last_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$last_entries" -eq $((gest_entries - 2)) ] \
    || fail "boundary arithmetic wrong (start $gest_entries, now $last_entries): $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the screen (screen=$(screen_now))"

say "per-entry edit screen: typed mapping + Add entry grows the active bundle; strict refusal adds nothing"
reply=$(line add Edit); echo "add: $reply"
has "$reply" "added Edit" || fail "the edit-screen bundle was refused: $reply"
reply=$(line select Edit); echo "select: $reply"
has "$reply" "selected Edit" || fail "Edit was not selected as the screen-add target: $reply"
status=$(line status); echo "status before the edit-screen leg: $status"
has "$status" "strict=1" || fail "the edit-screen leg needs strict checking on: $status"
has "$status" "selected=Edit" || fail "the screen adds must target the Edit bundle: $status"
before_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not reopen the mod screen (screen=$(screen_now))"
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label,value,bounds}' | head -12
add_entry_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Add entry") | .id' | head -1)
mapping_id=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | sort_by(.bounds[1]) | .[1] | .id')
echo "mapping field id: $mapping_id, add-entry button id: $add_entry_id"
[ -n "$add_entry_id" ] || fail "the screen has no Add entry widget: $ui"
[ -n "$mapping_id" ] || fail "the screen has no mapping field: $ui"
ctl click "$mapping_id" >/dev/null; ctl wait 1 >/dev/null
ctl type key.jump >/dev/null; ctl wait 2 >/dev/null
# ctl ui reports no text for fields (node_value carries value for sliders
# only, ui_control.rs), so the typed landing is proved by the Add-entry
# notice below, which can only read "added key.jump" for that exact text.
ctl click "$add_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the screen add: $status"
has "$status" "notice=added key.jump" || fail "the screen add did not notice the added mapping: $status"
after_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$after_entries" -eq $((before_entries + 1)) ] \
    || fail "the screen add did not grow entries by exactly one ($before_entries -> $after_entries): $status"
if [ "$SELFTEST_ENTRY" = 1 ]; then
    say "SELFTEST: assert the impossible — the screen add grew no entries"
    [ "$after_entries" -eq "$before_entries" ] \
        || fail "SELFTEST: the screen add grew entries $before_entries -> $after_entries, so the entry-count assertion is alive"
fi
ctl click "$mapping_id" >/dev/null; ctl wait 1 >/dev/null
ctl type not.a.mapping >/dev/null; ctl wait 2 >/dev/null
ctl click "$add_entry_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the strict screen refusal: $status"
refused_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$refused_entries" -eq "$after_entries" ] \
    || fail "the strict screen refusal changed the entry count ($after_entries -> $refused_entries): $status"
has "$status" 'notice="not.a.mapping" is not a mapping the pin can dispatch' \
    || fail "the strict screen refusal must name the refused mapping in the readout: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the edit screen (screen=$(screen_now))"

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

say "radial labels: each entry's title is drawn in its own wedge"
# The jar draws each entry's title at the middle of its own wedge. Two bundles
# with the same two titles in the other order prove the text follows the
# entry, not the band: the wide title's pixels move from wedge 0 to wedge 1.
reply=$(line add Label); echo "add: $reply"
has "$reply" "added Label" || fail "the label bundle was refused: $reply"
reply=$(line key Label key.jump WWWWWWWWWW); echo "key: $reply"
has "$reply" "added key.jump to Label" || fail "the wide label entry was refused: $reply"
reply=$(line key Label key.sprint B); echo "key: $reply"
has "$reply" "added key.sprint to Label" || fail "the short label entry was refused: $reply"
reply=$(line select Label); echo "select: $reply"
has "$reply" "selected Label" || fail "Label was not selected: $reply"
reply=$(line bookmark Label 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Label" || fail "the Label bookmark was refused: $reply"

radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status while the labels are held: $status"
has "$status" "radial=open" || fail "the ring did not open for the label leg: $status"
counts=$(wedge_counts labels-first)
echo "  labels-first: $counts"
t0=$(jq -r .text0 <<<"$counts")
t1=$(jq -r .text1 <<<"$counts")
[ "$t0" -gt 0 ] && [ "$t1" -gt 0 ] || fail "a wedge drew no title text: $counts"
[ "$t0" -gt "$t1" ] || fail "the wide title is not in wedge 0 (text0=$t0 text1=$t1)"
radial_up; ctl wait 2 >/dev/null

reply=$(line add Label2); echo "add: $reply"
has "$reply" "added Label2" || fail "the second label bundle was refused: $reply"
reply=$(line key Label2 key.jump B); echo "key: $reply"
has "$reply" "added key.jump to Label2" || fail "the short label entry was refused: $reply"
reply=$(line key Label2 key.sprint WWWWWWWWWW); echo "key: $reply"
has "$reply" "added key.sprint to Label2" || fail "the wide label entry was refused: $reply"
reply=$(line select Label2); echo "select: $reply"
has "$reply" "selected Label2" || fail "Label2 was not selected: $reply"
radial_down; ctl wait 3 >/dev/null
counts=$(wedge_counts labels-second)
echo "  labels-second: $counts"
t0=$(jq -r .text0 <<<"$counts")
t1=$(jq -r .text1 <<<"$counts")
[ "$t0" -gt 0 ] && [ "$t1" -gt 0 ] || fail "a wedge drew no title text after the swap: $counts"
[ "$t1" -gt "$t0" ] || fail "the wide title did not follow its entry to wedge 1 (text0=$t0 text1=$t1)"
radial_up; ctl wait 2 >/dev/null

say "font size: the labels scale with KBClientConfig.FONT_SIZE (default 0.7, range 0.1-2)"
reply=$(line select Label); echo "select: $reply"
has "$reply" "selected Label" || fail "Label was not selected for the font leg: $reply"
reply=$(line bookmark Label 0); echo "bookmark: $reply"
has "$reply" "bookmarked 0 in Label" || fail "the font-leg bookmark was refused: $reply"
reply=$(line font-size 0.7); echo "font-size: $reply"
has "$reply" "font-size=0.7" || fail "font-size 0.7 was refused: $reply"
radial_down; ctl wait 3 >/dev/null
status=$(line status); echo "status at font 0.7: $status"
has "$status" "font=0.7" || fail "status does not report the font size: $status"
counts=$(wedge_counts font-07)
echo "  font-07: $counts"
h07=$(jq -r .height0 <<<"$counts")
[ "$h07" -gt 0 ] || fail "the 0.7 label drew no measurable text: $counts"
reply=$(line font-size 2.0); echo "font-size: $reply"
has "$reply" "font-size=2.0" || fail "font-size 2.0 was refused: $reply"
ctl wait 2 >/dev/null
status=$(line status); echo "status at font 2.0: $status"
has "$status" "font=2.0" || fail "status did not follow the font size: $status"
counts=$(wedge_counts font-20)
echo "  font-20: $counts"
h20=$(jq -r .height0 <<<"$counts")
[ "$h20" -gt "$h07" ] || fail "a larger font did not raise the label height ($h07 -> $h20)"
reply=$(line font-size 0.1); echo "font-size: $reply"
has "$reply" "font-size=0.1" || fail "font-size 0.1 was refused: $reply"
ctl wait 2 >/dev/null
counts=$(wedge_counts font-01)
echo "  font-01: $counts"
h01=$(jq -r .height0 <<<"$counts")
[ "$h01" -lt "$h07" ] || fail "a smaller font did not lower the label height ($h07 -> $h01)"
line font-size 0.7 >/dev/null
radial_up; ctl wait 2 >/dev/null
if [ "$SELFTEST_FONT" = 1 ]; then
    say "SELFTEST: assert the impossible - the label height did not change with the font size"
    [ "$h20" -eq "$h07" ] || fail "SELFTEST: the label height changed with the font size ($h07 -> $h20), so the font assertion is alive"
fi

say "ignoreInvalidKeyChecks/clipMouseToMenu: strict refusal, lenient acceptance, unclickable dispatch"
status=$(line status); echo "status before the strict leg: $status"
has "$status" "strict=1" || fail "the jar default is strict key checking: $status"
has "$status" "clip=0" || fail "clip-mouse-to-menu must default off: $status"
reply=$(line add Bad); echo "add: $reply"
has "$reply" "added Bad" || fail "the strict-leg bundle was refused: $reply"
before_entries=$(line status | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
reply=$(line key Bad not.a.mapping); echo "strict key: $reply"
case "$reply" in
    *"added not.a.mapping"*) fail "strict mode accepted an unreachable mapping: $reply" ;;
esac
after_entries=$(line status | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
echo "entries before=$before_entries after strict refusal=$after_entries"
[ "$after_entries" -eq "$before_entries" ] \
    || fail "the strict refusal changed the entry count ($before_entries -> $after_entries)"
reply=$(line ignore-invalid-key-checks); echo "ignore-invalid-key-checks: $reply"
has "$reply" "ignore-invalid-key-checks=true" || fail "the lenient toggle was refused: $reply"
status=$(line status); echo "status lenient: $status"
has "$status" "strict=0" || fail "status must read strict=0 with the option on: $status"
reply=$(line key Bad not.a.mapping); echo "lenient key: $reply"
has "$reply" "added not.a.mapping to Bad" || fail "lenient mode refused the unknown mapping: $reply"
lenient_entries=$(line status | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
[ "$lenient_entries" -eq $((before_entries + 1)) ] \
    || fail "lenient acceptance did not add exactly one entry ($before_entries -> $lenient_entries)"
reply=$(line select Bad); echo "select: $reply"
has "$reply" "selected Bad" || fail "Bad was not selected: $reply"
reply=$(line takeover off); echo "takeover: $reply"
has "$reply" "takeover=off" || fail "takeover off was refused: $reply"
reply=$(line trigger); echo "trigger of the unknown mapping: $reply"
status=$(line status); echo "status after the refused trigger: $status"
has "$status" "dispatch=-" \
    || fail "an unclickable mapping must not read back as dispatched: $status"
has "$status" "notice=could not dispatch not.a.mapping" \
    || fail "the refusal must name the unknown mapping in the readout: $status"
if [ "$SELFTEST_STRICT" = 1 ]; then
    say "SELFTEST: assert the impossible — the unknown mapping dispatched"
    case "$status" in
        *"dispatch=not.a.mapping"*) ;;
        *) fail "SELFTEST: the unknown mapping was not dispatched, so the refusal assertion is alive" ;;
    esac
fi
reply=$(line clip-mouse-to-menu); echo "clip-mouse-to-menu: $reply"
has "$reply" "clip-mouse-to-menu=true" || fail "the clip toggle was refused: $reply"
status=$(line status); echo "status with clip on: $status"
has "$status" "clip=1" || fail "status must read clip=1 with the option on: $status"

say "edit-box view: one field + Commit creates a bundle, and Enter in a field runs its action"
status=$(line status); echo "status before the edit-box leg: $status"
eb_before=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the edit screen for the edit-box leg (screen=$(screen_now))"
ui=$(ctl ui)
new_box_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "New bundle") | .id' | head -1)
echo "new-bundle button id: $new_box_id"
[ -n "$new_box_id" ] || fail "the edit screen has no New bundle widget: $ui"
ctl click "$new_box_id" >/dev/null; ctl wait 3 >/dev/null
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label}'
box_fields=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "field")] | length')
[ "$box_fields" = 1 ] || fail "the edit-box view must show exactly one field, got $box_fields: $ui"
box_buttons=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "button")] | length')
[ "$box_buttons" = 1 ] || fail "the edit-box view must show exactly one Commit button, got $box_buttons: $ui"
box_field_id=$(echo "$ui" | jq -r '.widgets[] | select(.kind == "field") | .id')
box_commit_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Commit") | .id')
echo "edit-box field id: $box_field_id, commit button id: $box_commit_id"
[ -n "$box_commit_id" ] || fail "the edit-box view has no Commit widget: $ui"
ctl click "$box_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type Fresh >/dev/null; ctl wait 2 >/dev/null
ctl click "$box_commit_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after the edit-box commit: $status"
has "$status" "notice=added Fresh" || fail "the edit-box Commit did not add the typed bundle: $status"
eb_after=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
[ "$eb_after" -eq $((eb_before + 1)) ] \
    || fail "the edit-box commit did not add exactly one bundle ($eb_before -> $eb_after): $status"
ctl ui | jq -e '.widgets[] | select(.label == "Add key bundle")' >/dev/null \
    || fail "a committed edit box must return to the edit screen"
if [ "$SELFTEST_EDITBOX" = 1 ]; then
    say "SELFTEST: assert the impossible - the edit box added no bundle"
    [ "$eb_after" -eq "$eb_before" ] \
        || fail "SELFTEST: the edit box added a bundle ($eb_before -> $eb_after), so the count assertion is alive"
fi
ui=$(ctl ui)
new_box_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "New bundle") | .id' | head -1)
ctl click "$new_box_id" >/dev/null; ctl wait 3 >/dev/null
box_field_id=$(ctl ui | jq -r '.widgets[] | select(.kind == "field") | .id')
ctl click "$box_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type Second >/dev/null; ctl wait 2 >/dev/null
ctl key enter tap >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Enter in the edit-box field: $status"
has "$status" "notice=added Second" || fail "Enter in the edit-box field did not commit: $status"
eb_enter=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
[ "$eb_enter" -eq $((eb_before + 2)) ] \
    || fail "the Enter commit did not add exactly one more bundle ($eb_after -> $eb_enter): $status"
title_field_id=$(ctl ui | jq -r '[.widgets[] | select(.kind == "field")] | sort_by(.bounds[1]) | .[2] | .id')
echo "title field id: $title_field_id"
ctl click "$title_field_id" >/dev/null; ctl wait 1 >/dev/null
ctl type Entered >/dev/null; ctl wait 2 >/dev/null
ctl key enter tap >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Enter in the title field: $status"
has "$status" "notice=titled not.a.mapping" \
    || fail "Enter in the title field did not run Set title: $status"
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the edit screen after the edit-box leg (screen=$(screen_now))"

say "bundle delete confirmation: Delete asks first, Cancel keeps, Confirm deletes (the jar's ConfirmScreen)"
reply=$(line add Zap); echo "add: $reply"
has "$reply" "added Zap" || fail "the confirm bundle was refused: $reply"
reply=$(line select Zap); echo "select: $reply"
has "$reply" "selected Zap" || fail "Zap was not selected for the confirm leg: $reply"
status=$(line status); echo "status before the confirm leg: $status"
has "$status" "confirm=-" || fail "no confirmation may be pending yet: $status"
cn_before=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
ctl key k tap >/dev/null; ctl wait 3 >/dev/null
[ "$(screen_now)" = mod ] || fail "K did not open the edit screen for the confirm leg (screen=$(screen_now))"
ui=$(ctl ui)
delete_bundle_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Delete") | .id' | head -1)
echo "delete button id: $delete_bundle_id"
[ -n "$delete_bundle_id" ] || fail "the edit screen has no Delete widget: $ui"
ctl click "$delete_bundle_id" >/dev/null; ctl wait 3 >/dev/null
ui=$(ctl ui)
echo "$ui" | jq -c '.widgets[] | {id,kind,label}'
confirm_buttons=$(echo "$ui" | jq -r '[.widgets[] | select(.kind == "button")] | length')
[ "$confirm_buttons" = 2 ] \
    || fail "the confirmation view must show exactly Confirm and Cancel, got $confirm_buttons: $ui"
echo "$ui" | jq -e '.widgets[] | select(.label == "Confirm")' >/dev/null \
    || fail "the confirmation view has no Confirm widget: $ui"
echo "$ui" | jq -e '.widgets[] | select(.label == "Cancel")' >/dev/null \
    || fail "the confirmation view has no Cancel widget: $ui"
echo "$ui" | jq -e '.widgets[] | select(.label == "Delete")' >/dev/null \
    && fail "the hidden edit widgets are still drawn under the confirmation: $ui"
status=$(line status); echo "status with the confirmation open: $status"
has "$status" "confirm=Zap" || fail "the confirmation does not name the bundle it asks about: $status"
cn_open=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
[ "$cn_open" -eq "$cn_before" ] \
    || fail "opening the confirmation deleted a bundle ($cn_before -> $cn_open): $status"
cancel_bundle_id=$(echo "$ui" | jq -r '.widgets[] | select(.label == "Cancel") | .id' | head -1)
ctl click "$cancel_bundle_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Cancel: $status"
has "$status" "confirm=-" || fail "Cancel did not close the confirmation: $status"
cn_cancel=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
[ "$cn_cancel" -eq "$cn_before" ] \
    || fail "Cancel changed the bundle count ($cn_before -> $cn_cancel): $status"
ctl ui | jq -e '.widgets[] | select(.label == "Add key bundle")' >/dev/null \
    || fail "Cancel must return to the edit screen"
delete_bundle_id=$(ctl ui | jq -r '.widgets[] | select(.label == "Delete") | .id' | head -1)
ctl click "$delete_bundle_id" >/dev/null; ctl wait 3 >/dev/null
confirm_bundle_id=$(ctl ui | jq -r '.widgets[] | select(.label == "Confirm") | .id' | head -1)
echo "confirm button id: $confirm_bundle_id"
[ -n "$confirm_bundle_id" ] || fail "the reopened confirmation has no Confirm widget"
ctl click "$confirm_bundle_id" >/dev/null; ctl wait 3 >/dev/null
status=$(line status); echo "status after Confirm: $status"
has "$status" "confirm=-" || fail "Confirm did not close the confirmation: $status"
has "$status" "notice=deleted Zap" || fail "Confirm did not notice the deleted bundle: $status"
cn_after=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
[ "$cn_after" -eq $((cn_before - 1)) ] \
    || fail "Confirm did not delete exactly one bundle ($cn_before -> $cn_after): $status"
case "$status" in
    *"selected=Zap"*) fail "the deleted bundle is still the selection: $status" ;;
esac
if [ "$SELFTEST_CONFIRM" = 1 ]; then
    say "SELFTEST: assert the impossible - the confirmation still names the deleted bundle"
    case "$status" in
        *"confirm=Zap"*) ;;
        *) fail "SELFTEST: the confirmation read $(printf '%s' "$status" | sed -n 's/.*\(confirm=[^ ]*\).*/\1/p'), not the deleted Zap, so the confirm assertion is alive" ;;
    esac
fi
ctl key esc tap >/dev/null; ctl wait 2 >/dev/null
[ "$(screen_now)" = playing ] || fail "Escape did not close the edit screen after the confirm leg (screen=$(screen_now))"

say "persistence: bundles and the client options survive a relaunch in the same home"
line toggle-menu >/dev/null
line trigger-on-release >/dev/null
status=$(line status); echo "status before the relaunch: $status"
p_bundles=$(printf '%s' "$status" | sed -n 's/.*bundles=\([0-9]*\).*/\1/p')
p_entries=$(printf '%s' "$status" | sed -n 's/.*entries=\([0-9]*\).*/\1/p')
p_selected=$(printf '%s' "$status" | sed -n 's/.*selected=\([^ ]*\).*/\1/p')
has "$status" "toggle=1" || fail "toggle-menu did not turn on before the relaunch: $status"
has "$status" "release=1" || fail "trigger-on-release did not turn on before the relaunch: $status"
has "$status" "strict=0" || fail "the strict option must be off (toggled earlier) before the relaunch: $status"
has "$status" "clip=1" || fail "clip-mouse-to-menu must be on (toggled earlier) before the relaunch: $status"
ctl wait 5 >/dev/null
cp "$SCRATCH/game/logs/latest.log" "$EV/e2e-${LOG_TAG:-0.1.2}-game-first.log" 2>/dev/null || true
ctl quit >/dev/null 2>&1 || true
for _ in $(seq 1 30); do [ -S "$SOCK" ] || break; sleep 1; done
rm -f "$SOCK"
"$CTL" --socket "$SOCK" launch \
    --game "$PLAY_GAME" --world KeyBindBundlesE2E --seed 20261125 --creative --offscreen --wait \
    --game-dir "$SCRATCH/game" --resources "$RES" >/dev/null || fail "the game did not relaunch in the same home"
ctl wait-ready 180 >/dev/null || fail "the relaunched world never became ready"
status=$(line status); echo "status after the relaunch: $status"
has "$status" "bundles=$p_bundles entries=$p_entries selected=$p_selected" \
    || fail "the bundles did not survive the relaunch (before: bundles=$p_bundles entries=$p_entries selected=$p_selected): $status"
has "$status" "toggle=1" || fail "toggle-menu did not survive the relaunch: $status"
has "$status" "release=1" || fail "trigger-on-release did not survive the relaunch: $status"
has "$status" "strict=0" || fail "ignore-invalid-key-checks did not survive the relaunch: $status"
has "$status" "clip=1" || fail "clip-mouse-to-menu did not survive the relaunch: $status"
if [ "$SELFTEST_PERSIST" = 1 ]; then
    say "SELFTEST: assert the impossible - the relaunch restored nothing"
    case "$status" in
        *"bundles=0 "*) ;;
        *) fail "SELFTEST: the relaunch read bundles=$p_bundles, not the fresh-home default, so the persistence assertion is alive" ;;
    esac
fi
echo "persisted: bundles=$p_bundles entries=$p_entries selected=$p_selected toggle=1 release=1 strict=0 clip=1"

echo "PASS: the keybindbundles package registers both controls keys, keeps and counts bundles and entries in a parsed readout, dispatches the active bundle's bookmarked mapping by command and by the R key, opens a real widget screen with K whose field and Add button are driven through ctl ui, picks a mapping from the edit screen's key-selection overlay (nine offered mappings, the picked one fills the field and lands through Add entry), dispatches a different mapping after selecting another bundle, takes over a bundle key press while R is held (game-origin input-log press + parsed dispatch, with a takeover-disabled control), paints a radial overlay whose highlighted wedge follows the bookmark (with no overlay for a single-entry bundle), renames the bookmarked entry's title from its edit screen with the mapping key immutable, sets the bookmarked entry's icon from a typed item id (an unresolved id clears it), moves the bookmarked entry counter-clockwise under shift (plain clicks stay clockwise), removes and moves the bookmarked entry from its edit screen with the bookmark clamped, adds a typed mapping to the active bundle from its edit screen (strict refusal adds nothing) and refuses an unreachable mapping under strict key checking via the command route, accepting it leniently without claiming a dispatch, reports the clip-mouse-to-menu option in its readout, and drives the jar's one-field edit-box dialog from the edit screen (Commit adds a bundle; Enter in a field runs that field's action)"
