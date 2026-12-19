//! Pure rules for KeyBind Bundles — no `mod_api` or game types here.
//!
//! The artefact's own model (`KeyBindBundle`, `KeyBindBundle$KeyEntry`,
//! `KeyBindBundleManager`, `PriorityKeyMapping`) is a bundle: a UUID, a name, an
//! ordered list of entries (a key-mapping name, a title and an item-icon id) and
//! a bookmark index naming the entry a trigger fires without the radial menu.
//! This module is that model and its rules, unit-tested without a game. The
//! `src/lib.rs` glue only reads the host, calls these functions and writes back.

use std::cmp::Ordering;

/// The mod id and resource namespace.
pub const MOD_ID: &str = "keybindbundles";

/// The client config file the mod registers in the game's `config/` folder
/// (`Config::new(MOD_ID, ConfigKind::Client, ..).file(CONFIG_FILE)`). The jar
/// keeps its bundle list as JSON and its four options in NeoForge's client
/// config; the port keeps both in this one JSON document, which it parses
/// itself (the pin hands a registered config's text to the mod).
pub const CONFIG_FILE: &str = "keybindbundles-client.json";

/// The two key mappings the jar registers (`ModKeyBindBundles`).
pub const OPEN_SCREEN_ID: &str = "open_screen";
pub const OPEN_SCREEN_DEFAULT: &str = "key.keyboard.k";
pub const OPEN_SCREEN_LABEL: &str = "key.keybindbundles.open_screen";
pub const OPEN_RADIAL_ID: &str = "open_radial_menu";
pub const OPEN_RADIAL_DEFAULT: &str = "key.keyboard.r";
pub const OPEN_RADIAL_LABEL: &str = "key.keybindbundles.open_radial_menu";

/// The vanilla mappings `ClientHost::mapping` answers for at this pin (the same
/// nine Controlling measured). A bundle entry's key is one of these names: the
/// jar's `KeyMappingUtil.getByName` resolves a string to a `KeyMapping`, and this
/// pin can only reach mappings the host publishes.
pub const VANILLA_MAPPINGS: [&str; 9] = [
    "key.attack",
    "key.use",
    "key.forward",
    "key.left",
    "key.back",
    "key.right",
    "key.jump",
    "key.sneak",
    "key.sprint",
];

/// Which way a bundle entry moves in the entry order (`KeyBindBundleManager`'s
/// radial-menu tooltips: right click clockwise, shift-right counterclockwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Clockwise,
    CounterClockwise,
}

/// The move direction a screen click's GLFW modifier bits select: bit 1 is
/// shift, and upstream shift+click moves counter-clockwise; anything else
/// (plain click, other modifiers only) moves clockwise.
pub fn direction_for_modifiers(modifiers: u32) -> Direction {
    if modifiers & 1 != 0 {
        Direction::CounterClockwise
    } else {
        Direction::Clockwise
    }
}

/// One entry of a bundle: the mapping name, its title and the item icon id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEntry {
    pub key: String,
    pub title: String,
    pub icon: String,
}

/// A bundle: id, name, ordered entries and the bookmarked entry's index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub id: String,
    pub name: String,
    pub entries: Vec<KeyEntry>,
    pub bookmark: usize,
}

/// The bundle list, owned by the client mod for the whole session.
#[derive(Debug, Clone, Default)]
pub struct Manager {
    bundles: Vec<Bundle>,
    /// The bundle the trigger currently acts on. The jar resolves this from the
    /// physical key held (`KeyBindBundleManager.getBundleName`); slice 1 sets it
    /// explicitly with `select` and defaults it to the first bundle added.
    active: Option<String>,
    /// `KBClientConfig.ignoreInvalidKeyChecks` (jar default false = strict):
    /// when on, entries may name a mapping the pin cannot dispatch.
    ignore_invalid_key_checks: bool,
}

/// Whether `key` is a vanilla mapping the pin lets a mod dispatch. The two keys
/// the mod registers itself are not dispatch targets: they open its screens.
pub fn is_dispatchable(key: &str) -> bool {
    VANILLA_MAPPINGS.contains(&key)
}

/// The mappings the key-selection overlay offers: exactly the nine the pin's
/// `ClientHost::mapping` answers. The jar's overlay lists every loaded
/// `KeyMapping`; this catalogue is the recorded deviation.
pub fn picker_mappings() -> &'static [&'static str] {
    &VANILLA_MAPPINGS
}

/// Resolve a key-selection overlay choice to the mapping it names. Only the
/// offered catalogue resolves; anything else (e.g. `not.a.mapping`) is
/// refused, so the overlay can never fill the mapping field with a key the
/// trigger cannot dispatch.
pub fn pick_mapping(choice: &str) -> Result<&'static str, String> {
    VANILLA_MAPPINGS
        .iter()
        .copied()
        .find(|mapping| *mapping == choice)
        .ok_or_else(|| format!("{choice:?} is not a mapping the pin can dispatch"))
}

/// The overlay a bundle key paints when the bundle has a choice to make.
///
/// The artefact's `RadialKeyMapping.opensRadial` opens `KeybindSelectionOverlay`
/// for a bundle with entries and otherwise fires the bookmark directly; its
/// `RadialMenuRenderer` numbers wedges clockwise from the top and paints the
/// bookmarked one with its `BOOKMARKED` colour. `KBClientConfig.toggleMenu`
/// (default false) makes a press toggle the overlay instead of holding it open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadialMenu {
    /// Whether the overlay is currently painted.
    pub open: bool,
    /// The in-memory `toggleMenu` option. Its on-disk half is blocked at this pin.
    pub toggle: bool,
    /// The in-memory `triggerKeymappingOnRelease` option (jar default false):
    /// a ring waits for the release before it dispatches its bookmark.
    pub trigger_on_release: bool,
    /// The mapping armed for the next release, when `trigger_on_release` holds.
    pub armed: Option<String>,
    /// The in-memory `clipMouseToMenu` option (jar default false). The
    /// physical cursor clamp it names has no SDK surface at this pin; the
    /// option itself is session state like `toggleMenu`.
    pub clip_mouse_to_menu: bool,
}

impl RadialMenu {
    /// Closed, hold-to-open (`toggleMenu = false` in the jar's config spec).
    pub fn new() -> Self {
        Self::default()
    }

    /// Only a bundle with at least two entries has a radial choice; a single
    /// entry is dispatched directly and its trigger paints no overlay.
    pub fn opens(entries: usize) -> bool {
        entries >= 2
    }

    /// The wedge the renderer highlights: the bookmark, valid only for a ring
    /// with more than one entry.
    pub fn highlight(count: usize, bookmark: usize) -> Option<usize> {
        (Self::opens(count) && bookmark < count).then_some(bookmark)
    }

    /// Pressing a bundle key opens (or, with `toggleMenu`, toggles) the ring.
    /// `false` means the trigger should dispatch the bookmark instead.
    pub fn press(&mut self, entries: usize) -> bool {
        if !Self::opens(entries) {
            return false;
        }
        self.open = if self.toggle { !self.open } else { true };
        self.open
    }

    /// Arms the bookmark for the release when `triggerKeymappingOnRelease` is
    /// on. Returns the armed mapping so the glue can report it; `None` when the
    /// option is off (the caller dispatches on the press instead) or the ring
    /// is closed.
    pub fn arm(&mut self, key: &str) -> Option<String> {
        if !self.trigger_on_release || !self.open {
            return None;
        }
        self.armed = Some(key.to_owned());
        self.armed.clone()
    }

    /// Takes the armed mapping at the release, once. A spent arm leaves `None`.
    pub fn take_armed(&mut self) -> Option<String> {
        self.armed.take()
    }

    /// Releasing the key closes a held ring; a toggled ring stays open until a
    /// second press (the jar's toggleMenu comment).
    pub fn release(&mut self) {
        if !self.toggle {
            self.open = false;
        }
    }

    /// A fixed, disjoint sample band for wedge `index` in a ring of `count`
    /// entries, as fractions of the GUI: wedge 0 starts at the top (−90°) and
    /// wedges advance clockwise, as `RadialMenuRenderer.render` does. The e2e
    /// samples these same fractions of the PNG, so the highlight is countable
    /// without depending on the window size.
    pub fn band(index: usize, count: usize) -> Option<[f32; 4]> {
        if !Self::opens(count) || index >= count {
            return None;
        }
        let angle = -90.0 + 360.0 * (index as f32 + 0.5) / count as f32;
        let radians = angle.to_radians();
        let centre_x = 0.5 + radians.cos() * 0.14;
        let centre_y = 0.5 + radians.sin() * 0.14;
        Some([centre_x - 0.03, centre_y - 0.05, 0.06, 0.10])
    }
}

/// The three `KBClientConfig` options the radial overlay keeps; the fourth,
/// `ignoreInvalidKeyChecks`, lives on the manager beside the entries it
/// governs, and all four are persisted in the client config.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClientOptions {
    /// `KBClientConfig.toggleMenu`: a press toggles the ring instead of holding it.
    pub toggle_menu: bool,
    /// `KBClientConfig.triggerKeymappingOnRelease`: a ring commits on release.
    pub trigger_keymapping_on_release: bool,
    /// `KBClientConfig.clipMouseToMenu`: the option behind the (unported) clamp.
    pub clip_mouse_to_menu: bool,
}

impl ClientOptions {
    /// The options the live overlay holds, for serialising.
    pub fn from_radial(radial: &RadialMenu) -> Self {
        Self {
            toggle_menu: radial.toggle,
            trigger_keymapping_on_release: radial.trigger_on_release,
            clip_mouse_to_menu: radial.clip_mouse_to_menu,
        }
    }

    /// Applies decoded options to the live overlay (its open/armed state stays).
    pub fn apply_to(self, radial: &mut RadialMenu) {
        radial.toggle = self.toggle_menu;
        radial.trigger_on_release = self.trigger_keymapping_on_release;
        radial.clip_mouse_to_menu = self.clip_mouse_to_menu;
    }
}

/// The jar's `PriorityKeyMapping`: a gameplay mapping with a priority used by
/// its `compareTo` so a mapping the mod takes over outranks the vanilla one
/// while the bundle key is held. The port keeps that ordering as an `i32`; the
/// game's own comparison is not a mod-facing surface at this pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityKeyMapping {
    /// The vanilla mapping name this priority applies to.
    pub name: String,
    /// Higher wins the physical key, as `compareTo` does in the jar.
    pub priority: i32,
}

impl PriorityKeyMapping {
    /// The ordinary vanilla mapping: a bundle takeover outranks it.
    pub fn vanilla(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            priority: 0,
        }
    }

    /// A taken-over mapping: it wins the physical key for as long as it is held.
    pub fn takeover(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            priority: i32::MAX,
        }
    }

    /// The jar's `compareTo`: the higher priority takes the physical key.
    pub fn compare_to(&self, other: &Self) -> Ordering {
        self.priority.cmp(&other.priority)
    }
}

/// `KeyMappingUtil`'s held mappings for the active bundle. While the trigger
/// key is held the mod takes over these vanilla mappings (`press`), redirects a
/// physical press of any of them to the bookmarked one (`click`), keeps them
/// down (`tickHeld`) and gives them all back on release (`release`/`restoreAll`).
#[derive(Debug, Clone)]
pub struct PriorityKeys {
    engaged: bool,
    enabled: bool,
    held: Vec<String>,
    bookmark: usize,
    presses: usize,
    /// The mappings the glue currently holds down on the game's behalf. Empty
    /// on engage: pre-holding the bookmark suppressed the very physical press
    /// the takeover exists to redirect.
    preheld: Vec<String>,
}

impl Default for PriorityKeys {
    fn default() -> Self {
        Self::new()
    }
}

impl PriorityKeys {
    /// Idle, takeover enabled (the jar's default).
    pub fn new() -> Self {
        Self {
            engaged: false,
            enabled: true,
            held: Vec::new(),
            bookmark: 0,
            presses: 0,
            preheld: Vec::new(),
        }
    }

    /// `KeyMappingUtil.press`: take over the bundle's mappings. Returns the
    /// bookmarked mapping the glue holds down, if the bundle has any entries.
    pub fn press(&mut self, keys: &[String], bookmark: usize) -> Option<String> {
        self.engaged = self.enabled && !keys.is_empty();
        self.held = keys.to_vec();
        self.bookmark = bookmark.min(keys.len().saturating_sub(1));
        self.preheld.clear();
        self.pressed_key().map(str::to_owned)
    }

    /// `KeyMappingUtil.click`: a physical press of one of the held mappings is
    /// redirected to the bookmarked mapping, which outranks the vanilla one.
    pub fn click(&mut self, mapping: &str) -> Option<PriorityKeyMapping> {
        let target = takeover_dispatch(self, mapping)?;
        self.presses += 1;
        if !self.preheld.contains(&target) {
            self.preheld.push(target.clone());
        }
        Some(PriorityKeyMapping::takeover(&target))
    }

    /// `KeyMappingUtil.release`: the trigger is up; every held mapping is
    /// restored to vanilla and returned so the glue can let them go.
    pub fn release(&mut self) -> Vec<String> {
        self.restore_all()
    }

    /// `KeyMappingUtil.restoreAll`: end the takeover and name the mappings the
    /// glue must release.
    pub fn restore_all(&mut self) -> Vec<String> {
        self.engaged = false;
        self.preheld.clear();
        std::mem::take(&mut self.held)
    }

    /// `KeyMappingUtil.tickHeld`: how many mappings the takeover still holds.
    pub fn tick_held(&self) -> usize {
        if self.engaged { self.held.len() } else { 0 }
    }

    /// The mappings the glue is holding down right now (`press` holds nothing;
    /// a taken-over `click` holds its redirect). Release lets them go.
    pub fn preheld(&self) -> Vec<String> {
        self.preheld.clone()
    }

    /// The mappings currently held, for the glue's tick and release paths.
    pub fn held_keys(&self) -> &[String] {
        &self.held
    }

    /// The bookmarked mapping the takeover pressed down (`press` returns the
    /// same name); the glue re-asserts just this one on `tickHeld`.
    pub fn pressed_key(&self) -> Option<&str> {
        self.held.get(self.bookmark).map(String::as_str)
    }

    /// Whether a physical press is currently taken over.
    pub fn engaged(&self) -> bool {
        self.engaged && self.enabled
    }

    /// The in-memory takeover switch (`/keybindbundles takeover on|off`).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// How many physical presses have been taken over this session.
    pub fn presses(&self) -> usize {
        self.presses
    }

    /// Turning the takeover off releases every mapping it held.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.engaged = false;
        }
    }
}

/// The takeover dispatch rule. A press of a mapping in the active bundle while
/// its trigger is held is redirected to the bookmarked mapping; every other
/// press, and every press after the takeover is disabled or released, is left
/// to vanilla (`None`). This is the pure decision the in-game assertion pins.
pub fn takeover_dispatch(keys: &PriorityKeys, mapping: &str) -> Option<String> {
    if !keys.engaged() || !keys.held.iter().any(|key| key == mapping) {
        return None;
    }
    keys.held.get(keys.bookmark).cloned()
}

/// A deterministic 128-bit id. The jar stores a random `UUID`; R9 forbids a
/// `uuid` crate, so the port derives a stable two-word id from the name and the
/// bundle's sequence number instead. It is unique within the manager and stable
/// across a JSON round trip (recorded as a deviation in `notes.md`).
fn bundle_id(name: &str, sequence: u64) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in name.bytes().chain(sequence.to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}-{sequence:016x}")
}

impl Manager {
    /// An empty bundle list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every bundle, in creation order.
    pub fn bundles(&self) -> &[Bundle] {
        &self.bundles
    }

    fn bundle(&self, id: &str) -> Option<&Bundle> {
        self.bundles.iter().find(|bundle| bundle.id == id)
    }

    fn bundle_mut(&mut self, id: &str) -> Option<&mut Bundle> {
        self.bundles.iter_mut().find(|bundle| bundle.id == id)
    }

    /// Add a bundle by name. An empty or duplicate name is refused: the jar
    /// labels key mappings by bundle name, so a duplicate would be ambiguous.
    pub fn add(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a bundle name cannot be empty".to_owned());
        }
        if self.bundles.iter().any(|bundle| bundle.name == name) {
            return Err(format!("a bundle named {name:?} already exists"));
        }
        let id = bundle_id(name, self.bundles.len() as u64 + 1);
        self.bundles.push(Bundle {
            id: id.clone(),
            name: name.to_owned(),
            entries: Vec::new(),
            bookmark: 0,
        });
        if self.active.is_none() {
            self.active = Some(id.clone());
        }
        Ok(id)
    }

    /// Delete a bundle by id. `false` for an id the manager does not hold.
    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.bundles.len();
        self.bundles.retain(|bundle| bundle.id != id);
        let removed = self.bundles.len() != before;
        if removed && self.active.as_deref() == Some(id) {
            self.active = self.bundles.last().map(|bundle| bundle.id.clone());
        }
        removed
    }

    /// Make a bundle active, naming it by id or by name.
    pub fn select(&mut self, id_or_name: &str) -> bool {
        let found = self
            .bundles
            .iter()
            .find(|bundle| bundle.id == id_or_name || bundle.name == id_or_name)
            .map(|bundle| bundle.id.clone());
        let ok = found.is_some();
        if let Some(id) = found {
            self.active = Some(id);
        }
        ok
    }

    /// The bundle the trigger acts on.
    pub fn active(&self) -> Option<&Bundle> {
        let id = self.active.as_deref()?;
        self.bundle(id)
    }

    /// The in-memory `ignoreInvalidKeyChecks` option (jar default false).
    pub fn ignore_invalid_key_checks(&self) -> bool {
        self.ignore_invalid_key_checks
    }

    /// Set the in-memory `ignoreInvalidKeyChecks` option.
    pub fn set_ignore_invalid_key_checks(&mut self, ignore: bool) {
        self.ignore_invalid_key_checks = ignore;
    }

    /// Append an entry. Its key must name a mapping the pin publishes, unless
    /// `ignoreInvalidKeyChecks` is on, in which case an unreachable mapping is
    /// stored and a later trigger discovers it cannot be clicked. A bundle
    /// cannot hold the same mapping twice (two bindings of one physical key
    /// would make the radial choice ambiguous), and an empty name never lands.
    pub fn add_entry(
        &mut self,
        id: &str,
        key: &str,
        title: &str,
        icon: &str,
    ) -> Result<(), String> {
        if key.is_empty() {
            return Err("a mapping name cannot be empty".to_owned());
        }
        if !self.ignore_invalid_key_checks && !is_dispatchable(key) {
            return Err(format!("{key:?} is not a mapping the pin can dispatch"));
        }
        let bundle = self
            .bundle_mut(id)
            .ok_or_else(|| format!("unknown bundle {id:?}"))?;
        if bundle.entries.iter().any(|entry| entry.key == key) {
            return Err(format!("{key:?} is already in bundle {:?}", bundle.name));
        }
        bundle.entries.push(KeyEntry {
            key: key.to_owned(),
            title: title.to_owned(),
            icon: icon.to_owned(),
        });
        Ok(())
    }

    /// The edit-screen add route: append the typed mapping name to the active
    /// bundle, with the title defaulting to the name itself and the stone
    /// icon the command route uses. Returns the stored mapping name. The
    /// strict/lenient rule is `add_entry`'s, so a refusal adds nothing.
    pub fn add_entry_to_active(&mut self, key: &str) -> Result<String, String> {
        let key = key.trim();
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        self.add_entry(&id, key, key, "minecraft:stone")?;
        Ok(key.to_owned())
    }

    /// The edit-screen Remove route: delete the active bundle's bookmarked
    /// entry (upstream shift-click on that entry), returning its mapping
    /// name. `remove_entry` clamps a dangling bookmark to the new last
    /// index (saturating at 0 for an emptied bundle).
    pub fn remove_bookmarked_from_active(&mut self) -> Result<String, String> {
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let bundle = self
            .bundle(&id)
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let removed = bundle
            .entries
            .get(bundle.bookmark)
            .map(|entry| entry.key.clone())
            .ok_or_else(|| "no entry to remove".to_owned())?;
        if !self.remove_entry(&id, bundle.bookmark) {
            return Err("no entry to remove".to_owned());
        }
        Ok(removed)
    }

    /// The edit-screen title route (upstream `EditKeyScreen.onClose`):
    /// replace the active bundle's bookmarked entry title, keeping its
    /// mapping key immutable. Returns the entry's key for the notice.
    /// An empty (trimmed) title is refused and changes nothing.
    pub fn set_bookmarked_title_in_active(&mut self, title: &str) -> Result<String, String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("a title cannot be empty".to_owned());
        }
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let bundle = self
            .bundle_mut(&id)
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let entry = bundle
            .entries
            .get_mut(bundle.bookmark)
            .ok_or_else(|| "no entry to title".to_owned())?;
        entry.title = title.to_owned();
        Ok(entry.key.clone())
    }

    /// The edit-screen icon route (upstream `EditKeyScreen.onClose`):
    /// replace the active bundle's bookmarked entry icon, keeping its
    /// mapping key and title immutable. `None`, an empty id or air clears
    /// the icon (the jar's parse-or-AIR fallback). Returns the entry's key
    /// for the notice.
    pub fn set_bookmarked_icon_in_active(&mut self, icon: Option<&str>) -> Result<String, String> {
        let icon = icon
            .map(str::trim)
            .filter(|id| !id.is_empty() && *id != "minecraft:air" && *id != "air");
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let bundle = self
            .bundle_mut(&id)
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let entry = bundle
            .entries
            .get_mut(bundle.bookmark)
            .ok_or_else(|| "no entry to icon".to_owned())?;
        entry.icon = icon.unwrap_or_default().to_owned();
        Ok(entry.key.clone())
    }

    /// The edit-screen Move route, clockwise: see
    /// `move_bookmarked_in_active`.
    pub fn move_bookmarked_clockwise_in_active(&mut self) -> Result<String, String> {
        self.move_bookmarked_in_active(Direction::Clockwise)
    }

    /// The edit-screen Move route: swap the active bundle's bookmarked entry
    /// one step in `direction` (upstream right-click clockwise, shift+right
    /// counter-clockwise). The bookmark follows its entry (the port's
    /// `move_entry` rule). Returns the moved mapping name; a bundle with
    /// fewer than two entries refuses.
    pub fn move_bookmarked_in_active(&mut self, direction: Direction) -> Result<String, String> {
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let bundle = self
            .bundle(&id)
            .ok_or_else(|| "no bundle selected".to_owned())?;
        if bundle.entries.len() < 2 {
            return Err("no entry to move".to_owned());
        }
        let moved = bundle
            .entries
            .get(bundle.bookmark)
            .map(|entry| entry.key.clone())
            .ok_or_else(|| "no entry to move".to_owned())?;
        if !self.move_entry(&id, bundle.bookmark, direction) {
            return Err("no entry to move".to_owned());
        }
        Ok(moved)
    }

    /// Remove an entry, keeping the bookmark in range.
    pub fn remove_entry(&mut self, id: &str, index: usize) -> bool {
        let Some(bundle) = self.bundle_mut(id) else {
            return false;
        };
        if index >= bundle.entries.len() {
            return false;
        }
        bundle.entries.remove(index);
        if bundle.bookmark >= bundle.entries.len() {
            bundle.bookmark = bundle.entries.len().saturating_sub(1);
        }
        true
    }

    /// Move an entry one place around the bundle's ring. The bookmark follows
    /// its entry, so a trigger keeps firing the same mapping after a reorder.
    pub fn move_entry(&mut self, id: &str, index: usize, direction: Direction) -> bool {
        let Some(bundle) = self.bundle_mut(id) else {
            return false;
        };
        let len = bundle.entries.len();
        if len < 2 || index >= len {
            return false;
        }
        let other = match direction {
            Direction::Clockwise => (index + 1) % len,
            Direction::CounterClockwise => (index + len - 1) % len,
        };
        bundle.entries.swap(index, other);
        if bundle.bookmark == index {
            bundle.bookmark = other;
        } else if bundle.bookmark == other {
            bundle.bookmark = index;
        }
        true
    }

    /// Set the entry a trigger fires without the radial menu.
    pub fn bookmark(&mut self, id: &str, index: usize) -> bool {
        let Some(bundle) = self.bundle_mut(id) else {
            return false;
        };
        if index >= bundle.entries.len() {
            return false;
        }
        bundle.bookmark = index;
        true
    }

    /// The entry a trigger fires, if the bundle has one.
    pub fn bookmarked(&self, id: &str) -> Option<&KeyEntry> {
        let bundle = self.bundle(id)?;
        bundle.entries.get(bundle.bookmark)
    }

    /// The mapping keys of a bundle, in the ring's order.
    pub fn entry_keys(&self, id: &str) -> Vec<String> {
        self.bundle(id)
            .map(|bundle| {
                bundle
                    .entries
                    .iter()
                    .map(|entry| entry.key.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The name of the bundle holding `key` (`KeyBindBundleManager.getBundleName`),
    /// used as the dynamic label of the created key mapping.
    pub fn name_of_key(&self, key: &str) -> Option<&str> {
        self.bundles
            .iter()
            .find(|bundle| bundle.entries.iter().any(|entry| entry.key == key))
            .map(|bundle| bundle.name.as_str())
    }

    /// The parsed readout `/keybindbundles status` prints.
    pub fn status_line(&self) -> String {
        let entries: usize = self.bundles.iter().map(|bundle| bundle.entries.len()).sum();
        let selected = self.active().map_or("-", |bundle| bundle.name.as_str());
        format!(
            "{MOD_ID}: bundles={} entries={} selected={selected}",
            self.bundles.len(),
            entries
        )
    }

    /// Serialise the bundle list in the jar's codec shape (id, name, entries,
    /// bookmark). Written and read by the small strict JSON codec below.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"bundles\":");
        self.push_bundles(&mut out);
        out.push('}');
        out
    }

    /// Append the jar's bundle array (id, name, entries, bookmark) to `out`.
    /// Shared by the jar codec and the client config so the bundle shape has
    /// one writer.
    fn push_bundles(&self, out: &mut String) {
        out.push('[');
        for (i, bundle) in self.bundles.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            push_json_string(out, &bundle.id);
            out.push_str(",\"name\":");
            push_json_string(out, &bundle.name);
            out.push_str(",\"entries\":[");
            for (j, entry) in bundle.entries.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                out.push_str("{\"key\":");
                push_json_string(out, &entry.key);
                out.push_str(",\"title\":");
                push_json_string(out, &entry.title);
                out.push_str(",\"icon\":");
                push_json_string(out, &entry.icon);
                out.push('}');
            }
            out.push_str("],\"bookmark\":");
            out.push_str(&bundle.bookmark.to_string());
            out.push('}');
        }
        out.push(']');
    }

    /// Decode a bundle list written by [`Self::to_json`]. Any other shape is an
    /// error rather than a half-built manager: a malformed file must not silently
    /// drop the player's bundles.
    pub fn from_json(input: &str) -> Result<Self, String> {
        let value = parse_json_document(input)?;
        let root = value.as_object().ok_or("the root is not an object")?;
        if root.len() != 1 || root[0].0 != "bundles" {
            return Err("the root must hold only a bundles array".to_owned());
        }
        let bundles = parse_bundles(root[0].1.as_array().ok_or("bundles is not an array")?)?;
        Ok(Self {
            active: bundles.last().map(|bundle| bundle.id.clone()),
            bundles,
            ignore_invalid_key_checks: false,
        })
    }
}

/// The jar's `EditBoxScreen`: a one-field dialog with a Done button, opened
/// from the edit screen. Its only use in the artefact creates a new key bundle
/// from the typed name (`KeyBindListModification` opens it with the callback
/// that calls `KeyBindBundleManager.add`), so a commit goes through the
/// manager's own add rule and the dialog closes only on success: a refused
/// name stays editable.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NameEditor {
    open: bool,
}

impl NameEditor {
    /// A closed dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the dialog is showing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the dialog (the edit screen's New bundle action).
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Closes it without committing (Escape).
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Commit the typed name as a new bundle, the jar's `EditBoxScreen`
    /// callback. Closes on success and returns the stored name; a refusal
    /// (empty or duplicate) leaves the dialog open and the manager unchanged.
    pub fn commit(&mut self, manager: &mut Manager, text: &str) -> Result<String, String> {
        if !self.open {
            return Err("the edit box is closed".to_owned());
        }
        manager.add(text)?;
        self.open = false;
        Ok(text.trim().to_owned())
    }
}

/// The jar's `ConfirmScreen` for deleting a bundle: the edit screen's cross
/// button captures the bundle it was opened for, Confirm deletes exactly that
/// bundle and Cancel returns to the edit screen keeping it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DeleteConfirm {
    /// The (id, name) pair captured when the dialog opened.
    target: Option<(String, String)>,
}

impl DeleteConfirm {
    /// A closed confirmation.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the dialog is showing.
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }

    /// The bundle name the open dialog asks about.
    pub fn target_name(&self) -> Option<&str> {
        self.target.as_ref().map(|(_, name)| name.as_str())
    }

    /// Opens the dialog for the active bundle (the jar's cross button on the
    /// edited bundle) and returns the name it asks about; `None` when no
    /// bundle is active, leaving the dialog closed.
    pub fn open(&mut self, manager: &Manager) -> Option<String> {
        let bundle = manager.active()?;
        self.target = Some((bundle.id.clone(), bundle.name.clone()));
        Some(bundle.name.clone())
    }

    /// The jar's Cancel callback: back to the edit screen, bundle kept.
    pub fn cancel(&mut self) {
        self.target = None;
    }

    /// The jar's Confirm callback: delete the captured bundle and close.
    /// A closed dialog, or a bundle already gone, is a refusal.
    pub fn confirm(&mut self, manager: &mut Manager) -> Result<String, String> {
        let (id, name) = self
            .target
            .as_ref()
            .ok_or_else(|| "no delete to confirm".to_owned())?
            .clone();
        if !manager.delete(&id) {
            return Err(format!("no bundle {name:?}"));
        }
        self.target = None;
        Ok(name)
    }
}

/// Decode the jar's bundle array: every bundle carries exactly id, name,
/// entries and bookmark; every entry exactly key, title and icon.
fn parse_bundles(items: &[Json]) -> Result<Vec<Bundle>, String> {
    let mut bundles = Vec::with_capacity(items.len());
    for item in items {
        let fields = item.as_object().ok_or("a bundle is not an object")?;
        if fields.len() != 4 {
            return Err("a bundle needs id, name, entries and bookmark".to_owned());
        }
        let mut id = None;
        let mut name = None;
        let mut entries = None;
        let mut bookmark = None;
        for (key, value) in fields {
            match key.as_str() {
                "id" => id = Some(value.as_string().ok_or("id is not a string")?),
                "name" => name = Some(value.as_string().ok_or("name is not a string")?),
                "entries" => entries = Some(value.as_array().ok_or("entries is not an array")?),
                "bookmark" => bookmark = Some(value.as_number().ok_or("bookmark is not a number")?),
                other => return Err(format!("unknown bundle field {other:?}")),
            }
        }
        let entries = entries.ok_or("a bundle has no entries")?;
        let mut key_entries = Vec::with_capacity(entries.len());
        for entry in entries {
            let fields = entry.as_object().ok_or("an entry is not an object")?;
            if fields.len() != 3 {
                return Err("an entry needs key, title and icon".to_owned());
            }
            let mut key = None;
            let mut title = None;
            let mut icon = None;
            for (field, value) in fields {
                match field.as_str() {
                    "key" => key = Some(value.as_string().ok_or("key is not a string")?),
                    "title" => title = Some(value.as_string().ok_or("title is not a string")?),
                    "icon" => icon = Some(value.as_string().ok_or("icon is not a string")?),
                    other => return Err(format!("unknown entry field {other:?}")),
                }
            }
            key_entries.push(KeyEntry {
                key: key.ok_or("an entry has no key")?.to_owned(),
                title: title.ok_or("an entry has no title")?.to_owned(),
                icon: icon.ok_or("an entry has no icon")?.to_owned(),
            });
        }
        bundles.push(Bundle {
            id: id.ok_or("a bundle has no id")?.to_owned(),
            name: name.ok_or("a bundle has no name")?.to_owned(),
            entries: key_entries,
            bookmark: bookmark.ok_or("a bundle has no bookmark")? as usize,
        });
    }
    Ok(bundles)
}

/// Serialise the persisted client state: the jar's bundle list, the active
/// bundle's id and the four `KBClientConfig` options. Deterministic, so the
/// glue writes the file only when this text differs from the last one.
pub fn config_to_json(manager: &Manager, radial: &RadialMenu) -> String {
    let bool_text = |value: bool| if value { "true" } else { "false" };
    let mut out = String::from("{\"active\":");
    match manager.active.as_deref() {
        Some(id) => push_json_string(&mut out, id),
        None => out.push_str("null"),
    }
    out.push_str(",\"bundles\":");
    manager.push_bundles(&mut out);
    let options = ClientOptions::from_radial(radial);
    out.push_str(",\"options\":{\"clip_mouse_to_menu\":");
    out.push_str(bool_text(options.clip_mouse_to_menu));
    out.push_str(",\"ignore_invalid_key_checks\":");
    out.push_str(bool_text(manager.ignore_invalid_key_checks));
    out.push_str(",\"toggle_menu\":");
    out.push_str(bool_text(options.toggle_menu));
    out.push_str(",\"trigger_keymapping_on_release\":");
    out.push_str(bool_text(options.trigger_keymapping_on_release));
    out.push_str("}}");
    out
}

/// Decode a client config written by [`config_to_json`]. The jar's
/// bundles-only document is accepted too (its options keep their defaults),
/// so a file the jar's codec could have written still loads. A malformed
/// document is an error, never a half-applied state.
pub fn config_from_json(input: &str) -> Result<(Manager, ClientOptions), String> {
    let value = parse_json_document(input)?;
    let root = value
        .as_object()
        .ok_or("the config root is not an object")?;
    let mut bundles_value = None;
    let mut active = None;
    let mut options_fields = None;
    for (key, value) in root {
        match key.as_str() {
            "bundles" => bundles_value = Some(value),
            "active" => active = Some(value),
            "options" => {
                options_fields = Some(value.as_object().ok_or("options is not an object")?)
            }
            other => return Err(format!("unknown config field {other:?}")),
        }
    }
    let active = match active {
        None | Some(Json::Null) => None,
        Some(value) => {
            let text = value.as_string().ok_or("active is not a string or null")?;
            Some(text.to_owned())
        }
    };
    let mut options = ClientOptions::default();
    let mut ignore_invalid_key_checks = false;
    for (key, value) in options_fields.unwrap_or_default() {
        let flag = value
            .as_bool()
            .ok_or_else(|| format!("option {key:?} is not a boolean"))?;
        match key.as_str() {
            "toggle_menu" => options.toggle_menu = flag,
            "trigger_keymapping_on_release" => options.trigger_keymapping_on_release = flag,
            "clip_mouse_to_menu" => options.clip_mouse_to_menu = flag,
            "ignore_invalid_key_checks" => ignore_invalid_key_checks = flag,
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    let bundles = match bundles_value {
        Some(value) => parse_bundles(value.as_array().ok_or("bundles is not an array")?)?,
        None => Vec::new(),
    };
    let mut manager = Manager {
        active: None,
        bundles,
        ignore_invalid_key_checks,
    };
    // A saved active id that no bundle carries falls back to the last bundle,
    // as the jar's load does; an empty list has none.
    manager.active = active
        .filter(|id| manager.bundles.iter().any(|bundle| &bundle.id == id))
        .or_else(|| manager.bundles.last().map(|bundle| bundle.id.clone()));
    Ok((manager, options))
}

/// Parse one whole JSON document, refusing trailing bytes.
fn parse_json_document(input: &str) -> Result<Json, String> {
    let mut parser = JsonParser::new(input);
    let value = parser.value()?;
    parser.space();
    if parser.pos != parser.src.len() {
        return Err("trailing bytes after the document".to_owned());
    }
    Ok(value)
}

/// Append a JSON string with the four escapes the codec emits.
fn push_json_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The smallest strict JSON reader that accepts only what this module's
/// writers (`to_json`, `config_to_json`) emit.
#[derive(Debug)]
enum Json {
    Str(String),
    Num(u64),
    Bool(bool),
    Null,
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn as_string(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }
    fn as_number(&self) -> Option<u64> {
        match self {
            Self::Num(number) => Some(*number),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(*flag),
            _ => None,
        }
    }
    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Self::Arr(items) => Some(items),
            _ => None,
        }
    }
    fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Self::Obj(fields) => Some(fields),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
        }
    }

    fn space(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn take(&mut self, byte: u8) -> Result<(), String> {
        if self.src.get(self.pos) == Some(&byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected {:?} at byte {}", byte as char, self.pos))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.space();
        match self.src.get(self.pos).copied() {
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b'[') => {
                self.take(b'[')?;
                let mut items = Vec::new();
                self.space();
                if self.src.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    match self.src.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b']') => {
                            self.pos += 1;
                            return Ok(Json::Arr(items));
                        }
                        _ => return Err(format!("bad array at byte {}", self.pos)),
                    }
                }
            }
            Some(b'{') => {
                self.take(b'{')?;
                let mut fields = Vec::new();
                self.space();
                if self.src.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    return Ok(Json::Obj(fields));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.space();
                    self.take(b':')?;
                    let value = self.value()?;
                    fields.push((key, value));
                    self.space();
                    match self.src.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b'}') => {
                            self.pos += 1;
                            return Ok(Json::Obj(fields));
                        }
                        _ => return Err(format!("bad object at byte {}", self.pos)),
                    }
                }
            }
            Some(b'0'..=b'9') => {
                let start = self.pos;
                while self
                    .src
                    .get(self.pos)
                    .is_some_and(|byte| byte.is_ascii_digit())
                {
                    self.pos += 1;
                }
                let text = std::str::from_utf8(&self.src[start..self.pos])
                    .map_err(|_| "bad number".to_owned())?;
                text.parse::<u64>()
                    .map(Json::Num)
                    .map_err(|_| "bad number".to_owned())
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            _ => Err(format!("unexpected byte at {}", self.pos)),
        }
    }

    /// Consume one fixed word (`true`/`false`/`null`).
    fn literal(&mut self, text: &str) -> Result<(), String> {
        if self.src[self.pos..].starts_with(text.as_bytes()) {
            self.pos += text.len();
            Ok(())
        } else {
            Err(format!("unexpected byte at {}", self.pos))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.take(b'"')?;
        // Collect bytes, not chars: a player's bundle name may hold any UTF-8,
        // and an escape has to be re-encoded as UTF-8 before it joins the text.
        let mut bytes: Vec<u8> = Vec::new();
        while let Some(&byte) = self.src.get(self.pos) {
            self.pos += 1;
            match byte {
                b'"' => {
                    return String::from_utf8(bytes)
                        .map_err(|_| "bad UTF-8 in a string".to_owned());
                }
                b'\\' => {
                    let escaped = *self.src.get(self.pos).ok_or("dangling escape")?;
                    self.pos += 1;
                    match escaped {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'u' => {
                            let end = self.pos + 4;
                            if end > self.src.len() {
                                return Err("short unicode escape".to_owned());
                            }
                            let digits = std::str::from_utf8(&self.src[self.pos..end])
                                .map_err(|_| "bad unicode escape".to_owned())?;
                            let code = u32::from_str_radix(digits, 16)
                                .map_err(|_| "bad unicode escape".to_owned())?;
                            let ch = char::from_u32(code).ok_or("bad unicode scalar")?;
                            let mut buf = [0u8; 4];
                            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            self.pos = end;
                        }
                        _ => return Err("unknown escape".to_owned()),
                    }
                }
                other => bytes.push(other),
            }
        }
        Err("unterminated JSON string".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_one() -> Manager {
        let mut m = Manager::new();
        m.add("Build").expect("a fresh bundle is accepted");
        m
    }

    fn id(m: &Manager) -> String {
        m.bundles()[0].id.clone()
    }

    #[test]
    fn a_fresh_manager_is_empty() {
        let m = Manager::new();
        assert_eq!(m.bundles().len(), 0);
        assert_eq!(
            m.status_line(),
            "keybindbundles: bundles=0 entries=0 selected=-"
        );
    }

    #[test]
    fn adding_a_bundle_gives_it_a_unique_id_and_no_entries() {
        let mut m = with_one();
        let first = id(&m);
        assert_eq!(m.bundles().len(), 1);
        assert_eq!(m.bundles()[0].name, "Build");
        assert!(m.bundles()[0].entries.is_empty());
        assert_eq!(m.bundles()[0].bookmark, 0);
        m.add("Mine").expect("a second bundle is accepted");
        assert_ne!(m.bundles()[1].id, first);
    }

    #[test]
    fn a_duplicate_bundle_name_is_refused() {
        let mut m = with_one();
        assert!(m.add("Build").is_err());
        assert_eq!(m.bundles().len(), 1);
    }

    #[test]
    fn deleting_a_bundle_removes_it_and_an_unknown_id_is_a_no_op() {
        let mut m = with_one();
        let bundle_id = id(&m);
        assert!(m.delete(&bundle_id));
        assert!(m.bundles().is_empty());
        assert!(!m.delete(&bundle_id));
    }

    #[test]
    fn an_entry_needs_a_mapping_the_pin_can_reach() {
        let mut m = with_one();
        let bundle_id = id(&m);
        assert!(
            m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
                .is_ok()
        );
        assert!(
            m.add_entry(&bundle_id, "key.nope", "Nope", "minecraft:stone")
                .is_err()
        );
        assert_eq!(m.bundles()[0].entries.len(), 1);
    }

    #[test]
    fn a_bundle_cannot_hold_the_same_mapping_twice() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("first entry");
        assert!(
            m.add_entry(&bundle_id, "key.jump", "Again", "minecraft:dirt")
                .is_err()
        );
        assert_eq!(m.bundles()[0].entries.len(), 1);
    }

    #[test]
    fn the_bookmark_names_the_entry_a_trigger_fires() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("first");
        m.add_entry(&bundle_id, "key.sprint", "Sprint", "minecraft:feather")
            .expect("second");
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.jump")
        );
        assert!(m.bookmark(&bundle_id, 1));
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.sprint")
        );
        assert!(!m.bookmark(&bundle_id, 9));
    }

    #[test]
    fn removing_the_bookmarked_entry_falls_back_into_range() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("first");
        m.add_entry(&bundle_id, "key.sprint", "Sprint", "minecraft:feather")
            .expect("second");
        m.bookmark(&bundle_id, 1);
        assert!(m.remove_entry(&bundle_id, 1));
        assert_eq!(m.bundles()[0].bookmark, 0);
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.jump")
        );
    }

    #[test]
    fn moving_an_entry_rotates_it_clockwise_and_counterclockwise() {
        let mut m = with_one();
        let bundle_id = id(&m);
        for key in ["key.jump", "key.sprint", "key.sneak"] {
            m.add_entry(&bundle_id, key, key, "minecraft:stone")
                .expect("entry");
        }
        m.move_entry(&bundle_id, 0, Direction::Clockwise);
        assert_eq!(
            m.entry_keys(&bundle_id),
            vec!["key.sprint", "key.jump", "key.sneak"]
        );
        m.move_entry(&bundle_id, 1, Direction::CounterClockwise);
        assert_eq!(
            m.entry_keys(&bundle_id),
            vec!["key.jump", "key.sprint", "key.sneak"]
        );
    }

    #[test]
    fn the_bookmark_follows_its_entry_when_it_moves() {
        let mut m = with_one();
        let bundle_id = id(&m);
        for key in ["key.jump", "key.sprint", "key.sneak"] {
            m.add_entry(&bundle_id, key, key, "minecraft:stone")
                .expect("entry");
        }
        m.bookmark(&bundle_id, 0);
        m.move_entry(&bundle_id, 0, Direction::Clockwise);
        assert_eq!(m.bundles()[0].bookmark, 1);
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.jump")
        );
    }

    #[test]
    fn get_bundle_name_finds_the_bundle_holding_a_mapping() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("entry");
        assert_eq!(m.name_of_key("key.jump"), Some("Build"));
        assert_eq!(m.name_of_key("key.sprint"), None);
    }

    #[test]
    fn the_status_line_counts_bundles_entries_and_the_selection() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("entry");
        assert_eq!(
            m.status_line(),
            "keybindbundles: bundles=1 entries=1 selected=Build"
        );
    }

    #[test]
    fn selecting_a_bundle_changes_the_trigger_target() {
        let mut m = with_one();
        let first = id(&m);
        m.add("Mine").expect("second bundle");
        assert_eq!(m.active().map(|b| b.name.as_str()), Some("Build"));
        assert!(m.select("Mine"));
        assert_eq!(m.active().map(|b| b.name.as_str()), Some("Mine"));
        assert!(!m.select("Nope"));
        assert_eq!(m.active().map(|b| b.name.as_str()), Some("Mine"));
        assert!(m.delete(&first));
    }

    #[test]
    fn json_round_trips_the_whole_bundle_list() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("entry");
        m.add("Mine").expect("second bundle");
        let json = m.to_json();
        let back = Manager::from_json(&json).expect("our own json decodes");
        assert_eq!(back.bundles(), m.bundles());
    }

    #[test]
    fn json_round_trips_a_non_ascii_bundle_name() {
        let mut m = Manager::new();
        m.add("Bündle 🎉").expect("unicode name");
        let json = m.to_json();
        let back = Manager::from_json(&json).expect("unicode round trip");
        assert_eq!(back.bundles()[0].name, "Bündle 🎉");
    }

    #[test]
    fn json_rejects_a_broken_payload_without_panicking() {
        assert!(Manager::from_json("{").is_err());
        assert!(Manager::from_json("[]").is_err());
        assert!(Manager::from_json("{\"bundles\":[{\"name\":1}]}").is_err());
    }

    #[test]
    fn the_two_registered_keys_do_not_collide_with_a_bundle_entry() {
        assert!(!is_dispatchable(OPEN_SCREEN_ID));
        assert!(!is_dispatchable(OPEN_RADIAL_ID));
        assert!(is_dispatchable("key.jump"));
    }

    #[test]
    fn a_two_entry_bundle_highlights_the_bookmarked_wedge() {
        assert!(RadialMenu::opens(2));
        assert_eq!(RadialMenu::highlight(2, 0), Some(0));
        assert_eq!(RadialMenu::highlight(2, 1), Some(1));
        assert_eq!(RadialMenu::highlight(2, 2), None);
    }

    #[test]
    fn a_single_entry_bundle_has_no_wedge_at_all() {
        assert!(!RadialMenu::opens(1));
        assert_eq!(RadialMenu::highlight(1, 0), None);
        assert_eq!(RadialMenu::band(0, 1), None);
    }

    #[test]
    fn the_two_wedge_bands_are_fixed_and_disjoint() {
        let first = RadialMenu::band(0, 2).expect("wedge 0");
        let second = RadialMenu::band(1, 2).expect("wedge 1");
        assert!(first[0] > second[0], "wedge 0 must be right of wedge 1");
        assert!((first[1] - second[1]).abs() < 0.001);
        assert!(first[2] > 0.0 && first[3] > 0.0);
        assert!(
            first[0] > second[0] + second[2],
            "wedge 0 is right of wedge 1"
        );
    }

    #[test]
    fn the_font_size_defaults_to_the_jars_seven_tenths_and_clamps_to_its_range() {
        // The jar's FONT_SIZE: default 0.7, defineInRange 0.1..2. The port keeps
        // it in tenths so the integer-only config reader persists it exactly.
        let mut menu = RadialMenu::new();
        assert_eq!(menu.font_size_tenths, DEFAULT_FONT_SIZE_TENTHS);
        assert!((menu.font_size() - 0.7).abs() < f32::EPSILON);
        assert_eq!(menu.set_font_size_tenths(0), MIN_FONT_SIZE_TENTHS);
        assert_eq!(menu.set_font_size_tenths(50), MAX_FONT_SIZE_TENTHS);
        assert_eq!(menu.set_font_size_tenths(14), 14);
        assert!((menu.font_size() - 1.4).abs() < f32::EPSILON);
        assert_eq!(font_size_from_text("1.4"), Ok(14));
        assert_eq!(font_size_from_text("9"), Ok(MAX_FONT_SIZE_TENTHS));
        assert!(font_size_from_text("big").is_err());
        assert!(font_size_from_text("NaN").is_err());
    }

    #[test]
    fn each_wedges_label_is_centred_on_its_own_band() {
        // The jar draws an entry's title at the middle of its own wedge; the
        // port's sample band is that middle, so the label centre is the band
        // centre and wedge 0 stays right of wedge 1 (clockwise from the top).
        let menu = RadialMenu::new();
        let measure = |text: &str| text.chars().count() as f32 * 6.0;
        let gui = [1280.0, 720.0];
        let zero = menu.label(0, 2, "A", true, gui, measure).expect("wedge 0");
        let one = menu.label(1, 2, "A", true, gui, measure).expect("wedge 1");
        let band_zero = RadialMenu::band(0, 2).expect("band 0");
        let band_one = RadialMenu::band(1, 2).expect("band 1");
        assert!((zero.centre[0] - (band_zero[0] + band_zero[2] / 2.0) * gui[0]).abs() < 0.01);
        assert!((one.centre[0] - (band_one[0] + band_one[2] / 2.0) * gui[0]).abs() < 0.01);
        assert!(zero.centre[0] > gui[0] / 2.0, "wedge 0 is right of centre");
        assert!(one.centre[0] < gui[0] / 2.0, "wedge 1 is left of centre");
        assert_eq!(zero.lines.len(), 1);
        assert_eq!(zero.lines[0].text, "A");
        assert!(zero.icon.is_some());
        assert!(
            menu.label(0, 1, "A", false, gui, measure).is_none(),
            "no ring, no label"
        );
    }

    #[test]
    fn a_longer_title_wraps_into_more_lines_at_a_larger_font_size() {
        // The wrap width is the wedge's width in font pixels divided by the
        // scale, as the jar's getTextWidth does: a bigger font fits fewer
        // characters per line, so the same title takes more lines.
        let measure = |text: &str| text.chars().count() as f32 * 6.0;
        let gui = [1280.0, 720.0];
        let mut menu = RadialMenu::new();
        menu.set_font_size_tenths(7);
        let small = menu
            .label(0, 2, "ABCDEFGHIJ", false, gui, measure)
            .expect("small");
        menu.set_font_size_tenths(20);
        let large = menu
            .label(0, 2, "ABCDEFGHIJ", false, gui, measure)
            .expect("large");
        assert_eq!(small.lines.len(), 1);
        assert!(large.lines.len() > small.lines.len(), "{:?}", large.lines);
        let width = (0.06 * gui[0] - 8.0) / 2.0;
        for line in &large.lines {
            assert!(
                measure(&line.text) <= width + 0.001,
                "{} is wider than {width}",
                line.text
            );
        }
        assert!(wrap_lines("", 40.0, measure).is_empty());
        assert_eq!(
            wrap_lines("a b", 6.0, measure),
            vec!["a".to_owned(), "b".to_owned()]
        );
    }

    #[test]
    fn the_icon_sits_above_the_first_text_line() {
        // The jar offsets the first line by 8 font pixels when an icon is
        // drawn and puts the icon above it; the icon offset itself is not
        // scaled (a quirk of the jar, kept).
        let measure = |text: &str| text.chars().count() as f32 * 6.0;
        let menu = RadialMenu::new();
        let gui = [1280.0, 720.0];
        let with_icon = menu.label(0, 2, "A", true, gui, measure).expect("icon");
        let without = menu.label(0, 2, "A", false, gui, measure).expect("no icon");
        let icon = with_icon.icon.expect("an icon position");
        assert!(icon[1] < with_icon.centre[1] as i32);
        assert!(with_icon.lines[0].at[1] > without.lines[0].at[1]);
    }

    #[test]
    fn the_font_size_round_trips_through_the_client_config() {
        let mut menu = RadialMenu::new();
        menu.set_font_size_tenths(15);
        let text = config_to_json(&Manager::new(), &menu);
        assert!(text.contains("\"font_size\":15"), "{text}");
        let (_, options) = config_from_json(&text).expect("our own config decodes");
        let mut back = RadialMenu::new();
        options.apply_to(&mut back);
        assert_eq!(back.font_size_tenths, 15);
        // The jar's bundles-only document keeps the jar's default.
        let (_, options) = config_from_json("{\"bundles\":[]}").expect("jar document");
        let mut back = RadialMenu::new();
        options.apply_to(&mut back);
        assert_eq!(back.font_size_tenths, DEFAULT_FONT_SIZE_TENTHS);
        // A persisted value outside the jar's range clamps on apply.
        let (_, options) = config_from_json("{\"options\":{\"font_size\":99}}").expect("clamped");
        let mut back = RadialMenu::new();
        options.apply_to(&mut back);
        assert_eq!(back.font_size_tenths, MAX_FONT_SIZE_TENTHS);
    }

    #[test]
    fn toggle_menu_keeps_the_overlay_open_until_the_second_press() {
        let mut menu = RadialMenu::new();
        assert!(menu.press(2));
        assert!(menu.open);
        menu.release();
        assert!(!menu.open, "the default is hold-to-open");
        menu.toggle = true;
        assert!(menu.press(2));
        menu.release();
        assert!(menu.open, "toggleMenu keeps the overlay after release");
        assert!(!menu.press(2), "a second press closes a toggled overlay");
    }

    #[test]
    fn a_taken_over_key_press_dispatches_the_bookmarked_mapping() {
        let mut keys = PriorityKeys::new();
        let down = keys.press(&["key.jump".into(), "key.sprint".into()], 0);
        assert_eq!(down, Some("key.jump".to_owned()));
        assert_eq!(
            takeover_dispatch(&keys, "key.jump"),
            Some("key.jump".to_owned())
        );
        assert_eq!(
            keys.click("key.jump"),
            Some(PriorityKeyMapping::takeover("key.jump"))
        );
        assert_eq!(keys.presses(), 1);
        let held = keys.restore_all();
        assert_eq!(held, vec!["key.jump".to_owned(), "key.sprint".to_owned()]);
        assert_eq!(
            takeover_dispatch(&keys, "key.jump"),
            None,
            "restoring the vanilla mapping ends the takeover"
        );
    }

    #[test]
    fn takeover_priority_outranks_vanilla_only_inside_the_bundle() {
        use std::cmp::Ordering;

        let takeover = PriorityKeyMapping::takeover("key.jump");
        let vanilla = PriorityKeyMapping::vanilla("key.jump");
        assert_eq!(takeover.compare_to(&vanilla), Ordering::Greater);
        let mut keys = PriorityKeys::new();
        keys.press(&["key.jump".into(), "key.sprint".into()], 1);
        assert_eq!(
            takeover_dispatch(&keys, "key.sprint"),
            Some("key.sprint".to_owned())
        );
        assert_eq!(
            takeover_dispatch(&keys, "key.forward"),
            None,
            "a mapping outside the bundle is left to vanilla"
        );
    }

    #[test]
    fn trigger_on_release_defers_the_dispatch_until_the_key_comes_up() {
        // The jar's `KBClientConfig.triggerKeymappingOnRelease` (false by
        // default): with it on, the bookmark fires when the bundle key is
        // released rather than on the press, so a held ring can be steered
        // before it commits. `armed` is the mapping waiting for the release.
        let mut menu = RadialMenu::new();
        assert!(!menu.trigger_on_release, "the jar's default is on press");
        menu.trigger_on_release = true;
        menu.press(2);
        assert!(
            menu.armed.is_none(),
            "the release rule must not dispatch on the press"
        );
        assert_eq!(
            menu.arm("key.sprint"),
            Some("key.sprint".to_owned()),
            "the release rule arms the bookmark instead"
        );
        assert_eq!(
            menu.take_armed(),
            Some("key.sprint".to_owned()),
            "the release hands the armed mapping to the glue once"
        );
        assert_eq!(
            menu.take_armed(),
            None,
            "the arm is spent after one release"
        );
    }

    #[test]
    fn a_single_entry_bundle_still_fires_on_press_with_release_triggering_on() {
        // The jar only defers a bundle that has a ring to steer; one entry has
        // nowhere to move, so it keeps firing on the press regardless.
        let mut menu = RadialMenu::new();
        menu.trigger_on_release = true;
        assert!(!menu.press(1), "a single entry dispatches on the press");
        assert!(menu.armed.is_none(), "nothing is armed for one entry");
    }

    #[test]
    fn engaging_the_takeover_holds_nothing_until_a_press_arrives() {
        // Regression for the 0.1.2 in-game failure: the glue held the bookmark
        // down on engage, so the physical press of that mapping was suppressed
        // by vanilla and `key_mapping_pre` never ran (`presses=0`). Engaging
        // must arm the takeover only; `press` names the bookmark without it
        // being held by us yet.
        let mut keys = PriorityKeys::new();
        let down = keys.press(&["key.jump".into(), "key.sprint".into()], 0);
        assert_eq!(
            down,
            Some("key.jump".to_owned()),
            "press names the bookmark"
        );
        assert!(
            keys.held_keys().contains(&"key.jump".to_owned()),
            "the bundle's mappings are the takeover set"
        );
        assert_eq!(
            keys.preheld(),
            Vec::<String>::new(),
            "engaging a takeover must not pre-hold a mapping"
        );
    }

    #[test]
    fn a_taken_over_press_becomes_the_only_held_mapping() {
        let mut keys = PriorityKeys::new();
        keys.press(&["key.jump".into(), "key.sprint".into()], 1);
        let winner = keys
            .click("key.jump")
            .expect("a bundle press is taken over");
        assert_eq!(winner.name, "key.sprint");
        assert_eq!(
            keys.preheld(),
            vec!["key.sprint".to_owned()],
            "only the redirected mapping is held, and only after the press"
        );
        keys.restore_all();
        assert_eq!(keys.preheld(), Vec::<String>::new(), "release lets it go");
    }

    #[test]
    fn disabling_takeover_leaves_the_vanilla_mapping_alone() {
        let mut keys = PriorityKeys::new();
        keys.press(&["key.jump".into(), "key.sprint".into()], 0);
        keys.set_enabled(false);
        assert_eq!(takeover_dispatch(&keys, "key.jump"), None);
        assert_eq!(keys.tick_held(), 0);
    }

    #[test]
    fn ignore_invalid_key_checks_off_refuses_an_unknown_mapping() {
        // `KBClientConfig.ignoreInvalidKeyChecks` defaults off (strict): a
        // mapping the pin cannot reach is refused and nothing is added.
        let mut m = with_one();
        let bundle_id = id(&m);
        assert!(!m.ignore_invalid_key_checks());
        assert!(
            m.add_entry(&bundle_id, "not.a.mapping", "Bad", "minecraft:stone")
                .is_err()
        );
        assert_eq!(m.bundles()[0].entries.len(), 0);
    }

    #[test]
    fn ignore_invalid_key_checks_on_accepts_an_unknown_mapping() {
        // With the option on, the unknown mapping is stored (a later trigger
        // discovers it cannot be clicked); duplicates and empty names are
        // still refused.
        let mut m = with_one();
        let bundle_id = id(&m);
        m.set_ignore_invalid_key_checks(true);
        assert!(m.ignore_invalid_key_checks());
        m.add_entry(&bundle_id, "not.a.mapping", "Bad", "minecraft:stone")
            .expect("lenient mode stores the unknown mapping");
        assert_eq!(m.bundles()[0].entries.len(), 1);
        assert!(
            m.add_entry(&bundle_id, "not.a.mapping", "Again", "minecraft:dirt")
                .is_err(),
            "a duplicate is still refused"
        );
        assert!(
            m.add_entry(&bundle_id, "", "Empty", "minecraft:dirt")
                .is_err(),
            "an empty mapping name is still refused"
        );
        assert_eq!(m.bundles()[0].entries.len(), 1);
    }

    #[test]
    fn a_screen_add_appends_the_typed_mapping_to_the_active_bundle() {
        // The edit-screen add route: the typed mapping lands on the active
        // bundle as key and title, with the command route's stone icon.
        let mut m = with_one();
        let added = m
            .add_entry_to_active("key.jump")
            .expect("a reachable mapping is added from the screen");
        assert_eq!(added, "key.jump");
        let entry = &m.bundles()[0].entries[0];
        assert_eq!(entry.key, "key.jump");
        assert_eq!(entry.title, "key.jump");
        assert_eq!(entry.icon, "minecraft:stone");
    }

    #[test]
    fn a_screen_add_under_strict_checking_refuses_and_adds_nothing() {
        // Strict refusal edge: an unreachable typed name is refused by the
        // same rule as the command route and the entry count does not move.
        let mut m = with_one();
        let err = m
            .add_entry_to_active("not.a.mapping")
            .expect_err("strict mode refuses an unreachable mapping");
        assert!(err.contains("not a mapping the pin can dispatch"), "{err}");
        assert_eq!(m.bundles()[0].entries.len(), 0);
        // Lenient mode stores it through the same route.
        m.set_ignore_invalid_key_checks(true);
        m.add_entry_to_active("not.a.mapping")
            .expect("lenient mode stores the typed mapping");
        assert_eq!(m.bundles()[0].entries.len(), 1);
    }

    #[test]
    fn a_screen_add_without_an_active_bundle_is_refused() {
        let mut m = Manager::new();
        assert!(m.add_entry_to_active("key.jump").is_err());
        assert!(m.bundles().is_empty());
    }

    #[test]
    fn removing_the_bookmarked_last_entry_clamps_the_bookmark() {
        // Screen Remove route: bookmarked sprint (index 1 of 2) is removed;
        // the bookmark clamps to the new last index instead of dangling.
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "key.jump", "minecraft:stone")
            .expect("first entry");
        m.add_entry(&bundle_id, "key.sprint", "key.sprint", "minecraft:stone")
            .expect("second entry");
        assert!(m.bookmark(&bundle_id, 1));
        let removed = m
            .remove_bookmarked_from_active()
            .expect("the bookmarked entry is removed");
        assert_eq!(removed, "key.sprint");
        assert_eq!(m.bundles()[0].entries.len(), 1);
        assert_eq!(
            m.bundles()[0].bookmark,
            0,
            "bookmark clamped to the last entry"
        );
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.jump")
        );
    }

    #[test]
    fn removing_the_only_entry_leaves_an_empty_bundle_at_bookmark_zero() {
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        let removed = m
            .remove_bookmarked_from_active()
            .expect("the only entry is removed");
        assert_eq!(removed, "key.jump");
        assert!(m.bundles()[0].entries.is_empty());
        assert_eq!(m.bundles()[0].bookmark, 0);
        // Boundary: nothing left to remove is a refusal, not a panic.
        assert!(m.remove_bookmarked_from_active().is_err());
        assert!(m.bundles()[0].entries.is_empty());
    }

    #[test]
    fn moving_the_bookmarked_entry_clockwise_carries_the_bookmark_with_it() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "key.jump", "minecraft:stone")
            .expect("first entry");
        m.add_entry(&bundle_id, "key.sprint", "key.sprint", "minecraft:stone")
            .expect("second entry");
        // Bookmark stays on jump (index 0); moving it clockwise swaps the
        // order and the bookmark follows to index 1 (port move_entry rule).
        let moved = m
            .move_bookmarked_clockwise_in_active()
            .expect("a two-entry bundle can move its bookmarked entry");
        assert_eq!(moved, "key.jump");
        let bundle = &m.bundles()[0];
        assert_eq!(bundle.entries[0].key, "key.sprint");
        assert_eq!(bundle.entries[1].key, "key.jump");
        assert_eq!(bundle.bookmark, 1);
        // A single-entry bundle cannot move: refused, order unchanged.
        let mut single = with_one();
        single.add_entry_to_active("key.jump").expect("one entry");
        assert!(single.move_bookmarked_clockwise_in_active().is_err());
        assert_eq!(single.bundles()[0].entries[0].key, "key.jump");
        assert_eq!(single.bundles()[0].bookmark, 0);
    }

    #[test]
    fn a_shift_modifier_moves_the_bookmarked_entry_counter_clockwise() {
        // GLFW modifier bit 1 is shift (pin surface doc): shift+Move is the
        // upstream counter-clockwise swap; no modifiers stay clockwise.
        assert_eq!(direction_for_modifiers(0), Direction::Clockwise);
        assert_eq!(direction_for_modifiers(1), Direction::CounterClockwise);
        assert_eq!(direction_for_modifiers(3), Direction::CounterClockwise);
        assert_eq!(direction_for_modifiers(2), Direction::Clockwise);

        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("first entry");
        m.add_entry_to_active("key.sprint").expect("second entry");
        m.add_entry_to_active("key.attack").expect("third entry");
        // Bookmark on jump (index 0); counter-clockwise wraps it to the last
        // index and the bookmark follows.
        let moved = m
            .move_bookmarked_in_active(Direction::CounterClockwise)
            .expect("a three-entry bundle moves counter-clockwise");
        assert_eq!(moved, "key.jump");
        let bundle = &m.bundles()[0];
        assert_eq!(bundle.entries[0].key, "key.attack");
        assert_eq!(bundle.entries[1].key, "key.sprint");
        assert_eq!(bundle.entries[2].key, "key.jump");
        assert_eq!(bundle.bookmark, 2);
        // Clockwise from there wraps 2 -> 0 (the plain-Move differential).
        m.move_bookmarked_in_active(Direction::Clockwise)
            .expect("clockwise wraps forward");
        assert_eq!(m.bundles()[0].bookmark, 0);
        assert_eq!(m.bundles()[0].entries[0].key, "key.jump");
    }

    #[test]
    fn setting_a_title_replaces_only_the_bookmarked_title() {
        // EditKeyScreen rule: the mapping key is immutable, only the title
        // changes; the route returns the entry's key for the notice.
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        m.add_entry_to_active("key.sprint").expect("second entry");
        let titled = m
            .set_bookmarked_title_in_active("Leap")
            .expect("the bookmarked entry takes the title");
        assert_eq!(titled, "key.jump");
        let bundle = &m.bundles()[0];
        assert_eq!(bundle.entries.len(), 2);
        assert_eq!(
            bundle.entries[0].key, "key.jump",
            "the mapping is immutable"
        );
        assert_eq!(bundle.entries[0].title, "Leap");
        assert_eq!(
            bundle.entries[1].title, "key.sprint",
            "other entries untouched"
        );
    }

    #[test]
    fn setting_an_empty_title_is_refused_and_changes_nothing() {
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        assert!(m.set_bookmarked_title_in_active("").is_err());
        assert!(m.set_bookmarked_title_in_active("   ").is_err());
        assert_eq!(m.bundles()[0].entries[0].title, "key.jump");
        // No active bundle / no bookmarked entry is a refusal, not a panic.
        let mut empty = Manager::new();
        assert!(empty.set_bookmarked_title_in_active("Leap").is_err());
        let mut bare = with_one();
        assert!(bare.set_bookmarked_title_in_active("Leap").is_err());
    }

    #[test]
    fn clip_mouse_to_menu_is_an_in_memory_option_defaulting_off() {
        // `KBClientConfig.clipMouseToMenu`: the option itself is in-memory
        // state; the physical cursor clamp it names has no SDK surface.
        let mut menu = RadialMenu::new();
        assert!(!menu.clip_mouse_to_menu);
        menu.clip_mouse_to_menu = true;
        assert!(menu.clip_mouse_to_menu);
    }

    #[test]
    fn setting_the_bookmarked_icon_replaces_only_that_icon() {
        // EditKeyScreen icon rule: the mapping key and the title are
        // immutable, only the bookmarked entry's icon changes; the route
        // returns the entry's key for the notice.
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        m.add_entry_to_active("key.sprint").expect("second entry");
        let iconed = m
            .set_bookmarked_icon_in_active(Some("minecraft:diamond"))
            .expect("the bookmarked entry takes the icon");
        assert_eq!(iconed, "key.jump");
        let bundle = &m.bundles()[0];
        assert_eq!(bundle.entries.len(), 2);
        assert_eq!(bundle.entries[0].key, "key.jump");
        assert_eq!(bundle.entries[0].title, "key.jump");
        assert_eq!(bundle.entries[0].icon, "minecraft:diamond");
        assert_eq!(
            bundle.entries[1].icon, "minecraft:stone",
            "other entries keep their icon"
        );
    }

    #[test]
    fn an_unresolved_or_air_icon_clears_the_bookmarked_icon() {
        // Upstream parses the typed text as an item and falls back to AIR:
        // an unknown id or air itself stores no icon (the empty id).
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        let cleared = m
            .set_bookmarked_icon_in_active(None)
            .expect("an unresolved id clears the icon");
        assert_eq!(cleared, "key.jump");
        assert_eq!(m.bundles()[0].entries[0].icon, "");
        m.set_bookmarked_icon_in_active(Some("minecraft:diamond"))
            .expect("a resolved id is stored");
        m.set_bookmarked_icon_in_active(Some("minecraft:air"))
            .expect("air clears the icon");
        assert_eq!(m.bundles()[0].entries[0].icon, "");
        // No active bundle / no bookmarked entry is a refusal, not a panic.
        let mut empty = Manager::new();
        assert!(
            empty
                .set_bookmarked_icon_in_active(Some("minecraft:stone"))
                .is_err()
        );
        let mut bare = with_one();
        assert!(
            bare.set_bookmarked_icon_in_active(Some("minecraft:stone"))
                .is_err()
        );
    }

    #[test]
    fn the_client_config_round_trips_bundles_active_and_options() {
        let mut m = with_one();
        let first = id(&m);
        m.add_entry(&first, "key.jump", "Jump", "minecraft:stone")
            .expect("entry");
        m.add("Mine").expect("second bundle");
        m.set_ignore_invalid_key_checks(true);
        assert!(m.select("Mine"));
        let mut radial = RadialMenu::new();
        radial.toggle = true;
        radial.trigger_on_release = true;
        radial.clip_mouse_to_menu = true;

        let text = config_to_json(&m, &radial);
        let (back, options) = config_from_json(&text).expect("our own config decodes");

        assert_eq!(back.bundles(), m.bundles());
        assert_eq!(
            back.active().map(|bundle| bundle.name.as_str()),
            Some("Mine"),
            "the active bundle is restored by id, not by position"
        );
        assert!(back.ignore_invalid_key_checks());
        assert_eq!(
            options,
            ClientOptions {
                toggle_menu: true,
                trigger_keymapping_on_release: true,
                clip_mouse_to_menu: true,
                ..ClientOptions::default()
            }
        );
    }

    #[test]
    fn the_jars_bundle_document_is_a_config_with_the_option_defaults() {
        // The jar persists only the bundle list; its options are a separate
        // config with their own defaults. The port's config reader accepts
        // that document unchanged.
        let m = with_one();
        let (back, options) =
            config_from_json(&m.to_json()).expect("the jar's codec is a valid config");
        assert_eq!(back.bundles(), m.bundles());
        assert_eq!(
            back.active().map(|bundle| bundle.name.as_str()),
            Some("Build")
        );
        assert!(!back.ignore_invalid_key_checks());
        assert_eq!(options, ClientOptions::default());
        // An active id that no bundle carries falls back to the last bundle,
        // as the jar's load does.
        let (empty, _) = config_from_json("{\"active\":\"gone\",\"bundles\":[]}")
            .expect("an empty document with a stale active id decodes");
        assert!(empty.active().is_none());
    }

    #[test]
    fn the_key_picker_offers_exactly_the_nine_reachable_mappings() {
        // The jar's overlay lists every loaded `KeyMapping`; this pin answers
        // nine through `ClientHost::mapping`, so the overlay offers exactly the
        // same catalogue the trigger can dispatch (the recorded deviation).
        let offered = picker_mappings();
        assert_eq!(offered.len(), 9);
        assert_eq!(offered, VANILLA_MAPPINGS.as_slice());
        assert!(offered.contains(&"key.jump"));
        assert!(!offered.contains(&"not.a.mapping"));
    }

    #[test]
    fn the_key_picker_resolves_only_an_offered_mapping() {
        // Choosing one of the offered mappings resolves to it; anything else
        // (an id the pin cannot answer) is refused, so the overlay can never
        // fill the mapping field with a key the trigger cannot click.
        assert_eq!(pick_mapping("key.jump").expect("offered"), "key.jump");
        assert_eq!(pick_mapping("key.sprint").expect("offered"), "key.sprint");
        let err = pick_mapping("not.a.mapping").expect_err("unoffered is refused");
        assert!(err.contains("not a mapping the pin can dispatch"), "{err}");
    }

    #[test]
    fn the_edit_box_commits_a_bundle_and_closes() {
        // The jar's EditBoxScreen is a one-field dialog whose callback adds the
        // typed name; a successful commit stores the trimmed name and closes.
        let mut editor = NameEditor::new();
        let mut m = Manager::new();
        editor.open();
        assert!(editor.is_open());
        let name = editor
            .commit(&mut m, "  Fresh  ")
            .expect("a fresh name is accepted");
        assert_eq!(name, "Fresh");
        assert_eq!(m.bundles().len(), 1);
        assert_eq!(m.bundles()[0].name, "Fresh");
        assert!(!editor.is_open(), "a successful commit closes the dialog");
    }

    #[test]
    fn a_refused_edit_box_name_keeps_it_open_and_the_manager_unchanged() {
        let mut editor = NameEditor::new();
        let mut m = Manager::new();
        m.add("Build").expect("the first bundle is accepted");
        editor.open();
        let err = editor
            .commit(&mut m, "   ")
            .expect_err("an empty name is refused");
        assert!(err.contains("cannot be empty"), "{err}");
        let err = editor
            .commit(&mut m, "Build")
            .expect_err("a duplicate is refused");
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(m.bundles().len(), 1, "a refusal adds nothing");
        assert!(editor.is_open(), "a refusal keeps the dialog editable");
    }

    #[test]
    fn a_closed_edit_box_commits_nothing() {
        let mut editor = NameEditor::new();
        let mut m = Manager::new();
        assert!(editor.commit(&mut m, "Fresh").is_err());
        assert!(m.bundles().is_empty());
    }

    #[test]
    fn the_delete_confirmation_names_the_active_bundle_and_cancel_keeps_it() {
        // The jar's cross button opens a ConfirmScreen for the edited bundle;
        // Cancel returns to the edit screen with the bundle kept.
        let mut m = with_one();
        m.add("Mine").expect("second bundle");
        assert!(m.select("Mine"));
        let mut dialog = DeleteConfirm::new();
        assert!(!dialog.is_open());
        assert_eq!(dialog.target_name(), None);
        let named = dialog.open(&m).expect("a bundle is active");
        assert_eq!(named, "Mine");
        assert!(dialog.is_open());
        assert_eq!(dialog.target_name(), Some("Mine"));
        dialog.cancel();
        assert!(!dialog.is_open(), "cancel closes the confirmation");
        assert_eq!(m.bundles().len(), 2, "cancel keeps the bundle");
        // No active bundle: nothing to ask about, the dialog stays closed.
        let empty = Manager::new();
        assert_eq!(dialog.open(&empty), None);
        assert!(!dialog.is_open());
    }

    #[test]
    fn confirming_deletes_the_bundle_the_dialog_named_once() {
        // The callback captures the bundle the screen was editing: deleting
        // follows what the dialog showed, not whichever bundle is active later.
        let mut m = with_one();
        m.add("Mine").expect("second bundle");
        assert!(m.select("Mine"));
        let mut dialog = DeleteConfirm::new();
        dialog.open(&m).expect("a bundle is active");
        assert!(m.select("Build"), "the selection moves behind the dialog");
        let deleted = dialog
            .confirm(&mut m)
            .expect("the captured bundle is deleted");
        assert_eq!(deleted, "Mine");
        assert_eq!(m.bundles().len(), 1);
        assert_eq!(m.bundles()[0].name, "Build", "the other bundle stays");
        assert!(!dialog.is_open(), "confirm closes the confirmation");
        assert!(
            dialog.confirm(&mut m).is_err(),
            "a spent confirmation deletes nothing"
        );
        assert_eq!(m.bundles().len(), 1);
    }

    #[test]
    fn a_malformed_config_is_refused_without_panicking() {
        assert!(config_from_json("{").is_err());
        assert!(config_from_json("[]").is_err());
        assert!(
            config_from_json("{\"bundles\":[],\"options\":{\"toggle_menu\":\"yes\"}}").is_err(),
            "an option must be a boolean"
        );
        assert!(
            config_from_json("{\"bundles\":[],\"nope\":1}").is_err(),
            "an unknown root field is a typo, not a silent drop"
        );
        assert!(
            config_from_json("{\"bundles\":[],\"options\":{\"nope\":true}}").is_err(),
            "an unknown option is refused"
        );
    }
}
