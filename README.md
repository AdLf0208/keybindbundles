# KeyBind Bundles for Horizon

A clean-room Rust port of Matyrobbrt's `keybindbundles` 1.5.0 at the campaign
pin (`0a875da91dbb0fdcb7ba8c42c11341aa229af51a` + mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`). Class **client-ui**, tier
**client**, licence **MIT** (rank 0).

## Slice 0.1.0

The two key mappings the jar registers (`Open Key Bindings Screen`, default K;
`Open Bundle radial menu`, default R), the bundle model and its JSON codec, a
mod-owned edit screen with a bundle-name field and Add/Select/Delete buttons,
and the trigger that dispatches the active bundle's bookmarked mapping with the
pin's `click_mapping` API. Everything is driven from `/keybindbundles`:

```
/keybindbundles open | close | status | help
/keybindbundles add NAME
/keybindbundles select NAME
/keybindbundles delete NAME
/keybindbundles key NAME key.jump [TITLE]
/keybindbundles bookmark NAME INDEX
/keybindbundles trigger
```

`status` is the parsed readout: bundle and entry counts, the active bundle, the
last dispatched mapping, the trigger count and the last screen-button notice.

`assets/keybindbundles/lang/` carries the jar's five locale files verbatim
(MIT covers them). No block, item, model, recipe or loot data exists in the jar.

## Not in this slice

The radial menu's rendering, priority key-mapping takeover, the four config
options, disk persistence of the JSON, the key-entry editing screens beyond the
bundle list, and the Controlling compatibility. Each is listed with its gap in
[`notes.md`](notes.md).
