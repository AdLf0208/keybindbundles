# keybindbundles — notes (slice 0.1.2 work, held at package version 0.1.1)

**Class client-ui, tier client** (from `ports/ledger.csv`, which wins over prose).
Approach from `horizon/docs/modpacks.md` §*Classes/Tiers* and §6: a client-tier
mod is the client interfaces (`keys`, `ui`, `render`); the artefact is a
client-only mod with no block, item, recipe or loot data, so the shape is native
Rust + the jar's five locale files, not a content carry.

**Licence MIT, rank 0**, read from the jar's own `META-INF/neoforge.mods.toml`
(`license="MIT"`, author `Matyrobbrt`). MIT covers the whole artefact, including
its assets: 9,433 bytes of `assets/keybindbundles/lang/*.json` are carried
verbatim (en_us, ja_jp, pt_br, tr_tr, zh_cn). Publishing still needs the
maintainer's approval (ARCHITECTURE §8). The upstream repo is
`MatyrobbrtMods/KeyBindBundles` (`atm10-sources.csv`); no clone was needed — the
family inventory below is from the cached jar's own classes.

Skills: superpowers/using-superpowers, brainstorming, writing-plans, test-driven-development, systematic-debugging, verification-before-completion; BeautifulRust/rust-best-practices (slice 0.1.2: `brainstorming` to take the takeover family from 0.1.1's §7 and gate `mapping`/`is_down` before coding; `writing-plans` for `SLICE-0.1.2-PLAN.md`; `test-driven-development` for the three red pure tests and their green rule; `systematic-debugging` for the unstable `.as_str()`, the rustfmt diffs and the launcher SDK-asset blocker; `verification-before-completion` before every claim; `rust-best-practices` for the pure/glue split.)

## 1. The artefact's family inventory (jar, not name)

`ports/_shared/licence-cache/keybindbundles-1.5.0.jar`: **70 entries, 204,258
uncompressed bytes**. Java classes only under
`com/matyrobbrt/keybindbundles/`, plus `keybindbundles.mixins.json`,
`META-INF/{accesstransformer.cfg,interfaces.json,neoforge.mods.toml}` and the
five language files. No `data/`, blockstates, models, textures, recipes, loot
tables or tags.

| family (class / data evidence) | resolution in 0.1.0 |
|---|---|
| two registered keys: `OPEN_RADIAL_MENU_MAPPING`, `OPEN_SCREEN_MAPPING`; `SPECIAL_KEY_CODE=22745` (`ModKeyBindBundles`) | **tested**: `register_key_mapping` for `open_screen` (K) and `open_radial_menu` (R), `consume_click` in `client_tick_post` |
| bundle model: `KeyBindBundle(id,name,entries,bookmark)`, `KeyEntry(key,title,icon)`, `LIST_CODEC` | **tested**: `runtime::{Bundle,KeyEntry,Manager}` with 17 unit tests and the in-game `status` readout |
| bundle manager: `load/write`, `add/delete`, `getBundleName`, `getKeys` (`KeyBindBundleManager`) | **ported in memory**: add/delete/select/name lookup are live; `blocked(no-client-config-file-write)` for on-disk persistence (see gaps) |
| radial key mapping: `setDown/onClick/onRelease/opensRadial`, priority `compareTo` (`RadialKeyMapping`, `PriorityKeyMapping`) | **ported 0.1.1**: a bundle of ≥2 entries opens the overlay on trigger (R); a single entry still fires the bookmark directly. Priority `compareTo` stays a deviation |
| key takeover: `press/click/release/restoreAll/tickHeld` (`KeyMappingUtil`) | **partial**: `click_mapping` for the dispatch; physical-key takeover and held entries not ported |
| edit screens: `KeyBundleModificationScreen`, `EditBoxScreen`, `KeyBindListModification`, `KeybindSelectionOverlay`, `AutoCompleteEditBox` | **partial**: one mod-owned screen with a name field and Add/Select/Delete buttons; per-entry edit screens not ported |
| radial renderer: `RadialMenuRenderer` + `MousePos` | **tested 0.1.1**: `register_gui_layers` + `gui_layer_draw`, wedges numbered clockwise from the top (jar's −90° start), the bookmarked wedge painted bright green; screenshot-pixel oracle for wedge 0 / wedge 1 / no ring. Mouse tracking (`MousePos`) not ported |
| client config: `KBClientConfig` (toggleMenu, ignoreInvalidKeyChecks, clipMouseToMenu, triggerKeymappingOnRelease) | **partial 0.1.1**: `toggleMenu` is an in-memory option (`/keybindbundles toggle-menu`, default false = hold-to-open); the other three and all on-disk persistence stay `blocked(no-client-config-file-write)` |
| mixins into `KeyBindsList`, `KeyMapping`, `InputConstants`, `KeyboardHandler`, `ClientLanguage` | **not ported**: the SDK has no mod-facing mixin surface (same finding as `ports/controlling`) |
| Controlling compatibility (`compat/`) | **not ported**: no Horizon Controlling mod/port exists at this pin |
| five locale files | **tested**: carried verbatim; label keys used by the two registered keys |

## 2. The client-oracle gate (passed, with grep evidence)

A `client` slice may not be claimed from Java alone. Both halves are callable at
the pin; these are the commands and their measured answers:

**Keybind hooks (catalog `ports/_shared/sdk/0a875da/surface.json`, schema 2):**

```
hook:input_key                     v2 side=client contract=listen
hook:key_mapping_pre               v1 side=client contract=cancel
hook:interaction_key_mapping_triggered v2 side=client contract=cancel
trait:KeyMappingsRegistrar::register_key_mapping
handle:KeyRegistration::new        fn new(_: &str, _: &str) -> Self
```

**Fail-capable client readback (same catalog + the pin's `horizon-ctl`):**

```
method:prelude::ClientInputClientHost::mapping      -> Result<Option<KeyMapping>, _>  (down, label)
method:prelude::ClientInputClientHost::consume_click-> bool
method:prelude::ClientInputClientHost::set_mapping_down / click_mapping
method:prelude::ScreensClientHost::mod_screen_open / mod_screen / request_screenshot
handle:client::widgets::Widgets::add_text_field / add_button / text_field / draw
handle:client::widgets::TextField::value            -> &str
ctl: screen | ui (id, kind, label, bounds, value) | screenshot PATH | input-log --origin game | chat/messages
```

`ports/controlling/notes.md` §3–§5 proves the screen path on this exact pin:
`ctl key k tap` → `screen: mod`, `ctl type` → a real `TextField` value,
`ctl ui` → parsed widgets, `ctl click-at` → a button press, and a parsed
`/controlling status` reply through `ctl chat` + `ctl messages`. This port uses
the same surfaces; no keybind claim rests on reading the jar.

## 3. TDD evidence

Red (`ports/_shared/evidence/keybindbundles/sdk-test-red.log`), before any rule
was implemented:

```
error[E0599]: no function or associated item named `new` found for struct `runtime::Manager`
error[E0599]: no method named `add` found for struct `runtime::Manager` in the current scope
error[E0599]: no function or associated item named `from_json` found for struct `runtime::Manager`
error[E0425]: cannot find function `is_dispatchable` in this scope
error: could not compile `keybindbundles` (lib test) due to 58 previous errors
cargo_exit=101
```

Green (`sdk-test.log`): `test result: ok. 17 passed; 0 failed`, `cargo_exit=0`.
Clippy (`sdk-clippy.log`) `clippy_exit=0`, zero warnings.
`cargo fmt --package keybindbundles -- --check` exit 0 on both toolchains.

Every cargo step ran through `ports/tools/build-slot.sh` with
`CARGO_INCREMENTAL=0`, forwarded to `AdLf-PC` — no `BUILD_LOCAL=1`, no bare
cargo build, no `--target-dir`.

## 4. Upstream differences / deviations (not defects)

1. **Bundle id.** The jar uses a random `java.util.UUID`; R9 forbids every crate
   but the SDK, so `runtime::bundle_id` derives a deterministic 128-bit hex id
   from the name and sequence. It is unique per manager and survives a JSON
   round trip.
2. **Reachable mappings.** The jar's `KeyMappingUtil.getByName` can name any
   loaded vanilla mapping. The pin's `ClientHost::mapping` answers only nine
   (`key.attack`, `key.use`, forward/left/back/right, `key.jump`,
   `key.sneak`, `key.sprint` — Controlling measured the same nine), so a bundle
   entry is refused outside that catalogue.
3. **Trigger.** The jar's `opensRadial()` decides between firing the bookmarked
   entry and opening the radial menu. Slice 0.1.1 reproduces the branch: a
   bundle with ≥2 entries opens the ring, a single entry fires directly. The
   renderer's wedge geometry is simplified to fixed sample bands so the
   highlight is countable, and mouse tracking (`MousePos`, hover growth) is not
   ported — an honest client-tier reduction, not a claimed parity feature.

No upstream *defect* was found in the artefact: its data and classes are
internally consistent at this version.

## 5. Coverage (parity rule)

| family | proof |
|---|---|
| `open_screen` / `open_radial_menu` mappings | in game: `ctl key k tap` opens `screen: mod`; `ctl key r tap` fires the trigger |
| bundle create/delete/select | unit tests; `/keybindbundles add|delete|select` parsed replies; `status` counts |
| entry add, duplicate and reachability rules | unit tests; `/keybindbundles key …` parsed reply, status `entries=N` |
| bookmark / rotate / remove | unit tests; `/keybindbundles bookmark` + status `dispatch=` |
| JSON codec | round-trip tests, including a non-ASCII name and three malformed inputs |
| name lookup (`getBundleName`) | unit test |
| edit screen (field + three buttons) | `ctl ui` parsed id/kind/label/value; `ctl click-at` on Add changes `status notice=` |
| five locale files | carried verbatim, byte counts recorded in §0 |
| radial renderer / highlighted wedge | **tested 0.1.1**: `ctl key key.keyboard.r down` → `status radial=open wedge=0`, screenshot wedge0 ≥ 40 px / wedge1 = 0; after `bookmark Radial 1` + second trigger, wedge1 ≥ 40 / wedge0 = 0; a single-entry bundle draws no ring; `SELFTEST=1` inverted wedge assertion ends `EXIT:1` |
| `toggleMenu` client option | in-memory `/keybindbundles toggle-menu` flips the hold/toggle rule (unit-tested); on-disk config remains blocked |
| key takeover (`press`/`click`/`release`/`tickHeld`, `PriorityKeyMapping`) | **pure half tested** (5 unit tests incl. the two 0.1.2 defect tests + `takeover_dispatch`); game half **run 2026-12-09 and red for a pin reason**: takeover arms (`takeover=on held=2`) but `presses=0` — `blocked(key-mapping-pre:not-reachable-through-horizon-ctl)`, see the slice section. The e2e leg is kept behind `TAKEOVER_LEG=1` |
| `triggerKeymappingOnRelease` client option | **tested 0.1.2**: in-memory `/keybindbundles trigger-on-release`; `status release=<0|1>`; in game with `release=0` the ring closes unarmed and `triggers` does not move, with `release=1` the press logs `armed key.sprint on release` (`triggers` unchanged) and the release logs `released key.sprint` and `triggers` +1; `SELFTEST=1` inverts it → `EXIT:1` |
| config file persistence, per-entry screens, mouse hover, mixins, Controlling compat | `not ported` — §1 gaps |

## 6. Gaps

- `blocked(no-client-config-file-write)`: the pin offers no mod-writable config
  file path, so `KeyBindBundleManager.write`/`load` is not reproduced. The JSON
  codec is implemented and tested; wiring it to disk awaits a host surface.
- `blocked(no-client-config-file-write)`: the four `KBClientConfig` options and
  `KeyBindBundleManager.write`/`load` have no mod-writable config path. Only
  `toggleMenu` is reproduced in memory; its persistence is not.
- ~~`blocked(in-game-green: launcher-sdk-assets)`~~ — **CLOSED 2026-12-09**: the
  game builds at pin `11cd443` (`Compiling keybindbundles (1 of 1)`,
  `native-11cd443-3c9762ce5ad8`); the launcher leg was fixed by the repin. It is
  replaced by the input-path wall below.
- `blocked(key-mapping-pre:not-reachable-through-horizon-ctl)`: the takeover's
  in-game assertion needs a physical key press, and `key_mapping_pre` is asked
  only from `WindowEvent::KeyboardInput` while ctl's `key` command runs a separate
  arm with no call to it. Proved 2026-12-09 — see the slice section and
  `ports/_shared/evidence/keybindbundles/repin-11cd443/takeover-input-path-blocker.log`.
  Re-test only at a pin whose ctl can inject window keyboard events.
- `not ported`: mouse hover (`MousePos`), per-entry edit screens, Controlling
  compatibility (no parent), mixins (no mod-facing mixin surface).

## Verification (slice 0.1.1)

- **Gate:** `sdk-gate-0.1.1.log` — `register_gui_layers`, `gui_layer_draw`,
  `screen_key_pressed_pre`, `GuiLayer`/`GuiLayerPlacement`, `DrawContext::fill/
  quad/size/text` all stamped in `ports/_shared/sdk/0a875da/surface.json`; the
  fail-capable oracle is `ctl screenshot PATH` (ctl command reference) plus a
  stdlib PNG decoder (`tools/wedge_counts.py`), the same route `moreoverlays`
  proved at this pin. GATE=PASS.
- **Red, verbatim** (`sdk-test-red.log`): ten `error[E0433]: cannot find type
  `RadialMenu` in this scope` at the four new wedge/toggle tests, ending
  `error: could not compile `keybindbundles` (lib test) due to 10 previous
  errors`, `cargo_exit=101`.
- **Green** (`sdk-test.log`): `test result: ok. 21 passed; 0 failed`,
  `cargo_exit=0`; clippy (`sdk-clippy.log`) 0 warnings, exit 0; `cargo fmt
  --check` (`sdk-fmt.log`) exit 0. Every cargo step through
  `build-slot.sh` forwarded to `AdLf-PC`; no `BUILD_LOCAL=1`.
- **Game:** radial overlay assertions in `ports/_shared/evidence/keybindbundles-e2e/`;
  the three original legs are re-run against 0.1.1 and stay green under
  `check-e2e-logs.py keybindbundles-e2e --strict`.

## 8. Slice 0.1.2 — priority key takeover (pure half done, game half blocked)

**Family:** `KeyMappingUtil.press` / `click` / `release` / `tickHeld` and
`PriorityKeyMapping`, from 0.1.1's §7 gap. The pin's `is_down` answers only for
mod-registered mappings; the **held vanilla key** is read through
`mapping(&str) -> Result<Option<KeyMapping>, _>` (`KeyMapping.down`). Both, plus
`input_key` v2, `set_mapping_down`/`click_mapping` and the cancellable
`key_mapping_pre` hook, are stamped — gate evidence in
`ports/_shared/evidence/keybindbundles/sdk-gate-0.1.2.log`, `GATE=PASS`.

**Red, verbatim** (`sdk-test-red-0.1.2.log`): ten compile errors, e.g.
`error[E0433]: cannot find type `PriorityKeys` in this scope`,
`error[E0425]: cannot find function `takeover_dispatch` in this scope`, ending
`error: could not compile `keybindbundles` (lib test) due to 10 previous errors`,
`cargo_exit=101`.

**Green** (`sdk-test.log`, regenerated after the final build): `running 24 tests`,
`test result: ok. 24 passed; 0 failed`, `cargo_exit=0`; `sdk-fmt-0.1.2.log`
`FMT_CHECK_EXIT:0`; `sdk-clippy-0.1.2.log` `CLIPPY_EXIT:0` with zero warnings;
`sdk-check-0.1.1-held.log` reports 248 API items / 14 hooks, `Made for 0a875da`,
`cargo_exit=0`.

**Pure rule:** `PriorityKeyMapping` (priority `i32::MAX` vs vanilla `0`,
`compare_to`) and `PriorityKeys` (`press`/`click`/`release`/`restore_all`/
`tick_held`, in-memory `set_enabled`) plus `takeover_dispatch`. Glue: an
`is_down` press edge on the R trigger engages the takeover and calls
`set_mapping_down(bookmarked, true)`; `key_mapping_pre` cancels a press of any
bundle mapping and calls `click_mapping(bookmark)`; R release calls
`restore_all`; `/keybindbundles takeover on|off` is the in-memory switch and
turning it off clears the dispatch readout for a clean control leg. `status`
now prints `takeover=… held=N presses=N`.

**Blocked game half — `blocked(in-game-green: launcher-sdk-assets)`:** the
launcher cannot acquire the SDK runtime asset, so no 0.1.2 game binary can be
built and the fail-capable takeover leg has **not** been run. Verbatim launcher
error (three attempts, `game-build-0.1.2*.log`):

```
error: The mod tools for the Nov 20 update were refused: missing SDK assets: runtime-x86_64-unknown-linux-gnu.tar.xz
```

The cached asset is a 155-byte saved HTTP error body and no valid copy exists
on disk; HORIZON_SDK_BASE / offline mode / cache repair do not help. After the
orchestrator reported `bellsandwhistles`' partial offline repair of the
launcher's pinned `prebuilt/{runtime,api}` slices, four more slot-blocking
attempts were made — plain `launcher-game.sh build`, a dedicated
`HORIZON_E2E_INSTANCE=keybindbundles-e2e`, a `.horizon`-free staged folder, and
staged + dedicated instance, and finally the orchestrator's exact plain route
(`eval "$(launcher-game.sh env keybindbundles)"` + `bash launcher-game.sh build
keybindbundles`, no `--port`/`--instance`, `game-build-0.1.2-plain.log`) — and
**every one** still refused with that same verbatim line, even though the
repaired `native/prebuilt/…/{runtime,api}` dirs are present (677 files each).
The package is therefore held at 0.1.1 (not 0.1.2) and quarantined. The
e2e harness in `tools/e2e.sh` is written but **not claimed green**: takeover
off control (`dispatch=-`), R-held + jump press (`dispatch=key.jump`, `presses=1`,
`keybindbundles: takeover key.jump -> key.jump` chat, game-origin `input-log`
key event), R release (`takeover=idle held=0`) and `SELFTEST=1` inversion. The
three pre-existing 0.1.1 gameplay legs stay green under
`e2e-log-audit-0.1.1-held.log`: `logs=3 ok=3 missing-exit=0 bad-exit=0`.

**Package:** version held at **0.1.1** (the last fully verified version) because
the game half is blocked. `keybindbundles.hmod` **30,222 B**, sha256
`d2171ea5c83600e013e3fb08e7d1e03107525f61b690d650701deb5128aefe58`, 12 entries
— **not** the previously held 0.1.1 asset `a9a9d4cb…`; two slot builds are
`cmp`-identical (`sdk-build-sha-a/b.log`). `verify-sdk-package.py` → **1/1**,
including "package matches the tree". Both fits on the full 40-hex shas:
`0a875da91dbb0fdcb7ba8c42c11341aa229af51a` → `0a875da  made for`,
`0b14f8acfd97fa2c750e42795249dcc981178ca4` → `0b14f8a  fits`.

**Deviations:** `PriorityKeyMapping.compareTo` is modelled as an `i32` priority
(the game's own ordering is not a mod-facing surface); `tickHeld` re-asserts
only the bookmarked mapping through the pinned `mapping()` read; the
`takeover on|off` switch is in-memory, and on-disk config persistence remains
`blocked(no-client-config-file-write)`. No upstream defect was found.


## Slice — `triggerKeymappingOnRelease` (2026-12-09, SDK 11cd443)

**Family:** `KBClientConfig.triggerKeymappingOnRelease`, the second of the four
client options §1 lists as unported. Gap line it comes from, §1's own row:
*"client config: `KBClientConfig` (toggleMenu, ignoreInvalidKeyChecks,
clipMouseToMenu, triggerKeymappingOnRelease) — the other three … stay
`blocked(no-client-config-file-write)`"*. The jar's default is **false** (the
ring commits on the press); with the option on, a ring waits for the key's
release before it commits its bookmarked mapping. Only the *in-memory* option is
reproduced; its on-disk persistence stays `blocked(no-client-config-file-write)`
with the other three.

**Re-cut at the campaign pin.** `ports/tools/repin-port.sh keybindbundles --bump
patch --apply` moved `[native] horizon` `0a875da91dbb…` → `11cd4438f756aa5ed…`
and the version to 0.1.2. The tool bumps only `horizon-mod.toml`, so `Cargo.toml`
and the `keybindbundles` package entry in `Cargo.lock` were bumped by hand (a
stale lock is what first made `--locked` fail on the remote box). The staged
`.horizon/sdk` was re-cut and the two retired pin caches removed.

**Manifest diff:**

```diff
 [native]
 game = "26.3"
-horizon = "0a875da91dbb0fdcb7ba8c42c11341aa229af51a"
+horizon = "11cd4438f756aa5ed1fb90802dfde0cf7a9e38be"
 mixins  = "e59da9094f0c2fdda6c627fe9eff22dec6a906f0"   # unchanged
 version = "0.1.1" -> "0.1.2"                            # horizon-mod.toml + Cargo.toml
```

**Gate lines (pin 11cd443, `HORIZON_SDK_BASE` = the local channel):**

```
cargo horizon-mod check
  KeyBind Bundles uses 248 items of the API (… 14 hooks …). Made for 11cd443.
cargo horizon-mod fits --build 11cd4438f756aa5ed1fb90802dfde0cf7a9e38be
  KeyBind Bundles:
  11cd443  made for
cargo test --locked        -> running 28 tests / test result: ok. 28 passed; 0 failed
cargo clippy --all-targets --locked -- -D warnings -> exit 0, zero warnings
cargo fmt --package keybindbundles -- --check      -> exit 0
```

Every cargo step ran through `ports/tools/build-slot.sh` (forwarded to the remote
runner; no `BUILD_LOCAL=1`, no bare cargo, no `--target-dir`).

**Red, verbatim** (`sdk-test-red-release.log`, implementation temporarily removed
so the new tests are the only failing thing):

```
error[E0609]: no field `trigger_on_release` on type `runtime::RadialMenu`
error[E0609]: no field `armed` on type `runtime::RadialMenu`
error[E0599]: no method named `arm` found for struct `runtime::RadialMenu`
error[E0599]: no method named `take_armed` found for struct `runtime::RadialMenu`
```

**Green:** `28 passed; 0 failed` (`sdk-test.log`), clippy `exit 0`
(`sdk-clippy.log`), fmt `exit 0` (`sdk-fmt.log`).

**Pure rule** (`runtime::RadialMenu`): `trigger_on_release: bool` (default
`false`, the jar's) and `armed: Option<String>`. `arm(key)` stores the bookmark
only when the rule is on *and* the ring is open, returning it for the readout;
`take_armed()` spends it once, so a release commits at most one mapping. A
single-entry bundle never reaches `arm` because `press` returns `false` and the
caller dispatches on the press, as before.

**Glue** (`src/lib.rs`): `trigger()` arms instead of committing when the ring
opens under the rule; `client_tick_post`'s release branch takes the arm and calls
`click_mapping`, counting the trigger there. `/keybindbundles trigger-on-release`
toggles the in-memory option, and `status` gained `release=<0|1>`.

**In game — default leg `PASS:` + `EXIT:0`** (`e2e-default.log`). The new leg is
fail-capable on the *trigger count*, not on the sticky `dispatch=` string:

```
status pressed, release=0:   … radial=open release=0 wedge=1 … triggers=3
status released, release=0:  … radial=closed release=0 … triggers=3     (not armed)
trigger-on-release: trigger-on-release=true
status pressed, release=1:   … radial=open release=1 … triggers=3       (deferred)
arm chat: 'keybindbundles: armed key.sprint on release'
status released, release=1:  … radial=closed release=1 … triggers=4     (committed)
release chat: 'keybindbundles: released key.sprint'
```

That the assertion can fail is shown by the counterfactual leg:
`SELFTEST=1` → `FAIL: SELFTEST: the press did not commit, so the deferral
assertion is alive` + `EXIT:1` (`e2e-selftest.log`); under the rule the press
genuinely does not commit, so the inverted expectation fails.

**Package:** `keybindbundles.hmod` **34,173 B**, sha256
`071578b6ffb0179a9ad5fb2800f87d647cdd4e15196caee48494dcc3db810600`,
13 entries, built from the final tree by `cargo horizon-mod build` at 11cd443
and copied to the port root.

**Log gate:** `check-e2e-logs.py keybindbundles --strict` →
`logs=3 ok=3 missing-exit=0 bad-exit=0` (default `PASS`+`EXIT:0`, selftest
`FAIL`+`EXIT:1`, the held 0.1.1 audit log).

**Skills:** superpowers/using-superpowers, test-driven-development,
systematic-debugging, verification-before-completion; BeautifulRust/
rust-best-practices.

### Blocker found and proved: the takeover press is unreachable through `ctl`

Re-verifying §8's held takeover leg cleared its old blocker — the game **builds
at this pin** (`Compiling keybindbundles (1 of 1)`, `native-11cd443-3c9762ce5ad8`),
so `blocked(in-game-green: launcher-sdk-assets)` is **closed**. The in-game
assertion is still red, for a different and now-proved reason:

```
blocked(key-mapping-pre:not-reachable-through-horizon-ctl)
```

`Hooks::key_mapping_pre` is asked only from `WindowEvent::KeyboardInput`
(`crates/horizon-client/src/game.rs:10657` → `key_press_canceled` →
`key_mapping_canceled`, which also early-returns unless `gameplay_has_keyboard`
holds). The ctl `key` command takes an entirely different route
(`game/runtime/control.rs:821`, the `"key"` arm) and its whole arm contains
**zero** calls to `key_mapping_canceled`. Measured in game: `ctl state` keeps
`physical_keys: null` / `keys: null` through a `ctl key space down`, and
`ctl input-log --origin game` stays `{"events":[]}` — an agent key press never
produces a `kind:"key"` event. Not a spelling issue (`key.jump` is bound to
`key.keyboard.space` at `keybinds.rs:16`, and `translated_mappings` matches on
`key.keyboard.space`); both spellings behave identically. Full evidence:
`ports/_shared/evidence/keybindbundles/repin-11cd443/takeover-input-path-blocker.log`.

The takeover's *pure* rule is therefore proven by unit tests only, and its game
half rests on a harness capability this pin does not have. The e2e keeps the leg
behind `TAKEOVER_LEG=0` (default off) rather than deleting it, so it runs again
unchanged if a future pin can inject window keyboard events.

**Second defect found and fixed (0.1.2, from the red run):** the engage path used
to call `set_mapping_down(bookmark, true)` as soon as R went down. That
pre-held the very mapping whose physical press the takeover exists to redirect,
so vanilla suppressed the press and nothing could be taken over (`held=2
presses=0`). `PriorityKeys::press` now only arms; `click` records the redirect and
`preheld()` exposes it, with two new unit tests (`engaging_the_takeover_holds_nothing_until_a_press_arrives`,
`a_taken_over_press_becomes_the_only_held_mapping`). This does not make the leg
pass — the input path above is the wall — but it is the correct rule and it is on
record.

## 7. Next slice

**Family:** `ignoreInvalidKeyChecks` / `clipMouseToMenu` — the remaining two
in-memory `KBClientConfig` options — implemented and proved through the mod's own
readout, so the slice does not depend on a physical key press.

**Exact gap line:** §1's `client config: KBClientConfig (…) — the other three and
all on-disk persistence stay blocked(no-client-config-file-write)`.

**Why it fits the tier:** both are decisions taken inside the mod's own trigger
and entry paths (`ignoreInvalidKeyChecks` governs whether `/keybindbundles key`
accepts a mapping outside the nine the pin's `ClientHost::mapping` answers;
`clipMouseToMenu` governs the ring's mouse bounds). They need only `status`,
`ctl chat` and `ctl ui` — all of which the default leg already drives — so the
in-game assertion is reachable without any input injection, unlike the takeover.

**Concrete `ctl` assertion:** with `ignore-invalid-key-checks` off (default),
`/keybindbundles key Bad not.a.mapping` must be refused and `status` must keep
`entries=` unchanged; after `trigger-on-release`-style toggle
`/keybindbundles ignore-invalid-key-checks` → `status` must read `strict=0`, and
the same `/keybindbundles key Bad not.a.mapping` must now report
`added not.a.mapping to Bad` with `entries=` rising by one, while a following
`/keybindbundles trigger` must report `dispatch=-` and a `notice=` naming the
unknown mapping (it cannot be clicked). `clip-mouse-to-menu` is asserted through
`status clip=1` plus a `ctl ui` read showing the ring's bounds shrink to the
menu disc. `SELFTEST=1` inverts the acceptance assertion and ends `EXIT:1`.

**Not next:** the takeover game half — `blocked(key-mapping-pre:not-reachable-through-horizon-ctl)`
above. Re-test it only at a pin whose ctl can inject `WindowEvent::KeyboardInput`;
re-checking it at every repin without that capability just re-proves the wall.
