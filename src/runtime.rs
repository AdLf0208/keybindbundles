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
/// `bookmark` is `None` for the jar's `-1`: the codec's
/// `Codec.INT.optionalFieldOf("bookmark", -1)` default and what
/// `getBookmarked()` answers null for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub id: String,
    pub name: String,
    pub entries: Vec<KeyEntry>,
    pub bookmark: Option<usize>,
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

/// The edit screen's four text fields (the jar's per-entry `EditKeyScreen`
/// boxes plus the bundle-name and mapping fields this port consolidates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditField {
    Name,
    Mapping,
    Title,
    Icon,
}

/// The field Enter hands the focus to, when the jar's box overrides `onEnter`
/// instead of running the field's own action. Only the title box does, and it
/// focuses the icon box (`KeyBundleModificationScreen.java:192-195`); the
/// other boxes answer `None` and keep their action.
pub fn enter_focus_target(field: EditField) -> Option<EditField> {
    (field == EditField::Title).then_some(EditField::Icon)
}

/// `KBClientConfig.FONT_SIZE` in tenths: the jar's default 0.7. Tenths keep
/// the value exact through the port's integer-only config reader.
pub const DEFAULT_FONT_SIZE_TENTHS: u16 = 7;
/// The jar's minimum `FONT_SIZE` (`defineInRange` 0.1).
pub const MIN_FONT_SIZE_TENTHS: u16 = 1;
/// The jar's maximum `FONT_SIZE` (`defineInRange` 2).
pub const MAX_FONT_SIZE_TENTHS: u16 = 20;
/// A font's line height in font pixels (`Font.lineHeight` at 26.3).
const FONT_LINE_HEIGHT: i32 = 9;

/// The overlay a bundle key paints when the bundle has a choice to make.
///
/// The artefact's `RadialKeyMapping.opensRadial` opens `KeybindSelectionOverlay`
/// for a bundle with entries and otherwise fires the bookmark directly; its
/// `RadialMenuRenderer` numbers wedges clockwise from the top and paints the
/// bookmarked one with its `BOOKMARKED` colour. `KBClientConfig.toggleMenu`
/// (default false) makes a press toggle the overlay instead of holding it open.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// `KeybindSelectionOverlay.currentlyPressing`: the mapping a left press
    /// on a wedge keeps down until the button's release (`restoreAll` on close).
    holding: Option<String>,
    /// The in-memory `clipMouseToMenu` option (jar default false). The
    /// physical cursor clamp it names has no SDK surface at this pin; the
    /// option itself is session state like `toggleMenu`.
    pub clip_mouse_to_menu: bool,
    /// `KBClientConfig.FONT_SIZE` in tenths (jar default 0.7, range 0.1-2):
    /// the scale of the radial entries' titles. Tenths keep the value exact
    /// through the integer-only config reader.
    pub font_size_tenths: u16,
}

impl Default for RadialMenu {
    fn default() -> Self {
        Self {
            open: false,
            toggle: false,
            trigger_on_release: false,
            armed: None,
            holding: None,
            clip_mouse_to_menu: false,
            font_size_tenths: DEFAULT_FONT_SIZE_TENTHS,
        }
    }
}

/// `RadialMenuRenderer.BLUE`: the even wedge of an even ring.
pub const SEGMENT_BLUE: [f32; 3] = [0.15, 0.35, 0.85];
/// `RadialMenuRenderer.TEAL`: the odd wedge of an even ring.
pub const SEGMENT_TEAL: [f32; 3] = [0.1, 0.65, 0.65];
/// `RadialMenuRenderer.INDIGO`: the last wedge of an odd ring, so it and the
/// first do not both read blue.
pub const SEGMENT_INDIGO: [f32; 3] = [0.25, 0.2, 0.7];
/// `RadialMenuRenderer.HOVERED`: the wedge under the mouse.
pub const SEGMENT_HOVERED: [f32; 3] = [1.0, 0.55, 0.1];
/// `RadialMenuRenderer.BOOKMARKED`: the wedge a trigger fires.
pub const SEGMENT_BOOKMARKED: [f32; 3] = [0.85, 0.1, 0.15];
/// `RadialMenuRenderer.INNER`: the torus hole's radius in GUI pixels.
pub const TORUS_INNER: f32 = 40.0;
/// `RadialMenuRenderer.OUTER`: the torus rim's radius in GUI pixels.
pub const TORUS_OUTER: f32 = 100.0;
/// `RadialMenuRenderer.MIDDLE_DISTANCE`: where a wedge's label sits.
pub const TORUS_MIDDLE: f32 = 70.0;
/// `RadialMenuRenderer.DRAWS`: the strip's segments over a full circle.
pub const TORUS_DRAWS: u32 = 300;
/// `drawTorus`'s alpha for an ordinary wedge.
pub const WEDGE_ALPHA: f32 = 0.6;
/// `drawTorus`'s alpha for the hovered or bookmarked wedge.
pub const HIGHLIGHT_ALPHA: f32 = 0.7;
/// The screenshot sample band's half extents in GUI pixels: wide enough for a
/// wrapped title at the largest font, narrow enough to stay inside a wedge.
pub const SAMPLE_HALF: [f32; 2] = [24.0, 25.0];
/// The jar's growth step interval: `hoverGrows` updates at most every
/// `1000/40` milliseconds.
pub const HOVER_STEP_MILLIS: u64 = 25;
/// The jar's largest growth: ten steps, each widening a wedge's rim by one
/// GUI pixel (`OUTER + 10 * (hoverGrows[i] / 10)`).
pub const HOVER_GROW_MAX: u8 = 10;

/// The jar's `RadialMenuRenderer.hoverGrows` animation: how far each wedge's
/// rim has grown toward the hovered one, stepped at the jar's 40 fps cap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hover {
    grows: Vec<u8>,
    last_millis: u64,
    started: bool,
}

impl Hover {
    pub fn new() -> Self {
        Self::default()
    }

    /// One frame: at most every [`HOVER_STEP_MILLIS`], the hovered wedge grows
    /// one step (to [`HOVER_GROW_MAX`]) and every other one shrinks one.
    pub fn tick(&mut self, now_millis: u64, hovered: Option<usize>, count: usize) {
        self.grows.resize(count, 0);
        if !self.started {
            self.started = true;
            self.last_millis = now_millis;
            return;
        }
        if now_millis < self.last_millis.saturating_add(HOVER_STEP_MILLIS) {
            return;
        }
        self.last_millis = now_millis;
        for (index, grow) in self.grows.iter_mut().enumerate() {
            if hovered == Some(index) {
                *grow = grow.saturating_add(1).min(HOVER_GROW_MAX);
            } else {
                *grow = grow.saturating_sub(1);
            }
        }
    }

    /// The growth of wedge `index` in steps, 0 when the ring has none.
    pub fn grow(&self, index: usize) -> u8 {
        self.grows.get(index).copied().unwrap_or(0)
    }

    /// The wedge's rim in GUI pixels: the jar's
    /// `OUTER + 10 * (hoverGrows[i] / 10)`, one GUI pixel per step.
    pub fn outer_radius(&self, index: usize) -> f32 {
        TORUS_OUTER + f32::from(self.grow(index))
    }

    /// The jar's `clearState`: closing the ring forgets the animation.
    pub fn clear(&mut self) {
        self.grows.clear();
        self.started = false;
    }
}

/// One wedge of the jar's torus: the angular slice it paints, in degrees
/// clockwise from the top (`-90` is up), as `RadialMenuRenderer.render` walks
/// it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wedge {
    /// The jar's `startAngle` for this wedge, in degrees.
    pub start: f32,
    /// Its `angleSize` (`360 / count`).
    pub span: f32,
}

impl RadialMenu {
    /// Closed, hold-to-open (`toggleMenu = false` in the jar's config spec).
    pub fn new() -> Self {
        Self::default()
    }

    /// `KBClientConfig.FONT_SIZE` as the float the renderer scales by.
    pub fn font_size(&self) -> f32 {
        f32::from(self.font_size_tenths) / 10.0
    }

    /// Set the font size from tenths, clamped to the jar's `defineInRange`
    /// 0.1-2. Returns the stored value.
    pub fn set_font_size_tenths(&mut self, tenths: u16) -> u16 {
        self.font_size_tenths = tenths.clamp(MIN_FONT_SIZE_TENTHS, MAX_FONT_SIZE_TENTHS);
        self.font_size_tenths
    }

    /// Only a bundle with at least one entry paints a ring; its trigger opens
    /// the ring unless a single entry's bookmark can fire directly.
    pub fn opens(entries: usize, bookmark: Option<usize>) -> bool {
        let bookmarked = bookmark.filter(|index| *index < entries);
        entries > 0 && (entries > 1 || bookmarked.is_none())
    }

    /// The wedge the renderer highlights: the bookmark, when it names a wedge
    /// of the ring. `None` (the jar's `-1`) highlights nothing.
    pub fn highlight(count: usize, bookmark: Option<usize>) -> Option<usize> {
        bookmark.filter(|index| *index < count)
    }

    /// Pressing a bundle key opens (or, with `toggleMenu`, toggles) the ring.
    /// `false` means the trigger should dispatch the bookmark instead: the jar's
    /// `RadialKeyMapping.onClick` fires the bookmarked mapping directly only
    /// when there is one and no ring opens, so a cleared bookmark opens the
    /// ring even for a single entry.
    pub fn press(&mut self, entries: usize, bookmark: Option<usize>) -> bool {
        if !Self::opens(entries, bookmark) {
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

    /// `KeybindSelectionOverlay.currentlyPressing`: the mapping a left press
    /// on a wedge keeps down until the button's release, for the glue.
    pub fn holding(&self) -> Option<&str> {
        self.holding.as_deref()
    }

    /// How many mappings the overlay itself holds (0 or 1), the `held=`
    /// readout's share beside the takeover's.
    pub fn hold_count(&self) -> usize {
        usize::from(self.holding.is_some())
    }

    /// `mouseClick`'s left press: the wedge's mapping joins what is held.
    /// Only an open ring presses anything; returns the mapping now held.
    pub fn hold(&mut self, mapping: &str) -> Option<&str> {
        if !self.open {
            return None;
        }
        self.holding = Some(mapping.to_owned());
        self.holding.as_deref()
    }

    /// `mouseClick`'s left release (`KeyMappingUtil.release(currentlyPressing)`)
    /// and `close`'s `restoreAll`: lets the held mapping go, once.
    pub fn let_go(&mut self) -> Option<String> {
        self.holding.take()
    }

    /// `mouseClick`'s release of a picked wedge: the jar lets the held mapping
    /// go and, with `toggleMenu` on, closes the ring (`closeAndGrabMouse(false)`)
    /// instead of leaving it open until the bundle key toggles it again. Returns
    /// the released mapping and whether the ring closed; a release with nothing
    /// held is a no-op, like the jar's `currentlyPressing == null` guard.
    pub fn release_picked(&mut self) -> Option<(String, bool)> {
        let key = self.holding.take()?;
        let closed = self.open && self.toggle;
        if closed {
            self.open = false;
        }
        Some((key, closed))
    }

    /// The jar's angular slice for wedge `index` of `count`: it starts half a
    /// wedge before the top (`-90 + 360*(-0.5 + index)/count`) and spans
    /// `360/count` degrees clockwise. None for a ring that has no such wedge.
    pub fn wedge_span(index: usize, count: usize) -> Option<Wedge> {
        if count == 0 || index >= count {
            return None;
        }
        let count = count as f32;
        Some(Wedge {
            start: -90.0 + 360.0 * (index as f32 - 0.5) / count,
            span: 360.0 / count,
        })
    }

    /// The jar's `drawTorus` strip for wedge `index` as quads around the centre
    /// in GUI pixels: the jar walks `DRAWS * span/360` steps of `360/DRAWS`
    /// degrees, emitting an outer then an inner vertex per step, so each
    /// adjacent pair of steps is one quad of the annular sector.
    pub fn torus_quads(index: usize, count: usize) -> Vec<[[f32; 2]; 4]> {
        Self::torus_quads_at(index, count, TORUS_OUTER)
    }

    /// [`RadialMenu::torus_quads`] with the rim at `outer` GUI pixels: the jar
    /// grows a hovered wedge's `OUTER` by its `hoverGrows` step.
    pub fn torus_quads_at(index: usize, count: usize, outer: f32) -> Vec<[[f32; 2]; 4]> {
        let Some(wedge) = Self::wedge_span(index, count) else {
            return Vec::new();
        };
        let step = 360.0 / TORUS_DRAWS as f32;
        let draws = TORUS_DRAWS as f32 * wedge.span / 360.0;
        let vertex = |at: u32| {
            let radians = (wedge.start + at as f32 * step).to_radians();
            let (cos, sin) = (radians.cos(), radians.sin());
            [
                [outer * cos, outer * sin],
                [TORUS_INNER * cos, TORUS_INNER * sin],
            ]
        };
        let mut quads = Vec::new();
        let mut previous = vertex(0);
        let mut at = 1;
        while at as f32 <= draws {
            let next = vertex(at);
            quads.push([previous[0], next[0], next[1], previous[1]]);
            previous = next;
            at += 1;
        }
        quads
    }

    /// Whether a GUI-pixel point, relative to the screen centre, lies on wedge
    /// `index`'s annular sector: within `INNER..=OUTER` of the centre and
    /// inside its angular span (both edges included, as the jar draws them).
    pub fn sector_contains(point: [f32; 2], index: usize, count: usize) -> bool {
        let Some(wedge) = Self::wedge_span(index, count) else {
            return false;
        };
        let radius = point[0].hypot(point[1]);
        // The strip's own vertices sit exactly on both circles; an ulp of
        // rounding must not push one out of its wedge.
        if !(TORUS_INNER - 1e-3..=TORUS_OUTER + 1e-3).contains(&radius) {
            return false;
        }
        let angle = point[1].atan2(point[0]).to_degrees();
        let offset = (angle - wedge.start).rem_euclid(360.0);
        // A hair below the start angle wraps to just under 360: both edges
        // belong to the wedge, so fold that back to the start.
        let offset = if offset > 360.0 - 1e-3 { 0.0 } else { offset };
        offset <= wedge.span + 1e-3
    }

    /// The wedge under a GUI-pixel cursor, the jar's
    /// `RadialMenuRenderer.getElementUnderMouse`: nothing within 10 px of the
    /// centre, otherwise the wedge whose centre is nearest the cursor's
    /// angle. `upper_bound` drops a cursor past `OUTER`; the in-game overlay
    /// passes `!trackOffCircleMouse()`, which is false by default because the
    /// jar's `trackOffCircleMouse()` returns true, while the edit screen asks
    /// for the bound. None without a ring or a GUI size.
    pub fn hovered(
        cursor: [f32; 2],
        gui: [f32; 2],
        count: usize,
        upper_bound: bool,
    ) -> Option<usize> {
        if count == 0 || gui[0] <= 0.0 || gui[1] <= 0.0 {
            return None;
        }
        let x_diff = cursor[0] - gui[0] / 2.0;
        let y_diff = cursor[1] - gui[1] / 2.0;
        let distance = x_diff.hypot(y_diff);
        if distance <= 10.0 {
            return None;
        }
        if upper_bound && distance > TORUS_OUTER {
            return None;
        }
        let angle = y_diff.atan2(x_diff).to_degrees();
        // The jar's `wrapDegrees(angle + modeSize + 90) * (count / 360)`: the
        // wedge whose centre is nearest, clockwise from the top.
        let mode_size = 180.0 / count as f32;
        let selection = (angle + mode_size + 90.0).rem_euclid(360.0);
        let index = (selection * (count as f32 / 360.0)) as usize;
        Some(index.min(count - 1))
    }

    /// `drawTorus`'s alpha of wedge `index`: the jar highlights the wedge under
    /// the mouse or the bookmarked one at 0.7, every other at 0.6.
    pub fn wedge_alpha(index: usize, hovered: Option<usize>, bookmarked: Option<usize>) -> f32 {
        if hovered == Some(index) || bookmarked == Some(index) {
            HIGHLIGHT_ALPHA
        } else {
            WEDGE_ALPHA
        }
    }

    /// The screenshot sample band for wedge `index` of `count`, in GUI pixels
    /// `[x, y, w, h]`: a rectangle centred on the wedge's middle at
    /// `MIDDLE_DISTANCE`, sized `SAMPLE_HALF`. `gui` is the draw context's size
    /// in GUI pixels, so the harness can divide the band by it and sample the
    /// same place of the PNG for any window size. None without a wedge.
    pub fn band(index: usize, count: usize, gui: [f32; 2]) -> Option<[f32; 4]> {
        if !(gui[0] > 0.0 && gui[1] > 0.0) {
            return None;
        }
        let wedge = Self::wedge_span(index, count)?;
        let radians = (wedge.start + wedge.span / 2.0).to_radians();
        let centre = [
            gui[0] / 2.0 + radians.cos() * TORUS_MIDDLE,
            gui[1] / 2.0 + radians.sin() * TORUS_MIDDLE,
        ];
        Some([
            centre[0] - SAMPLE_HALF[0],
            centre[1] - SAMPLE_HALF[1],
            SAMPLE_HALF[0] * 2.0,
            SAMPLE_HALF[1] * 2.0,
        ])
    }

    /// The jar's `segmentColor`: the fill palette of a ring's wedges.
    ///
    /// Hover is checked first, as the jar does, then the bookmark, then the
    /// alternation, and an odd ring's last wedge is indigo so it and the first
    /// do not both read blue. `hovered`/`bookmarked` are wedge indices; the
    /// port passes the wedge [`RadialMenu::hovered`] reads from
    /// `ClientHost::cursor`.
    pub fn segment_color(
        index: usize,
        count: usize,
        hovered: Option<usize>,
        bookmarked: Option<usize>,
    ) -> [f32; 3] {
        if hovered == Some(index) {
            return SEGMENT_HOVERED;
        }
        if bookmarked == Some(index) {
            return SEGMENT_BOOKMARKED;
        }
        if count > 1 && !count.is_multiple_of(2) && index == count - 1 {
            return SEGMENT_INDIGO;
        }
        if index.is_multiple_of(2) {
            SEGMENT_BLUE
        } else {
            SEGMENT_TEAL
        }
    }

    /// The jar's `RadialMenuRenderer.render` label layout for one wedge: the
    /// entry's title wrapped to the wedge and centred on its band, and (when
    /// the entry has an icon) the icon's top-left above the first line.
    /// `gui` is the draw context's size in GUI pixels and `measure` the host's
    /// text width in font pixels. None for a wedge no ring has.
    ///
    /// The jar translates to `(x, y)` (the wedge middle), scales by
    /// `FONT_SIZE` and draws each line at `(-width/2, firstLineY + line * 9)`
    /// in font pixels; the icon is placed unscaled at `(x - 8, y + firstLineY -
    /// 4 - 16)`. This rule keeps that layout with the port's band geometry.
    pub fn label(
        &self,
        index: usize,
        count: usize,
        title: &str,
        has_icon: bool,
        gui: [f32; 2],
        measure: impl Fn(&str) -> f32,
    ) -> Option<WedgeLabel> {
        let band = Self::band(index, count, gui)?;
        let centre = [band[0] + band[2] / 2.0, band[1] + band[3] / 2.0];
        // The jar's `getTextWidth`: the wedge's width at the label, less 8,
        // divided by the scale (wrap in font pixels).
        let wrap_width = ((band[2] - 8.0) / self.font_size()).max(1.0);
        let wrapped = wrap_lines(title, wrap_width, &measure);
        let icon_offset = if has_icon { 8 } else { 0 };
        let extra_lines = wrapped.len().saturating_sub(1) as i32;
        let first_line_y = icon_offset - extra_lines * FONT_LINE_HEIGHT / 2;
        let lines = wrapped
            .into_iter()
            .enumerate()
            .map(|(line, text)| {
                let x = -(measure(&text) as i32) / 2;
                let y = first_line_y + line as i32 * FONT_LINE_HEIGHT;
                LabelLine { at: [x, y], text }
            })
            .collect();
        let icon = has_icon.then(|| {
            [
                (centre[0] - 8.0).round() as i32,
                (centre[1] + first_line_y as f32 - 4.0 - 16.0).round() as i32,
            ]
        });
        Some(WedgeLabel {
            centre,
            lines,
            icon,
        })
    }
}

/// Parse a `/keybindbundles font-size` argument the way the jar's
/// `defineInRange` validates `FONT_SIZE`: a finite number, kept in tenths and
/// clamped to 0.1-2. NaN (which `f32` parses from "NaN") and non-numbers are
/// refused, since a NaN would poison every layout.
pub fn font_size_from_text(text: &str) -> Result<u16, String> {
    let value: f32 = text
        .trim()
        .parse()
        .map_err(|_| format!("{text:?} is not a number"))?;
    if !value.is_finite() {
        return Err(format!("{text:?} is not a finite number"));
    }
    let tenths = (value * 10.0).round() as i64;
    let low = i64::from(MIN_FONT_SIZE_TENTHS);
    let high = i64::from(MAX_FONT_SIZE_TENTHS);
    Ok(tenths.clamp(low, high) as u16)
}

/// Greedy word wrap in font pixels, as the jar's `Font.split` does it: each
/// line is at most `width` wide as `measure` reads it, a word longer than a
/// line is broken by character, and an empty title has no lines.
pub fn wrap_lines(title: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in title.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        if measure(&candidate) <= width {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if measure(word) <= width {
            current = word.to_owned();
            continue;
        }
        for ch in word.chars() {
            let candidate = format!("{current}{ch}");
            if !current.is_empty() && measure(&candidate) > width {
                lines.push(std::mem::take(&mut current));
            }
            current.push(ch);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// One wrapped title line, in font pixels relative to its wedge's centre: the
/// text is drawn at `at` after the centre translate and the font scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelLine {
    pub text: String,
    pub at: [i32; 2],
}

/// A wedge's entry label: the band centre in GUI pixels, the wrapped title
/// lines in font pixels, and the item icon's top-left in GUI pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct WedgeLabel {
    pub centre: [f32; 2],
    pub lines: Vec<LabelLine>,
    pub icon: Option<[i32; 2]>,
}

/// The `KBClientConfig` options the radial overlay keeps; `ignoreInvalidKeyChecks`
/// lives on the manager beside the entries it governs, and all of them are
/// persisted in the client config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientOptions {
    /// `KBClientConfig.toggleMenu`: a press toggles the ring instead of holding it.
    pub toggle_menu: bool,
    /// `KBClientConfig.triggerKeymappingOnRelease`: a ring commits on release.
    pub trigger_keymapping_on_release: bool,
    /// `KBClientConfig.clipMouseToMenu`: the option behind the (unported) clamp.
    pub clip_mouse_to_menu: bool,
    /// `KBClientConfig.FONT_SIZE` in tenths, clamped when applied.
    pub font_size_tenths: u16,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            toggle_menu: false,
            trigger_keymapping_on_release: false,
            clip_mouse_to_menu: false,
            font_size_tenths: DEFAULT_FONT_SIZE_TENTHS,
        }
    }
}

impl ClientOptions {
    /// The options the live overlay holds, for serialising.
    pub fn from_radial(radial: &RadialMenu) -> Self {
        Self {
            toggle_menu: radial.toggle,
            trigger_keymapping_on_release: radial.trigger_on_release,
            clip_mouse_to_menu: radial.clip_mouse_to_menu,
            font_size_tenths: radial.font_size_tenths,
        }
    }

    /// Applies decoded options to the live overlay (its open/armed state stays).
    /// The font size goes through the jar's range clamp, so a hand-edited
    /// out-of-range value cannot escape `defineInRange`.
    pub fn apply_to(self, radial: &mut RadialMenu) {
        radial.toggle = self.toggle_menu;
        radial.trigger_on_release = self.trigger_keymapping_on_release;
        radial.clip_mouse_to_menu = self.clip_mouse_to_menu;
        radial.set_font_size_tenths(self.font_size_tenths);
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
    bookmark: Option<usize>,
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
            bookmark: None,
            presses: 0,
            preheld: Vec::new(),
        }
    }

    /// `KeyMappingUtil.press`: take over the bundle's mappings. Returns the
    /// bookmarked mapping the glue holds down, if the bundle has any entries.
    pub fn press(&mut self, keys: &[String], bookmark: Option<usize>) -> Option<String> {
        self.engaged = self.enabled && !keys.is_empty();
        self.held = keys.to_vec();
        self.bookmark = bookmark.filter(|index| *index < keys.len());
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
        let index = self.bookmark?;
        self.held.get(index).map(String::as_str)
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
    let bookmark = keys.bookmark?;
    keys.held.get(bookmark).cloned()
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
            bookmark: None,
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
    /// name. `remove_entry` is the jar's edit list: removing the bookmarked
    /// entry clears the bookmark (`None` is the jar's `-1`), and any other
    /// removal keeps it, clamping only a dangling index.
    pub fn remove_bookmarked_from_active(&mut self) -> Result<String, String> {
        let id = self
            .active
            .clone()
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let bundle = self
            .bundle(&id)
            .ok_or_else(|| "no bundle selected".to_owned())?;
        let Some(index) = bundle.bookmark else {
            return Err("no entry to remove".to_owned());
        };
        let removed = bundle
            .entries
            .get(index)
            .map(|entry| entry.key.clone())
            .ok_or_else(|| "no entry to remove".to_owned())?;
        if !self.remove_entry(&id, index) {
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
        let Some(index) = bundle.bookmark else {
            return Err("no entry to title".to_owned());
        };
        let entry = bundle
            .entries
            .get_mut(index)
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
        let Some(index) = bundle.bookmark else {
            return Err("no entry to icon".to_owned());
        };
        let entry = bundle
            .entries
            .get_mut(index)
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
        let Some(index) = bundle.bookmark else {
            return Err("no entry to move".to_owned());
        };
        let moved = bundle
            .entries
            .get(index)
            .map(|entry| entry.key.clone())
            .ok_or_else(|| "no entry to move".to_owned())?;
        if !self.move_entry(&id, index, direction) {
            return Err("no entry to move".to_owned());
        }
        Ok(moved)
    }

    /// Remove an entry. The jar's edit list clears the bookmark to `-1` when
    /// the removed entry was the bookmarked one; any other removal keeps the
    /// bookmark and only clamps a now-dangling index to the new last one.
    pub fn remove_entry(&mut self, id: &str, index: usize) -> bool {
        let Some(bundle) = self.bundle_mut(id) else {
            return false;
        };
        if index >= bundle.entries.len() {
            return false;
        }
        bundle.entries.remove(index);
        if bundle.bookmark == Some(index) {
            // `KeyBundleModificationScreen`: setBookmark(-1) before remove.
            bundle.bookmark = None;
        } else if let Some(bookmark) = bundle.bookmark
            && bookmark >= bundle.entries.len()
        {
            bundle.bookmark = bundle.entries.len().checked_sub(1);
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
        if bundle.bookmark == Some(index) {
            bundle.bookmark = Some(other);
        } else if bundle.bookmark == Some(other) {
            bundle.bookmark = Some(index);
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
        bundle.bookmark = Some(index);
        true
    }

    /// The overlay's right click on wedge `index` (`KeybindSelectionOverlay`):
    /// the jar sets the bookmark to `-1` when it already named that wedge and
    /// moves it there otherwise. Returns the bookmark after the click (`None`
    /// is the jar's `-1`); an unknown bundle or a wedge past the entries is a
    /// refusal that changes nothing.
    pub fn toggle_bookmark(&mut self, id: &str, index: usize) -> Result<Option<usize>, String> {
        let bundle = self
            .bundle_mut(id)
            .ok_or_else(|| format!("unknown bundle {id:?}"))?;
        if index >= bundle.entries.len() {
            return Err(format!("{index} is not a wedge of {:?}", bundle.name));
        }
        bundle.bookmark = if bundle.bookmark == Some(index) {
            None
        } else {
            Some(index)
        };
        Ok(bundle.bookmark)
    }

    /// The entry a trigger fires, if the bundle has one.
    pub fn bookmarked(&self, id: &str) -> Option<&KeyEntry> {
        let bundle = self.bundle(id)?;
        bundle.entries.get(bundle.bookmark?)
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
            match bundle.bookmark {
                Some(index) => out.push_str(&index.to_string()),
                None => out.push_str("-1"),
            }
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

/// Decode the jar's bundle array: every bundle carries id, name and entries
/// and may carry bookmark (the codec's `optionalFieldOf("bookmark", -1)`);
/// every entry exactly key, title and icon.
fn parse_bundles(items: &[Json]) -> Result<Vec<Bundle>, String> {
    let mut bundles = Vec::with_capacity(items.len());
    for item in items {
        let fields = item.as_object().ok_or("a bundle is not an object")?;
        if fields.len() < 3 || fields.len() > 4 {
            return Err("a bundle needs id, name, entries and optionally bookmark".to_owned());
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
                "bookmark" => {
                    // The jar's raw int: -1 (or any negative) is no bookmark.
                    let number = value.as_number().ok_or("bookmark is not a number")?;
                    bookmark = usize::try_from(number).ok();
                }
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
            bookmark,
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
    out.push_str(",\"font_size\":");
    out.push_str(&options.font_size_tenths.to_string());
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
        // The font size is the one non-boolean option; it is kept in tenths so
        // the reader stays integer-only, and `apply_to` clamps it to the jar's
        // range.
        if key == "font_size" {
            let number = value
                .as_number()
                .ok_or_else(|| format!("option {key:?} is not an integer"))?;
            // The reader is integer-only and unsigned; a negative value is
            // below the jar's range and `apply_to` clamps it to the minimum.
            let clamped = u16::try_from(number.max(0));
            options.font_size_tenths = clamped.unwrap_or(MAX_FONT_SIZE_TENTHS);
            continue;
        }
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
    /// An integer: the bookmark is signed (`-1` is the jar's no-bookmark) and
    /// the font size is a small non-negative count of tenths.
    Num(i64),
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
    fn as_number(&self) -> Option<i64> {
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
            Some(b'0'..=b'9' | b'-') => {
                let start = self.pos;
                if self.src[self.pos] == b'-' {
                    self.pos += 1;
                }
                while self
                    .src
                    .get(self.pos)
                    .is_some_and(|byte| byte.is_ascii_digit())
                {
                    self.pos += 1;
                }
                let text = std::str::from_utf8(&self.src[start..self.pos])
                    .map_err(|_| "bad number".to_owned())?;
                text.parse::<i64>()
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
        assert_eq!(
            m.bundles()[0].bookmark,
            None,
            "a fresh bundle has the jar's -1"
        );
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
            m.bookmarked(&bundle_id),
            None,
            "a bundle with no bookmark fires nothing"
        );
        assert!(m.bookmark(&bundle_id, 0));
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
    fn a_bundle_carries_no_bookmark_until_one_is_picked() {
        // The jar's KeyBindBundle: `Codec.INT.optionalFieldOf("bookmark", -1)`,
        // so a fresh bundle - and one that only gained entries - has no
        // bookmark, and `getBookmarked()` answers null for it.
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("entry");
        assert_eq!(m.bundles()[0].bookmark, None);
        assert_eq!(m.bookmarked(&bundle_id), None);
        assert!(m.bookmark(&bundle_id, 0));
        assert_eq!(
            m.bookmarked(&bundle_id).map(|e| e.key.as_str()),
            Some("key.jump")
        );
    }

    #[test]
    fn the_overlays_right_click_toggles_the_bookmarked_wedge() {
        // KeybindSelectionOverlay.mouseClick: a right release on the
        // bookmarked wedge sets the bookmark to -1; on any other wedge it
        // moves there (and the manager writes the config).
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry_to_active("key.jump").expect("first entry");
        m.add_entry_to_active("key.sprint").expect("second entry");
        assert_eq!(m.toggle_bookmark(&bundle_id, 1), Ok(Some(1)));
        assert_eq!(m.bundles()[0].bookmark, Some(1));
        assert_eq!(m.toggle_bookmark(&bundle_id, 1), Ok(None));
        assert_eq!(m.bundles()[0].bookmark, None);
        assert_eq!(m.toggle_bookmark(&bundle_id, 0), Ok(Some(0)));
        assert!(m.toggle_bookmark(&bundle_id, 9).is_err());
        assert_eq!(
            m.bundles()[0].bookmark,
            Some(0),
            "a bad wedge changes nothing"
        );
        assert!(m.toggle_bookmark("nope", 0).is_err());
    }

    #[test]
    fn removing_the_bookmarked_entry_clears_it_instead_of_falling_back() {
        let mut m = with_one();
        let bundle_id = id(&m);
        m.add_entry(&bundle_id, "key.jump", "Jump", "minecraft:stone")
            .expect("first");
        m.add_entry(&bundle_id, "key.sprint", "Sprint", "minecraft:feather")
            .expect("second");
        m.bookmark(&bundle_id, 1);
        assert!(m.remove_entry(&bundle_id, 1));
        assert_eq!(
            m.bundles()[0].bookmark,
            None,
            "the jar's edit list clears the removed bookmark to -1"
        );
        assert_eq!(m.bookmarked(&bundle_id).map(|e| e.key.as_str()), None);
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
        assert_eq!(m.bundles()[0].bookmark, Some(1));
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
        assert!(RadialMenu::opens(2, None));
        assert_eq!(RadialMenu::highlight(2, Some(0)), Some(0));
        assert_eq!(RadialMenu::highlight(2, Some(1)), Some(1));
        assert_eq!(RadialMenu::highlight(2, Some(2)), None);
        assert_eq!(RadialMenu::highlight(2, None), None);
    }

    #[test]
    fn a_single_entry_ring_is_one_full_annulus_wedge() {
        // A cleared bookmark opens the ring even for one entry, so the
        // geometry has to paint it: one wedge spanning the whole circle.
        assert!(!RadialMenu::opens(1, Some(0)));
        assert!(RadialMenu::opens(1, None));
        assert_eq!(RadialMenu::wedge_span(0, 1).map(|w| w.span), Some(360.0));
        assert_eq!(RadialMenu::torus_quads(0, 1).len(), TORUS_DRAWS as usize);
    }

    #[test]
    fn a_bundle_with_no_bookmark_opens_the_ring_even_for_one_entry() {
        // RadialKeyMapping.onClick: the direct dispatch needs
        // `getBookmarked() != null`, so a cleared bookmark (the jar's -1) opens
        // the ring even for a single entry; with a bookmark a single entry
        // still fires directly. A one-wedge ring is the full annulus.
        let mut menu = RadialMenu::new();
        assert!(menu.press(1, None));
        assert!(menu.open);
        menu.open = false;
        assert!(!menu.press(1, Some(0)));
        assert!(!menu.open);
        assert!(menu.press(2, None));
        assert!(menu.open);
        assert_eq!(RadialMenu::highlight(1, Some(0)), Some(0));
        assert_eq!(RadialMenu::highlight(1, None), None);
        assert_eq!(RadialMenu::highlight(2, Some(1)), Some(1));
        assert_eq!(RadialMenu::highlight(2, None), None);
        assert!(
            RadialMenu::band(0, 1, [400.0, 240.0]).is_some(),
            "a one-entry ring is still painted"
        );
    }

    #[test]
    fn the_two_wedge_bands_are_inside_their_own_sectors() {
        // Wedge 0 of a two-entry ring is the top half, wedge 1 the bottom:
        // each band sits at its wedge's middle, 70 GUI px from the centre.
        let gui = [400.0, 240.0];
        let first = RadialMenu::band(0, 2, gui).expect("wedge 0");
        let second = RadialMenu::band(1, 2, gui).expect("wedge 1");
        assert!(
            first[1] + first[3] <= gui[1] / 2.0,
            "wedge 0 is above the centre"
        );
        assert!(second[1] >= gui[1] / 2.0, "wedge 1 is below the centre");
        for (index, band) in [first, second].into_iter().enumerate() {
            let centre = [band[0] + band[2] / 2.0, band[1] + band[3] / 2.0];
            // sector_contains takes points relative to the screen centre.
            let relative = [centre[0] - gui[0] / 2.0, centre[1] - gui[1] / 2.0];
            assert!(
                RadialMenu::sector_contains(relative, index, 2),
                "band {index} centre outside its wedge"
            );
        }
    }

    #[test]
    fn the_torus_constants_are_the_jars() {
        // RadialMenuRenderer: INNER/OUTER/MIDDLE_DISTANCE, DRAWS, and the
        // drawTorus alphas.
        assert_eq!(TORUS_INNER, 40.0);
        assert_eq!(TORUS_OUTER, 100.0);
        assert_eq!(TORUS_MIDDLE, (TORUS_INNER + TORUS_OUTER) / 2.0);
        assert_eq!(TORUS_DRAWS, 300);
        assert_eq!(WEDGE_ALPHA, 0.6);
        assert_eq!(HIGHLIGHT_ALPHA, 0.7);
    }

    #[test]
    fn a_wedge_spans_its_slice_starting_half_a_wedge_before_the_top() {
        // The jar: startAngle = -90 + 360*(-0.5 + i)/count, sizeAngle = 360/count.
        assert_eq!(RadialMenu::wedge_span(0, 0), None);
        assert_eq!(RadialMenu::wedge_span(2, 2), None);
        let first = RadialMenu::wedge_span(0, 2).expect("wedge 0");
        assert_eq!((first.start, first.span), (-180.0, 180.0));
        let second = RadialMenu::wedge_span(1, 2).expect("wedge 1");
        assert_eq!((second.start, second.span), (0.0, 180.0));
        let starts: Vec<f32> = (0..3)
            .filter_map(|i| RadialMenu::wedge_span(i, 3))
            .map(|wedge| wedge.start)
            .collect();
        assert_eq!(starts, vec![-150.0, -30.0, 90.0]);
        let span = RadialMenu::wedge_span(0, 3).expect("wedge").span;
        assert!((span - 120.0).abs() < 1e-4);
    }

    #[test]
    fn torus_quads_fill_the_annulus_between_inner_and_outer_inside_the_wedge() {
        let quads = RadialMenu::torus_quads(1, 3);
        assert_eq!(quads.len(), 100, "300 draws over a 120-degree wedge");
        for quad in &quads {
            for point in quad {
                let radius = point[0].hypot(point[1]);
                assert!(
                    (TORUS_INNER - 1e-3..=TORUS_OUTER + 1e-3).contains(&radius),
                    "{point:?} radius {radius}"
                );
                assert!(
                    RadialMenu::sector_contains(*point, 1, 3),
                    "{point:?} outside wedge 1"
                );
            }
        }
        let first = quads[0];
        // A quad is [outer(a0), outer(a1), inner(a1), inner(a0)].
        let outer = first[0][0].hypot(first[0][1]);
        assert!((outer - TORUS_OUTER).abs() < 1e-3);
        let inner = first[3][0].hypot(first[3][1]);
        assert!((inner - TORUS_INNER).abs() < 1e-3);
        // Neighbouring quads share both edge vertices: no gap in the sector.
        assert_eq!(quads[0][1], quads[1][0]);
        assert_eq!(quads[0][2], quads[1][3]);
    }

    #[test]
    fn a_point_is_inside_a_wedge_only_within_the_annulus_and_its_angle() {
        assert!(RadialMenu::sector_contains([0.0, -70.0], 0, 2));
        assert!(!RadialMenu::sector_contains([0.0, -70.0], 1, 2));
        assert!(RadialMenu::sector_contains([0.0, 70.0], 1, 2));
        assert!(
            !RadialMenu::sector_contains([0.0, -10.0], 0, 2),
            "the hole is no wedge"
        );
        assert!(
            !RadialMenu::sector_contains([0.0, -105.0], 0, 2),
            "past OUTER is no wedge"
        );
        assert!(
            RadialMenu::sector_contains([70.0, 0.0], 0, 2),
            "wedge 0 ends at 0 degrees"
        );
        assert!(
            RadialMenu::sector_contains([70.0, 0.0], 1, 2),
            "wedge 1 starts at 0 degrees"
        );
        assert!(
            RadialMenu::sector_contains([-70.0, 0.0], 0, 2),
            "wraps across -180"
        );
        assert!(
            !RadialMenu::sector_contains([65.8, -23.9], 0, 3),
            "wedge 0 of 3 ends at -30"
        );
        assert!(
            RadialMenu::sector_contains([65.8, -23.9], 1, 3),
            "wedge 1 of 3 spans -30..90"
        );
    }

    #[test]
    fn the_wedge_alpha_is_the_jars_six_tenths_and_seven_for_the_highlight() {
        assert_eq!(RadialMenu::wedge_alpha(0, None, None), WEDGE_ALPHA);
        assert_eq!(RadialMenu::wedge_alpha(1, None, Some(1)), HIGHLIGHT_ALPHA);
        assert_eq!(
            RadialMenu::wedge_alpha(0, Some(0), Some(1)),
            HIGHLIGHT_ALPHA
        );
        assert_eq!(RadialMenu::wedge_alpha(2, Some(0), Some(1)), WEDGE_ALPHA);
    }

    #[test]
    fn the_sample_band_sits_at_the_middle_of_its_wedge_in_gui_pixels() {
        let gui = [400.0, 240.0];
        let band = RadialMenu::band(0, 2, gui).expect("wedge 0");
        let centre = [band[0] + band[2] / 2.0, band[1] + band[3] / 2.0];
        assert!((centre[0] - 200.0).abs() < 0.01);
        assert!((centre[1] - (120.0 - TORUS_MIDDLE)).abs() < 0.01);
        for point in [[band[0], band[1]], [band[0] + band[2], band[1] + band[3]]] {
            let radius = (point[0] - 200.0).hypot(point[1] - 120.0);
            assert!(
                (TORUS_INNER..=TORUS_OUTER).contains(&radius),
                "corner {point:?} radius {radius}"
            );
        }
        assert_eq!(RadialMenu::band(0, 2, [0.0, 0.0]), None);
    }

    #[test]
    fn segment_colours_are_the_jars_alternation_with_an_indigo_last_wedge_of_an_odd_ring() {
        // The jar's own constants (RadialMenuRenderer), pinned by value.
        assert_eq!(SEGMENT_BLUE, [0.15, 0.35, 0.85]);
        assert_eq!(SEGMENT_TEAL, [0.1, 0.65, 0.65]);
        assert_eq!(SEGMENT_INDIGO, [0.25, 0.2, 0.7]);
        assert_eq!(SEGMENT_HOVERED, [1.0, 0.55, 0.1]);
        assert_eq!(SEGMENT_BOOKMARKED, [0.85, 0.1, 0.15]);
        // An even ring alternates blue/teal.
        assert_eq!(RadialMenu::segment_color(0, 4, None, None), SEGMENT_BLUE);
        assert_eq!(RadialMenu::segment_color(1, 4, None, None), SEGMENT_TEAL);
        assert_eq!(RadialMenu::segment_color(2, 4, None, None), SEGMENT_BLUE);
        assert_eq!(RadialMenu::segment_color(3, 4, None, None), SEGMENT_TEAL);
        // An odd ring paints its last wedge indigo, so it and the first differ.
        assert_eq!(RadialMenu::segment_color(0, 3, None, None), SEGMENT_BLUE);
        assert_eq!(RadialMenu::segment_color(1, 3, None, None), SEGMENT_TEAL);
        assert_eq!(RadialMenu::segment_color(2, 3, None, None), SEGMENT_INDIGO);
        // The jar's `count > 1` guard: a single wedge is blue, never indigo.
        assert_eq!(RadialMenu::segment_color(0, 1, None, None), SEGMENT_BLUE);
    }

    #[test]
    fn the_bookmark_recolours_its_wedge_and_hover_outranks_it() {
        // BOOKMARKED wins over the alternation and over the odd last wedge.
        assert_eq!(
            RadialMenu::segment_color(1, 3, None, Some(1)),
            SEGMENT_BOOKMARKED
        );
        assert_eq!(
            RadialMenu::segment_color(2, 3, None, Some(2)),
            SEGMENT_BOOKMARKED
        );
        // HOVERED is checked first in the jar, so it wins over the bookmark.
        assert_eq!(
            RadialMenu::segment_color(0, 3, Some(0), Some(1)),
            SEGMENT_HOVERED
        );
        assert_eq!(
            RadialMenu::segment_color(1, 3, Some(0), Some(1)),
            SEGMENT_BOOKMARKED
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
        // centre and wedge 0 stays above wedge 1 (clockwise from the top).
        let menu = RadialMenu::new();
        let measure = |text: &str| text.chars().count() as f32 * 6.0;
        let gui = [400.0, 240.0];
        let zero = menu.label(0, 2, "A", true, gui, measure).expect("wedge 0");
        let one = menu.label(1, 2, "A", true, gui, measure).expect("wedge 1");
        let band_zero = RadialMenu::band(0, 2, gui).expect("band 0");
        let band_one = RadialMenu::band(1, 2, gui).expect("band 1");
        let zero_centre = band_zero[0] + band_zero[2] / 2.0;
        let one_centre = band_one[0] + band_one[2] / 2.0;
        assert!((zero.centre[0] - zero_centre).abs() < 0.01);
        assert!((one.centre[0] - one_centre).abs() < 0.01);
        assert!(zero.centre[1] < gui[1] / 2.0, "wedge 0 is above centre");
        assert!(one.centre[1] > gui[1] / 2.0, "wedge 1 is below centre");
        assert_eq!(zero.lines.len(), 1);
        assert_eq!(zero.lines[0].text, "A");
        assert!(zero.icon.is_some());
        assert!(
            menu.label(0, 0, "A", false, gui, measure).is_none(),
            "no ring, no label"
        );
    }

    #[test]
    fn a_longer_title_wraps_into_more_lines_at_a_larger_font_size() {
        // The wrap width is the wedge's width in font pixels divided by the
        // scale, as the jar's getTextWidth does: a bigger font fits fewer
        // characters per line, so the same title takes more lines.
        let measure = |text: &str| text.chars().count() as f32 * 6.0;
        let gui = [400.0, 240.0];
        let mut menu = RadialMenu::new();
        menu.set_font_size_tenths(7);
        let small = menu
            .label(0, 2, "ABCDE", false, gui, measure)
            .expect("small");
        menu.set_font_size_tenths(20);
        let large = menu
            .label(0, 2, "ABCDE", false, gui, measure)
            .expect("large");
        assert_eq!(small.lines.len(), 1);
        assert!(large.lines.len() > small.lines.len(), "{:?}", large.lines);
        let band = RadialMenu::band(0, 2, gui).expect("band");
        let width = (band[2] - 8.0) / 2.0;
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
    fn the_config_writes_the_jars_minus_one_and_reads_it_back() {
        // The jar's codec writes the raw int (-1 for no bookmark) and a
        // missing field reads back as -1 (`optionalFieldOf`).
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("entry");
        let text = config_to_json(&m, &RadialMenu::new());
        assert!(text.contains("\"bookmark\":-1"), "{text}");
        let (back, _) = config_from_json(&text).expect("our own config decodes");
        assert_eq!(back.bundles()[0].bookmark, None);
        let again = m.to_json();
        let read = Manager::from_json(&again).expect("the -1 decodes");
        assert_eq!(read.bundles()[0].bookmark, None);
        let (absent, _) =
            config_from_json("{\"bundles\":[{\"id\":\"x\",\"name\":\"n\",\"entries\":[]}]}")
                .expect("a missing bookmark is the jar's -1 default");
        assert_eq!(absent.bundles()[0].bookmark, None);
    }

    #[test]
    fn toggle_menu_keeps_the_overlay_open_until_the_second_press() {
        let mut menu = RadialMenu::new();
        assert!(menu.press(2, None));
        assert!(menu.open);
        menu.release();
        assert!(!menu.open, "the default is hold-to-open");
        menu.toggle = true;
        assert!(menu.press(2, None));
        menu.release();
        assert!(menu.open, "toggleMenu keeps the overlay after release");
        assert!(
            !menu.press(2, None),
            "a second press closes a toggled overlay"
        );
    }

    #[test]
    fn a_wedge_press_holds_its_mapping_until_the_release() {
        // The jar's overlay presses and holds the picked wedge's mapping
        // (`currentlyPressing`) until the button's release; a closed ring has
        // nothing to hold.
        let mut menu = RadialMenu::new();
        assert_eq!(menu.hold("key.sprint"), None, "a closed ring holds nothing");
        assert!(menu.press(2, None));
        assert_eq!(menu.hold("key.sprint"), Some("key.sprint"));
        assert_eq!(menu.holding(), Some("key.sprint"));
        assert_eq!(menu.hold_count(), 1);
        assert_eq!(menu.let_go(), Some("key.sprint".to_owned()));
        assert_eq!(menu.hold_count(), 0);
        assert_eq!(menu.let_go(), None, "a release spends the hold once");
    }

    #[test]
    fn closing_the_ring_keeps_the_hold_for_the_glue_to_restore() {
        // `close` in the jar sets `currentlyPressing` to null and runs
        // `restoreAll`; the port keeps the held name until the glue restores
        // it, so a ring closed by the key's release cannot leak a held mapping.
        let mut menu = RadialMenu::new();
        menu.press(2, None);
        menu.hold("key.jump");
        menu.release();
        assert!(!menu.open);
        assert_eq!(menu.holding(), Some("key.jump"));
        assert_eq!(menu.let_go(), Some("key.jump".to_owned()));
    }

    #[test]
    fn a_toggled_ring_closes_when_the_picked_wedge_is_released() {
        // The jar's `mouseClick`: a left release of the held mapping runs
        // `KeyMappingUtil.release`, then `closeAndGrabMouse(false)` when
        // `KBClientConfig.toggleMenu` is on ("picked something, we're done").
        let mut menu = RadialMenu::new();
        menu.toggle = true;
        assert!(menu.press(2, None));
        assert_eq!(menu.hold("key.sprint"), Some("key.sprint"));
        let picked = menu.release_picked();
        assert_eq!(picked, Some(("key.sprint".to_owned(), true)));
        assert!(
            !menu.open,
            "toggleMenu closes the ring after the picked release"
        );
    }

    #[test]
    fn a_held_ring_stays_open_when_the_picked_wedge_is_released() {
        // Without toggleMenu the release only lets the mapping go; the ring is
        // held open by the bundle key.
        let mut menu = RadialMenu::new();
        assert!(menu.press(2, None));
        menu.hold("key.sprint");
        assert_eq!(
            menu.release_picked(),
            Some(("key.sprint".to_owned(), false))
        );
        assert!(menu.open, "the held ring stays open after the release");
        // A release with nothing picked is a no-op, even on a toggled ring.
        menu.toggle = true;
        assert_eq!(menu.release_picked(), None);
        assert!(menu.open);
    }

    #[test]
    fn a_taken_over_key_press_dispatches_the_bookmarked_mapping() {
        let mut keys = PriorityKeys::new();
        let down = keys.press(&["key.jump".into(), "key.sprint".into()], Some(0));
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
        keys.press(&["key.jump".into(), "key.sprint".into()], Some(1));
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
        menu.press(2, None);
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
        assert!(
            !menu.press(1, Some(0)),
            "a single entry dispatches on the press"
        );
        assert!(
            menu.press(1, None),
            "no bookmark has nothing to dispatch, so the ring opens"
        );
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
        let down = keys.press(&["key.jump".into(), "key.sprint".into()], Some(0));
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
        keys.press(&["key.jump".into(), "key.sprint".into()], Some(1));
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
        keys.press(&["key.jump".into(), "key.sprint".into()], Some(0));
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
    fn removing_the_bookmarked_entry_clears_the_bookmark() {
        // Screen Remove route: bookmarked sprint (index 1 of 2) is removed;
        // the jar clears the bookmark to -1, so the port reads None (not a
        // clamp to the new last index).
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
            None,
            "the jar's edit list sets the bookmark to -1 before removing it"
        );
        assert_eq!(m.bookmarked(&bundle_id).map(|e| e.key.as_str()), None);
        // Re-adding an entry does not restore a bookmark: a fresh entry has none.
        m.add_entry(&bundle_id, "key.sprint", "key.sprint", "minecraft:stone")
            .expect("re-added entry");
        assert_eq!(m.bundles()[0].bookmark, None);
    }

    #[test]
    fn removing_another_entry_keeps_the_bookmark() {
        // Removing a non-bookmarked entry leaves the bookmark index alone; the
        // existing dangling clamp still handles a bookmark past the new end.
        let mut m = with_one();
        let bundle_id = id(&m);
        for key in ["key.jump", "key.sprint", "key.attack"] {
            m.add_entry(&bundle_id, key, key, "minecraft:stone")
                .expect("entry");
        }
        assert!(m.bookmark(&bundle_id, 1));
        assert!(m.remove_entry(&bundle_id, 0));
        assert_eq!(
            m.bundles()[0].bookmark,
            Some(1),
            "a lower-index removal keeps the bookmark"
        );
        // Bookmark on the last entry, remove the lower one: the clamp keeps it
        // in range instead of dangling.
        assert!(m.bookmark(&bundle_id, 1));
        assert!(m.remove_entry(&bundle_id, 0));
        assert_eq!(m.bundles()[0].bookmark, Some(0));
    }

    #[test]
    fn removing_the_only_entry_leaves_an_empty_bundle_with_no_bookmark() {
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        let bundle_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&bundle_id, 0));
        let removed = m
            .remove_bookmarked_from_active()
            .expect("the only entry is removed");
        assert_eq!(removed, "key.jump");
        assert!(m.bundles()[0].entries.is_empty());
        assert_eq!(m.bundles()[0].bookmark, None);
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
        assert!(m.bookmark(&bundle_id, 0));
        let moved = m
            .move_bookmarked_clockwise_in_active()
            .expect("a two-entry bundle can move its bookmarked entry");
        assert_eq!(moved, "key.jump");
        let bundle = &m.bundles()[0];
        assert_eq!(bundle.entries[0].key, "key.sprint");
        assert_eq!(bundle.entries[1].key, "key.jump");
        assert_eq!(bundle.bookmark, Some(1));
        // A single-entry bundle cannot move: refused, order unchanged.
        let mut single = with_one();
        single.add_entry_to_active("key.jump").expect("one entry");
        let single_id = single.bundles()[0].id.clone();
        assert!(single.bookmark(&single_id, 0));
        assert!(single.move_bookmarked_clockwise_in_active().is_err());
        assert_eq!(single.bundles()[0].entries[0].key, "key.jump");
        assert_eq!(single.bundles()[0].bookmark, Some(0));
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
        let first_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&first_id, 0));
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
        assert_eq!(bundle.bookmark, Some(2));
        // Clockwise from there wraps 2 -> 0 (the plain-Move differential).
        m.move_bookmarked_in_active(Direction::Clockwise)
            .expect("clockwise wraps forward");
        assert_eq!(m.bundles()[0].bookmark, Some(0));
        assert_eq!(m.bundles()[0].entries[0].key, "key.jump");
    }

    #[test]
    fn setting_a_title_replaces_only_the_bookmarked_title() {
        // EditKeyScreen rule: the mapping key is immutable, only the title
        // changes; the route returns the entry's key for the notice.
        let mut m = with_one();
        m.add_entry_to_active("key.jump").expect("one entry");
        m.add_entry_to_active("key.sprint").expect("second entry");
        let bundle_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&bundle_id, 0));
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
        let bundle_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&bundle_id, 0));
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
        let bundle_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&bundle_id, 0));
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
        let bundle_id = m.bundles()[0].id.clone();
        assert!(m.bookmark(&bundle_id, 0));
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
    fn the_title_boxs_enter_hands_the_focus_to_the_icon_box() {
        // The jar's title box is an `EnterEditBox` whose `onEnter` focuses the
        // icon box (`KeyBundleModificationScreen.java:192-195`); the other
        // three fields' Enter keeps running their own action. The chain ends
        // at the icon box: its Enter runs Set icon, never another focus move.
        assert_eq!(enter_focus_target(EditField::Title), Some(EditField::Icon));
        assert_eq!(enter_focus_target(EditField::Name), None);
        assert_eq!(enter_focus_target(EditField::Mapping), None);
        assert_eq!(enter_focus_target(EditField::Icon), None);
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
    fn the_hovered_wedge_is_the_one_under_the_cursor_angle() {
        // The jar's `getElementUnderMouse`: nothing within 10 GUI px of the
        // centre, otherwise the wedge whose centre is nearest the cursor's
        // angle (no inner-radius check - the ring's hole still selects).
        let gui = [1280.0, 720.0];
        let centre = [640.0, 360.0];
        let at = |degrees: f32, radius: f32| {
            [
                centre[0] + degrees.to_radians().cos() * radius,
                centre[1] + degrees.to_radians().sin() * radius,
            ]
        };
        // Two wedges: 0 is centred at the top (-90 deg), 1 at the bottom.
        assert_eq!(RadialMenu::hovered(at(-90.0, 70.0), gui, 2, false), Some(0));
        assert_eq!(RadialMenu::hovered(at(90.0, 70.0), gui, 2, false), Some(1));
        assert_eq!(RadialMenu::hovered(at(0.0, 70.0), gui, 2, false), Some(1));
        assert_eq!(RadialMenu::hovered(at(180.0, 70.0), gui, 2, false), Some(0));
        // Three wedges, clockwise from the top.
        for (index, middle) in [(0, -90.0), (1, 30.0), (2, 150.0)] {
            assert_eq!(
                RadialMenu::hovered(at(middle, 70.0), gui, 3, false),
                Some(index)
            );
        }
        // The dead zone: the jar's `distanceFromCenter > 10`.
        assert_eq!(RadialMenu::hovered(centre, gui, 2, false), None);
        assert_eq!(
            RadialMenu::hovered([centre[0] + 7.0, centre[1]], gui, 2, false),
            None
        );
        assert_eq!(
            RadialMenu::hovered([centre[0] + 11.0, centre[1]], gui, 2, false),
            Some(1)
        );
    }

    #[test]
    fn the_hover_outer_bound_is_asked_only_when_the_caller_wants_it() {
        // `trackOffCircleMouse()` is true by default, so the overlay's render
        // passes `!true = false` and a cursor past OUTER still selects; the
        // edit screen asks for the bound. The rim itself is inside (the jar
        // drops only `distance > OUTER`).
        let gui = [1280.0, 720.0];
        let below = |distance: f32| [640.0, 360.0 + distance];
        assert_eq!(RadialMenu::hovered(below(150.0), gui, 2, false), Some(1));
        assert_eq!(RadialMenu::hovered(below(150.0), gui, 2, true), None);
        assert_eq!(RadialMenu::hovered(below(100.0), gui, 2, true), Some(1));
    }

    #[test]
    fn the_hover_growth_rises_at_the_jars_frame_rate_and_decays() {
        let mut hover = Hover::new();
        // The first read starts the jar's clock (`lastUpdate` at construction).
        hover.tick(1_000, Some(0), 2);
        hover.tick(1_010, Some(0), 2);
        assert_eq!(hover.grow(0), 0, "no step inside 25 ms");
        // At the jar's 1000/40 ms cap the hovered wedge grows one step and
        // its rim widens one GUI pixel (`OUTER + 10 * (grow / 10)`).
        hover.tick(1_025, Some(0), 2);
        assert_eq!(hover.grow(0), 1);
        assert_eq!(hover.outer_radius(0), TORUS_OUTER + 1.0);
        for step in 1..=20 {
            hover.tick(1_025 + 25 * step, Some(0), 2);
        }
        assert_eq!(hover.grow(0), HOVER_GROW_MAX, "the growth caps at 10");
        assert_eq!(hover.outer_radius(0), TORUS_OUTER + 10.0);
        // Moving the hover to the other wedge decays the first, grows the second.
        hover.tick(1_600, Some(1), 2);
        assert_eq!((hover.grow(0), hover.grow(1)), (9, 1));
        // Closing the ring clears it (the jar's `clearState`).
        hover.clear();
        assert_eq!((hover.grow(0), hover.grow(1)), (0, 0));
        assert_eq!(hover.outer_radius(1), TORUS_OUTER);
    }

    #[test]
    fn hover_growth_pads_to_the_ring_size_and_ignores_wedges_it_has_not() {
        let mut hover = Hover::new();
        hover.tick(0, Some(2), 4);
        hover.tick(25, Some(2), 4);
        assert_eq!(
            (0..4).map(|index| hover.grow(index)).collect::<Vec<_>>(),
            vec![0, 0, 1, 0]
        );
        assert_eq!(hover.grow(9), 0, "an index past the ring reads no growth");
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
