# KeyBind Bundles for Horizon

A clean-room Rust port of Matyrobbrt's `keybindbundles` 1.5.0 at the campaign
pin (`7ec3f5b46c2cd06bff377e8080bffef3e7edff19` + mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`). Class **client-ui**, tier
**client**, licence **MIT** (rank 0).

The two key mappings the jar registers (`Open Key Bindings Screen`, default K;
`Open Bundle radial menu`, default R), the bundle model and its JSON codec, a
mod-owned edit screen with real widgets, a radial overlay whose bookmarked
wedge is highlighted, priority key takeover, and the trigger that dispatches
the active bundle's bookmarked mapping through the pin's `click_mapping` API.
Everything is driven from `/keybindbundles`:

```
/keybindbundles open | close | status | help
/keybindbundles add NAME
/keybindbundles select NAME
/keybindbundles delete NAME
/keybindbundles key NAME key.jump [TITLE]
/keybindbundles bookmark NAME INDEX
/keybindbundles toggle-menu | trigger-on-release
/keybindbundles ignore-invalid-key-checks | clip-mouse-to-menu
/keybindbundles takeover on|off | trigger
```

`status` is the parsed readout: bundle and entry counts, the active bundle, the
last dispatched mapping, the trigger count, the bookmarked entry's title and
icon, and the last screen-button notice.

The edit screen (K) carries a bundle-name field with Add, a mapping field with
Add entry, a title field with Set title, an icon field with Set icon, and
Remove/Move entry plus Select/Delete/New bundle buttons acting on the
bookmarked entry. Delete asks first: the jar's confirmation view shows Confirm
and Cancel, Confirm removes the active bundle and Cancel returns unchanged.
New bundle opens the jar's one-field `EditBoxScreen` dialog
(one text box + Commit); Enter in any text field runs that field's action
(the jar's `EnterEditBox`).
Pick key opens a key-selection overlay offering the nine mappings the pin can
answer (the jar lists every loaded mapping); choosing one fills the mapping
field, so Add entry then stores it. The
icon field is a typed item id: the pin has no autocomplete/search-tree widget,
so the jar's `AutoCompleteEditBox` picker is the recorded deviation. An unknown
id (or air) clears the icon, as the jar's parse-or-AIR fallback does.

`assets/keybindbundles/lang/` carries the jar's five locale files verbatim
(MIT covers them). No block, item, model, recipe or loot data exists in the jar.

## Persistence

The bundle list, the active bundle and the four `KBClientConfig` options
(`toggleMenu`, `triggerKeymappingOnRelease`, `clipMouseToMenu`,
`ignoreInvalidKeyChecks`) are kept in `config/keybindbundles-client.json`, the
mod's registered client config. The file is written on every change and read
back at startup and when it changes on disk, so bundles and options survive a
relaunch.

## Not ported

The physical cursor clamp (`blocked(no-cursor-confinement-api)`), mouse hover,
mixins (no mod-facing mixin surface) and the Controlling compatibility. Each is
listed with its gap in [`notes.md`](notes.md).
