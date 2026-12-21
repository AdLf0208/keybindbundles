//! KeyBind Bundles for Horizon — the first slice: the mod's two controls keys,
//! the bundle model and its JSON codec, a bundle screen with real widgets, a
//! parsed command readout and the trigger that dispatches the bookmarked mapping.
//!
//! The artefact (`keybindbundles-1.5.0.jar`) is a client-only mod: two registered
//! `KeyMapping`s, a bundle manager persisted as JSON, an edit screen with a name
//! box and buttons, and a radial key mapping that takes over other mappings when
//! its bundle is pressed. All of that is the client half of the SDK:
//! `register_key_mapping`, `consume_click`, `mod_screen_open`, real widgets and
//! `click_mapping`. Every rule lives in [`runtime`] and is unit-tested without
//! the game; this file reads the host, calls those rules and writes the result.
pub mod runtime;

use std::sync::{Mutex, MutexGuard};

use mod_api::client::hud_layout::{GuiDraw, PoseOp};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::item::item_stack::ItemStack;
use mod_api::{
    self, ClientHost, ClientTickPostEvent, CommandEvent, Compound, Config, ConfigKind,
    ConfigLoadingEvent, ConfigPath, ConfigReloadingEvent, Flow, GuiLayer, GuiLayerDrawEvent,
    GuiLayerPlacement, Hooks, HostSide, KeyMappingPreEvent, KeyRegistration, MouseButtonPreEvent,
    RegisterConfigsEvent, RegisterGuiLayersEvent, Registrar, RegistrationContext,
    ScreenCharTypedPreEvent, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenRenderPostEvent, Tag, Text,
};
use runtime::{DeleteConfirm, Hover, MOD_ID, Manager, NameEditor, PriorityKeys, RadialMenu};

/// The HUD layer the radial ring is painted on, above everything else.
const RADIAL_LAYER_ID: &str = "keybindbundles:radial";
/// The wedge label's colour: the jar's `0xCCFFFFFF` (white, mostly opaque).
const RADIAL_LABEL_COLOUR: u32 = 0xCC_FF_FF_FF;
/// The item icon's side in GUI pixels (one slot).
const RADIAL_ICON_SIZE: f32 = 16.0;

/// Pack the jar's float RGB and `drawTorus` alpha into the draw context's ARGB.
fn wedge_fill(rgb: [f32; 3], alpha: f32) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    (alpha << 24) | (channel(rgb[0]) << 16) | (channel(rgb[1]) << 8) | channel(rgb[2])
}

/// GUI constants, all in GUI pixels.
const PANEL_WIDTH: f32 = 360.0;
const PANEL_PAD: f32 = 8.0;
const TITLE_HEIGHT: f32 = 14.0;
const FIELD_HEIGHT: f32 = 20.0;
const ROW_HEIGHT: f32 = 18.0;
const BUTTON_WIDTH: f32 = 92.0;
const BUTTON_GAP: f32 = 6.0;
const PANEL_TOP_FRACTION: f32 = 0.16;

const PANEL_COLOUR: u32 = 0xF0_10_10_10;
const LABEL_COLOUR: u32 = 0xFF_FF_FF_FF;
const MUTED_COLOUR: u32 = 0xFF_B0_B0_B0;
const ACTIVE_COLOUR: u32 = 0xFF_7F_FF_7F;
const EMPTY_COLOUR: u32 = 0xFF_FF_AA_55;

/// The screen while it is open: a bundle-name field and button, a
/// mapping-name field and its Add-entry button, and Select/Delete.
struct Screen {
    widgets: Widgets,
    name: WidgetId,
    add: WidgetId,
    mapping: WidgetId,
    add_entry: WidgetId,
    remove_entry: WidgetId,
    move_entry: WidgetId,
    entry_title: WidgetId,
    set_title: WidgetId,
    entry_icon: WidgetId,
    set_icon: WidgetId,
    pick: WidgetId,
    next: WidgetId,
    delete: WidgetId,
    /// The button that opens the jar's one-field `EditBoxScreen` dialog.
    new_bundle: WidgetId,
    /// The key-selection overlay, a second view of this same mod screen.
    picker: KeyPicker,
    /// The bundle-name dialog, a third view of this same mod screen.
    edit_box: NameEditorView,
    /// The jar's `ConfirmScreen` for deleting a bundle, a fourth view.
    delete_confirm: DeleteConfirmView,
}

/// The jar's `ConfirmScreen` view for deleting a bundle: a message naming the
/// bundle plus Confirm and Cancel over the dialog's pure state, with its own
/// widget set so the edit screen behind it can never take the input.
struct DeleteConfirmView {
    state: DeleteConfirm,
    widgets: Widgets,
    confirm: WidgetId,
    cancel: WidgetId,
}

/// The jar's `EditBoxScreen` view: one text field and a Commit button over the
/// dialog's pure state, with its own widget set so a hidden edit-screen widget
/// can never take the input.
struct NameEditorView {
    state: NameEditor,
    widgets: Widgets,
    field: WidgetId,
    commit: WidgetId,
}

/// The edit screen's key-selection overlay (the jar's
/// `KeybindSelectionOverlay` / `KeyBindListModification`): one button per
/// mapping the pin can dispatch, plus Back. Choosing one fills the edit
/// screen's mapping field; it is a view of the same mod screen, not a new one.
struct KeyPicker {
    /// Whether the overlay is showing instead of the edit widgets.
    open: bool,
    widgets: Widgets,
    /// The offered mappings and their buttons, in catalogue order.
    mappings: Vec<(&'static str, WidgetId)>,
    back: WidgetId,
}

impl Screen {
    /// The widgets of the view showing now: the key-selection overlay while it
    /// is open, otherwise the edit screen. Input routes through this so a click
    /// or keystroke can never reach a widget that is not drawn.
    fn active_widgets(&mut self) -> &mut Widgets {
        if self.edit_box.state.is_open() {
            &mut self.edit_box.widgets
        } else if self.delete_confirm.state.is_open() {
            &mut self.delete_confirm.widgets
        } else if self.picker.open {
            &mut self.picker.widgets
        } else {
            &mut self.widgets
        }
    }

    /// The edit screen's text field a widget id names, if any.
    fn field_of(&self, widget: WidgetId) -> Option<runtime::EditField> {
        if widget == self.name {
            Some(runtime::EditField::Name)
        } else if widget == self.mapping {
            Some(runtime::EditField::Mapping)
        } else if widget == self.entry_title {
            Some(runtime::EditField::Title)
        } else if widget == self.entry_icon {
            Some(runtime::EditField::Icon)
        } else {
            None
        }
    }

    /// The widget id of one of the edit screen's four text fields.
    fn widget_of(&self, field: runtime::EditField) -> WidgetId {
        match field {
            runtime::EditField::Name => self.name,
            runtime::EditField::Mapping => self.mapping,
            runtime::EditField::Title => self.entry_title,
            runtime::EditField::Icon => self.entry_icon,
        }
    }
}

/// Session state. `Hooks` takes `&self`, so the manager lives behind a mutex;
/// every lock covers a few pure calls and cannot poison in practice.
#[derive(Default)]
struct State {
    manager: Manager,
    screen: Option<Screen>,
    /// The mapping the last trigger dispatched, for the parsed status readout.
    dispatched: Option<String>,
    /// How many triggers have fired this session.
    triggers: usize,
    /// The last screen-button action, shown by the status readout (screen hooks
    /// hold an immutable host, so they cannot write a chat line themselves).
    notice: Option<String>,
    /// The radial overlay's pure state (hold-to-open by default).
    radial: RadialMenu,
    /// The jar's `hoverGrows` animation for the ring's wedges.
    hover: Hover,
    /// The wedge the cursor last read during a ring draw, for the parsed
    /// status readout and the painted colours.
    hovered: Option<usize>,
    /// The GUI size in GUI pixels at the last radial layer draw, for the band
    /// geometry's parsed readout.
    gui_size: [u32; 2],
    /// `KeyMappingUtil`'s held mappings while the bundle key is down.
    priority: PriorityKeys,
    /// Whether the trigger mapping was down at the last client tick, for the
    /// press/release edge the takeover follows.
    trigger_down: bool,
    /// The GLFW modifier bits of the last screen press, for the parsed
    /// readout (shift+Move counter-clockwise readback).
    last_modifiers: u32,
    /// The client config text last loaded or written, so a tick writes only a
    /// real change (the pin reloads a changed file once a second).
    saved_config: String,
}

#[derive(Default)]
struct Mod {
    state: Mutex<State>,
}

impl Mod {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("the bundle state lock is held for a few pure calls")
    }

    fn is_open(&self, host: &dyn ClientHost) -> bool {
        host.mod_screen() == Some(MOD_ID) && self.state().screen.is_some()
    }

    fn say(host: &mut dyn ClientHost, line: impl Into<String>) {
        let _ = host.chat_line(Text::literal(line.into()));
    }

    /// The client config's text for the current state, deterministic so the
    /// tick can compare it with what was last saved.
    fn config_text(&self) -> String {
        let state = self.state();
        runtime::config_to_json(&state.manager, &state.radial)
    }

    /// Loads our registered client config (every mod hears every config, so
    /// only our id is applied) and keeps the last on-disk text. A malformed
    /// document keeps the running state and is noticed instead of
    /// half-applied; our own writes echo back through the reload poll and are
    /// skipped, as is an empty file (normalised to the defaults it means).
    fn apply_config(&self, mod_id: &str, text: &str) {
        if mod_id != MOD_ID {
            return;
        }
        let text = if text.trim().is_empty() {
            runtime::config_to_json(&Manager::new(), &RadialMenu::new())
        } else {
            text.to_owned()
        };
        {
            let state = self.state();
            if text == state.saved_config {
                return;
            }
        }
        match runtime::config_from_json(&text) {
            Ok((manager, options)) => {
                let mut state = self.state();
                state.manager = manager;
                options.apply_to(&mut state.radial);
                let normalized = runtime::config_to_json(&state.manager, &state.radial);
                state.saved_config = normalized;
            }
            Err(err) => {
                self.state().notice = Some(format!("config refused: {err}"));
            }
        }
    }

    /// Writes the client config when the state's text differs from the last
    /// saved one. The write goes through the pin's checked per-mod file
    /// service; a refusal is noticed, and the text is retried on the next tick
    /// because the saved text only moves on success.
    fn persist(&self, host: &dyn ClientHost) {
        let text = self.config_text();
        {
            let state = self.state();
            if text == state.saved_config {
                return;
            }
        }
        let outcome = match ConfigPath::new(runtime::CONFIG_FILE) {
            Ok(path) => host
                .config_files()
                .write(&path, text.as_bytes())
                .map_err(|err| err.to_string()),
            Err(err) => Err(err.to_string()),
        };
        let mut state = self.state();
        match outcome {
            Ok(()) => state.saved_config = text,
            Err(err) => state.notice = Some(format!("config not saved: {err}")),
        }
    }

    /// The trigger is the jar's `RadialKeyMapping`: a bundle with a choice opens
    /// the radial overlay (the highlighted wedge is the bookmark); a single
    /// entry with a bookmark fires it through `click_mapping`, and a bundle
    /// whose bookmark is cleared opens the ring even with one entry.
    fn trigger(&self, host: &mut dyn ClientHost) {
        let (opened, wedge, target, armed) = {
            let mut state = self.state();
            let entries = state
                .manager
                .active()
                .map_or(0, |bundle| bundle.entries.len());
            let bookmark = state.manager.active().and_then(|bundle| bundle.bookmark);
            let opened = state.radial.press(entries, bookmark);
            let wedge = state
                .manager
                .active()
                .and_then(|bundle| RadialMenu::highlight(bundle.entries.len(), bundle.bookmark));
            let target = state
                .manager
                .active()
                .and_then(|bundle| bundle.entries.get(bundle.bookmark?))
                .map(|entry| entry.key.clone());
            let armed = opened
                .then_some(target.as_deref())
                .flatten()
                .and_then(|key| state.radial.arm(key));
            (opened, wedge, target, armed)
        };
        if opened {
            Self::say(
                host,
                format!(
                    "keybindbundles: radial open wedge={}",
                    wedge.map_or_else(|| "-".to_owned(), |w| w.to_string())
                ),
            );
            if let Some(key) = armed {
                Self::say(host, format!("keybindbundles: armed {key} on release"));
            }
            return;
        }
        match target {
            Some(key) => match host.click_mapping(&key) {
                Ok(()) => {
                    // Only a click the game accepted counts as a dispatch: an
                    // unreachable mapping (stored under
                    // `ignoreInvalidKeyChecks`) must not read back as fired.
                    let mut state = self.state();
                    state.dispatched = Some(key.clone());
                    state.triggers += 1;
                    Self::say(host, format!("keybindbundles: dispatched {key}"))
                }
                Err(err) => {
                    let mut state = self.state();
                    state.dispatched = None;
                    state.notice = Some(format!("could not dispatch {key}"));
                    Self::say(host, format!("keybindbundles: dispatch refused {err:?}"))
                }
            },
            None => Self::say(host, "keybindbundles: no bundle selected"),
        }
    }

    fn open(&self, host: &mut dyn ClientHost) {
        let mut state = self.state();
        if state.screen.is_some() && host.mod_screen() == Some(MOD_ID) {
            return;
        }
        if !host.mod_screen_open(MOD_ID) {
            return;
        }
        let mut widgets = Widgets::new();
        let name = widgets.add_text_field(TextField::new([0.0; 4], 32));
        let add = widgets.add_button(Button::new([0.0; 4], Text::literal("Add key bundle")));
        let mapping = widgets.add_text_field(TextField::new([0.0; 4], 64));
        let add_entry = widgets.add_button(Button::new([0.0; 4], Text::literal("Add entry")));
        let remove_entry = widgets.add_button(Button::new([0.0; 4], Text::literal("Remove entry")));
        let move_entry = widgets.add_button(Button::new([0.0; 4], Text::literal("Move entry")));
        let entry_title = widgets.add_text_field(TextField::new([0.0; 4], 64));
        // The title field starts empty (upstream initialises it from the
        // entry title; ctl typing has no replace mode on this route, measured
        // 2026-12-15: `--replace` typed literally), so typing sets it whole.
        let set_title = widgets.add_button(Button::new([0.0; 4], Text::literal("Set title")));
        let entry_icon = widgets.add_text_field(TextField::new([0.0; 4], 64));
        // The icon field is the jar's `AutoCompleteEditBox<ItemStack>` reduced to
        // a typed item id: the pin has no autocomplete/search-tree widget
        // (grep 0 in the SDK), the same deviation as the typed mapping field.
        let set_icon = widgets.add_button(Button::new([0.0; 4], Text::literal("Set icon")));
        let pick = widgets.add_button(Button::new([0.0; 4], Text::literal("Pick key")));
        let next = widgets.add_button(Button::new([0.0; 4], Text::literal("Select")));
        let delete = widgets.add_button(Button::new([0.0; 4], Text::literal("Delete")));
        let new_bundle = widgets.add_button(Button::new([0.0; 4], Text::literal("New bundle")));
        widgets.set_focus(host, Some(name));
        // The overlay offers exactly the mappings the pin can answer; the jar
        // lists every loaded `KeyMapping` (the recorded deviation).
        let mut picker_widgets = Widgets::new();
        let mappings = runtime::picker_mappings()
            .iter()
            .map(|mapping| {
                (
                    *mapping,
                    picker_widgets.add_button(Button::new([0.0; 4], Text::literal(*mapping))),
                )
            })
            .collect();
        let back = picker_widgets.add_button(Button::new([0.0; 4], Text::literal("Back")));
        // The jar's EditBoxScreen owns one text box and one Done button; the
        // view has its own widget set so the edit screen behind it is inert.
        let mut edit_widgets = Widgets::new();
        let edit_field = edit_widgets.add_text_field(TextField::new([0.0; 4], 32));
        let edit_commit = edit_widgets.add_button(Button::new([0.0; 4], Text::literal("Commit")));
        // The jar's ConfirmScreen owns exactly two buttons; the view has its
        // own widget set so the edit screen behind it is inert.
        let mut confirm_widgets = Widgets::new();
        let confirm = confirm_widgets.add_button(Button::new([0.0; 4], Text::literal("Confirm")));
        let cancel = confirm_widgets.add_button(Button::new([0.0; 4], Text::literal("Cancel")));
        state.screen = Some(Screen {
            widgets,
            name,
            add,
            mapping,
            add_entry,
            remove_entry,
            move_entry,
            entry_title,
            set_title,
            entry_icon,
            set_icon,
            pick,
            next,
            delete,
            new_bundle,
            picker: KeyPicker {
                open: false,
                widgets: picker_widgets,
                mappings,
                back,
            },
            edit_box: NameEditorView {
                state: NameEditor::new(),
                widgets: edit_widgets,
                field: edit_field,
                commit: edit_commit,
            },
            delete_confirm: DeleteConfirmView {
                state: DeleteConfirm::new(),
                widgets: confirm_widgets,
                confirm,
                cancel,
            },
        });
    }

    fn add_from_field(&self) {
        let name = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            screen
                .widgets
                .text_field(screen.name)
                .map(|field| field.value().to_owned())
                .unwrap_or_default()
        };
        let result = self.state().manager.add(&name);
        let notice = match result {
            Ok(_) => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut()
                    && let Some(field) = screen.widgets.text_field_mut(screen.name)
                {
                    field.set_value("");
                }
                format!("added {name}")
            }
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// The mapping field's Add-entry button: append the typed mapping to the
    /// active bundle through the manager's screen route. Success clears the
    /// field and notices `added <mapping>`; a strict refusal adds nothing and
    /// notices the refusal itself.
    fn add_entry_from_field(&self) {
        let mapping = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            screen
                .widgets
                .text_field(screen.mapping)
                .map(|field| field.value().to_owned())
                .unwrap_or_default()
        };
        let result = self.state().manager.add_entry_to_active(&mapping);
        let notice = match result {
            Ok(added) => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut()
                    && let Some(field) = screen.widgets.text_field_mut(screen.mapping)
                {
                    field.set_value("");
                }
                format!("added {added}")
            }
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// The title field's Set-title button: replace the bookmarked entry's
    /// title (its mapping key never changes). Success notices
    /// `titled <key>`; a refusal notices the manager error.
    fn set_title_from_field(&self) {
        let title = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            screen
                .widgets
                .text_field(screen.entry_title)
                .map(|field| field.value().to_owned())
                .unwrap_or_default()
        };
        let notice = match self.state().manager.set_bookmarked_title_in_active(&title) {
            Ok(key) => format!("titled {key}"),
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// Resolve a typed item id the way the jar's `BuiltInRegistries.ITEM.get`
    /// does, with the pin's stamped item codec read (`ItemStack::from_nbt`
    /// refuses air and an id this world does not have). `air` is kept as a
    /// name so the caller can tell "air" from "not an item".
    fn resolve_icon_item(host: &dyn ClientHost, typed: &str) -> Option<String> {
        if typed == "air" || typed == "minecraft:air" {
            return Some("minecraft:air".to_owned());
        }
        let mut saved = Compound::new();
        saved.insert("id".into(), Tag::String(typed.into()));
        let stack = ItemStack::from_nbt(host, &saved)?;
        Some(stack.item().id(host))
    }

    /// An entry's icon as the stack the radial draws: the canonical item id
    /// resolved by the pin's item codec, or nothing for an empty or air icon
    /// (the jar's `ItemStack.EMPTY`).
    fn icon_stack(host: &dyn ClientHost, icon: &str) -> Option<ItemStack> {
        if icon.is_empty() {
            return None;
        }
        let id = Self::resolve_icon_item(host, icon)?;
        if id == "minecraft:air" {
            return None;
        }
        let mut saved = Compound::new();
        saved.insert("id".into(), Tag::String(id.as_str().into()));
        ItemStack::from_nbt(host, &saved)
    }

    /// The icon field's Set-icon button: replace the bookmarked entry's icon
    /// from the typed item id (upstream `EditKeyScreen`'s icon box). An id the
    /// item registry does not know clears the icon, the jar's parse-or-AIR
    /// fallback. A resolved id notices `iconed <key>`, a cleared one names the
    /// typed id, and a manager refusal notices its error.
    fn set_icon_from_field(&self, host: &dyn ClientHost) {
        let typed = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            screen
                .widgets
                .text_field(screen.entry_icon)
                .map(|field| field.value().trim().to_owned())
                .unwrap_or_default()
        };
        let resolved = Self::resolve_icon_item(host, &typed);
        let iconed = self
            .state()
            .manager
            .set_bookmarked_icon_in_active(resolved.as_deref());
        let notice = match iconed {
            Ok(key) => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut()
                    && let Some(field) = screen.widgets.text_field_mut(screen.entry_icon)
                {
                    field.set_value("");
                }
                match resolved.as_deref() {
                    Some("minecraft:air") => format!("cleared {key} icon: air"),
                    Some(_) => format!("iconed {key}"),
                    None => format!("cleared {key} icon: {typed:?} is not an item"),
                }
            }
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// A widget input: a button press acts on the manager, and Enter in a text
    /// field runs that field's action (the jar's `EnterEditBox`).
    fn press(&self, host: &dyn ClientHost, outcome: Outcome, modifiers: u32) {
        self.state().last_modifiers = modifiers;
        match outcome {
            Outcome::Pressed(pressed) => self.press_widget(host, pressed, modifiers),
            Outcome::Submitted(field) => self.submit_field(host, field),
            _ => {}
        }
    }

    /// Enter in a text field (`Outcome::Submitted`): the title box hands the
    /// focus to the icon box (the jar's `EnterEditBox.onEnter`), and every other
    /// field runs its own action as if its button was clicked. The edit-box
    /// dialog's field commits the dialog; the edit screen's remaining fields
    /// pair with their buttons.
    fn submit_field(&self, host: &dyn ClientHost, field: WidgetId) {
        let focus = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            if screen.edit_box.state.is_open() {
                None
            } else {
                screen.field_of(field).and_then(runtime::enter_focus_target)
            }
        };
        if let Some(target) = focus {
            let mut state = self.state();
            if let Some(screen) = state.screen.as_mut() {
                let widget = screen.widget_of(target);
                screen.widgets.set_focus(host, Some(widget));
            }
            return;
        }
        let which = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            if screen.edit_box.state.is_open() {
                if screen.edit_box.field == field {
                    "commit"
                } else {
                    ""
                }
            } else if screen.name == field {
                "add"
            } else if screen.mapping == field {
                "add-entry"
            } else if screen.entry_icon == field {
                "set-icon"
            } else {
                ""
            }
        };
        match which {
            "commit" => self.commit_edit_box(),
            "add" => self.add_from_field(),
            "add-entry" => self.add_entry_from_field(),
            "set-icon" => self.set_icon_from_field(host),
            _ => {}
        }
    }

    /// The bundle-name dialog's Commit (its button and Enter): the pure rule
    /// adds the typed name through the manager and closes on success; the
    /// notice reports the stored name or the refusal, and the field clears
    /// only when a name landed.
    fn commit_edit_box(&self) {
        let text = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            screen
                .edit_box
                .widgets
                .text_field(screen.edit_box.field)
                .map(|field| field.value().to_owned())
                .unwrap_or_default()
        };
        let result = {
            let mut state = self.state();
            let State {
                manager, screen, ..
            } = &mut *state;
            let Some(screen) = screen.as_mut() else {
                return;
            };
            screen.edit_box.state.commit(manager, &text)
        };
        let notice = match result {
            Ok(name) => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut() {
                    let view = &mut screen.edit_box;
                    if let Some(field) = view.widgets.text_field_mut(view.field) {
                        field.set_value("");
                    }
                }
                format!("added {name}")
            }
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// The delete confirmation's Confirm (the jar's `ConfirmScreen` callback
    /// with `true`): delete the captured bundle, close the dialog and notice
    /// the deleted name or the refusal.
    fn confirm_delete(&self) {
        let result = {
            let mut state = self.state();
            let State {
                manager, screen, ..
            } = &mut *state;
            match screen.as_mut() {
                Some(screen) => screen.delete_confirm.state.confirm(manager),
                None => Err("no delete to confirm".to_owned()),
            }
        };
        let notice = match result {
            Ok(name) => format!("deleted {name}"),
            Err(err) => err,
        };
        self.state().notice = Some(notice);
    }

    /// The delete confirmation's Cancel (the jar's callback with `false`):
    /// return to the edit screen and keep the bundle.
    fn cancel_delete(&self) {
        let mut state = self.state();
        if let Some(screen) = state.screen.as_mut() {
            screen.delete_confirm.state.cancel();
        }
        state.notice = Some("delete cancelled".to_owned());
    }

    /// A button press: the buttons act on the manager.
    fn press_widget(&self, host: &dyn ClientHost, pressed: WidgetId, modifiers: u32) {
        // The edit-box dialog owns its Commit button too (a click, or Enter on
        // the focused button, arrives as Pressed rather than Submitted).
        let edit_press = {
            let state = self.state();
            state.screen.as_ref().is_some_and(|screen| {
                screen.edit_box.state.is_open() && screen.edit_box.commit == pressed
            })
        };
        if edit_press {
            self.commit_edit_box();
            return;
        }
        // The delete confirmation owns its two buttons while it is open.
        let confirm_press = {
            let state = self.state();
            state.screen.as_ref().and_then(|screen| {
                if !screen.delete_confirm.state.is_open() {
                    return None;
                }
                if screen.delete_confirm.confirm == pressed {
                    Some(true)
                } else if screen.delete_confirm.cancel == pressed {
                    Some(false)
                } else {
                    None
                }
            })
        };
        if let Some(confirmed) = confirm_press {
            if confirmed {
                self.confirm_delete();
            } else {
                self.cancel_delete();
            }
            return;
        }
        // While the key-selection overlay is open it owns every press: a
        // mapping button fills the edit screen's mapping field and closes the
        // overlay, Back closes it, anything else is ignored.
        let picker_press = {
            let state = self.state();
            match state.screen.as_ref() {
                Some(screen) if screen.picker.open => {
                    if screen.picker.back == pressed {
                        Some(None)
                    } else {
                        screen
                            .picker
                            .mappings
                            .iter()
                            .find(|(_, id)| *id == pressed)
                            .map(|(mapping, _)| Some(*mapping))
                    }
                }
                _ => None,
            }
        };
        if let Some(pick) = picker_press {
            {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut() {
                    screen.picker.open = false;
                    if let Some(mapping) = pick
                        && let Some(field) = screen.widgets.text_field_mut(screen.mapping)
                    {
                        field.set_value(mapping);
                    }
                }
            }
            if let Some(mapping) = pick {
                self.state().notice = Some(format!("picked {mapping}"));
            }
            return;
        }
        if self
            .state()
            .screen
            .as_ref()
            .is_some_and(|screen| screen.picker.open)
        {
            return;
        }
        let which = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            if screen.add == pressed {
                "add"
            } else if screen.add_entry == pressed {
                "add-entry"
            } else if screen.remove_entry == pressed {
                "remove-entry"
            } else if screen.set_title == pressed {
                "set-title"
            } else if screen.set_icon == pressed {
                "set-icon"
            } else if screen.pick == pressed {
                "pick"
            } else if screen.move_entry == pressed {
                "move-entry"
            } else if screen.next == pressed {
                "next"
            } else if screen.delete == pressed {
                "delete"
            } else if screen.new_bundle == pressed {
                "new-bundle"
            } else {
                ""
            }
        };
        match which {
            "add" => self.add_from_field(),
            "add-entry" => self.add_entry_from_field(),
            "remove-entry" => {
                let notice = match self.state().manager.remove_bookmarked_from_active() {
                    Ok(removed) => format!("removed {removed}"),
                    Err(err) => err,
                };
                self.state().notice = Some(notice);
            }
            "set-title" => self.set_title_from_field(),
            "set-icon" => self.set_icon_from_field(host),
            "pick" => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut() {
                    screen.picker.open = true;
                }
            }
            "move-entry" => {
                let direction = runtime::direction_for_modifiers(modifiers);
                let notice = match self.state().manager.move_bookmarked_in_active(direction) {
                    Ok(moved) => format!("moved {moved}"),
                    Err(err) => err,
                };
                self.state().notice = Some(notice);
            }
            "next" => {
                let mut state = self.state();
                let bundles = state.manager.bundles().len();
                if bundles > 0 {
                    let current = state
                        .manager
                        .active()
                        .and_then(|active| {
                            state
                                .manager
                                .bundles()
                                .iter()
                                .position(|bundle| bundle.id == active.id)
                        })
                        .unwrap_or(0);
                    let next = state.manager.bundles()[(current + 1) % bundles]
                        .name
                        .clone();
                    state.manager.select(&next);
                    state.notice = Some(format!("selected {next}"));
                }
            }
            "delete" => {
                // The jar's cross button opens a ConfirmScreen instead of
                // deleting: the dialog captures the bundle it asks about.
                let opened = {
                    let mut state = self.state();
                    let State {
                        manager, screen, ..
                    } = &mut *state;
                    screen
                        .as_mut()
                        .and_then(|screen| screen.delete_confirm.state.open(manager))
                };
                self.state().notice = Some(match opened {
                    Some(name) => format!("confirm delete {name}"),
                    None => "no bundle selected".to_owned(),
                });
            }
            "new-bundle" => {
                let mut state = self.state();
                if let Some(screen) = state.screen.as_mut() {
                    screen.edit_box.state.open();
                    let field = screen.edit_box.field;
                    screen.edit_box.widgets.set_focus(host, Some(field));
                }
            }
            _ => {}
        }
    }

    fn status(&self) -> String {
        let state = self.state();
        let mut line = state.manager.status_line();
        line.push_str(" dispatch=");
        line.push_str(state.dispatched.as_deref().unwrap_or("-"));
        line.push_str(&format!(" triggers={}", state.triggers));
        let title = state
            .manager
            .active()
            .and_then(|bundle| bundle.entries.get(bundle.bookmark?))
            .map_or("-", |entry| entry.title.as_str());
        line.push_str(&format!(" title={title}"));
        let icon = state
            .manager
            .active()
            .and_then(|bundle| bundle.entries.get(bundle.bookmark?))
            .map(|entry| entry.icon.as_str())
            .filter(|icon| !icon.is_empty())
            .unwrap_or("-");
        line.push_str(&format!(" icon={icon}"));
        let confirm = state
            .screen
            .as_ref()
            .and_then(|screen| screen.delete_confirm.state.target_name())
            .unwrap_or("-");
        line.push_str(&format!(" confirm={confirm}"));
        if let Some(notice) = state.notice.as_deref() {
            line.push_str(&format!(" notice={notice}"));
        }
        let wedge = state
            .manager
            .active()
            .and_then(|bundle| RadialMenu::highlight(bundle.entries.len(), bundle.bookmark))
            .map_or_else(|| "-".to_owned(), |w| w.to_string());
        let hover = state
            .hovered
            .map_or_else(|| "-".to_owned(), |index| index.to_string());
        let grow = state.hovered.map_or(0, |index| state.hover.grow(index));
        line.push_str(&format!(
            " radial={} toggle={} release={} strict={} clip={} font={:.1} gui={}x{} mods={} wedge={wedge} hover={hover} grow={grow} takeover={} held={} presses={}",
            if state.radial.open { "open" } else { "closed" },
            u8::from(state.radial.toggle),
            u8::from(state.radial.trigger_on_release),
            u8::from(!state.manager.ignore_invalid_key_checks()),
            u8::from(state.radial.clip_mouse_to_menu),
            state.radial.font_size(),
            state.gui_size[0],
            state.gui_size[1],
            state.last_modifiers,
            if !state.priority.enabled() {
                "off"
            } else if state.priority.engaged() {
                "on"
            } else {
                "idle"
            },
            state.priority.tick_held() + state.radial.hold_count(),
            state.priority.presses()
        ));
        format!(
            "keybindbundles: {}",
            line.strip_prefix("keybindbundles: ").unwrap_or(&line)
        )
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// One HUD layer carries the radial ring. `AboveAll` is the jar's
    /// `KeybindSelectionOverlay` position: nothing may paint over the choice.
    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: RADIAL_LAYER_ID.to_owned(),
            placement: GuiLayerPlacement::AboveAll,
        });
    }

    /// The jar registers `open_screen` and `open_radial_menu`; both appear under
    /// the mod's name in Options > Controls and are bound to K and R by default.
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        registrar.register_key_mapping(
            KeyRegistration::new(runtime::OPEN_SCREEN_ID, runtime::OPEN_SCREEN_DEFAULT)
                .label(runtime::OPEN_SCREEN_LABEL)
                .category("key.categories.misc"),
        );
        registrar.register_key_mapping(
            KeyRegistration::new(runtime::OPEN_RADIAL_ID, runtime::OPEN_RADIAL_DEFAULT)
                .label(runtime::OPEN_RADIAL_LABEL)
                .category("key.categories.misc"),
        );
    }

    /// The two keys' clicks, consumed once per press (`ctl key` reaches the same
    /// route as the window's keyboard). K opens the edit screen; R fires the
    /// bookmarked mapping of the active bundle.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if host.consume_click(MOD_ID, runtime::OPEN_SCREEN_ID) {
            self.open(host);
        }
        if host.consume_click(MOD_ID, runtime::OPEN_RADIAL_ID) {
            self.trigger(host);
        }

        // `is_down` answers for the mod's own registered trigger (R). Its press
        // edge engages `KeyMappingUtil.press`: the bookmarked vanilla mapping
        // is held down, which the game records as a game-origin press.
        let trigger = host.is_down(MOD_ID, runtime::OPEN_RADIAL_ID);
        let was_down = self.state().trigger_down;
        if trigger && !was_down {
            let (keys, bookmark) = {
                let state = self.state();
                state.manager.active().map_or_else(
                    || (Vec::new(), None),
                    |bundle| {
                        (
                            bundle.entries.iter().map(|e| e.key.clone()).collect(),
                            bundle.bookmark,
                        )
                    },
                )
            };
            // Arm the takeover only. Holding the bookmarked mapping down here
            // made vanilla suppress the physical press of that same mapping,
            // so `key_mapping_pre` never ran and nothing was redirected
            // (measured 2026-12-09: `takeover=on held=2 presses=0`). The
            // `click` in `key_mapping_pre` is what holds the redirect.
            let bookmark_name = { self.state().priority.press(&keys, bookmark) };
            match bookmark_name {
                Some(key) => Self::say(
                    host,
                    format!(
                        "keybindbundles: takeover armed mappings={} bookmark={key}",
                        keys.len()
                    ),
                ),
                None => Self::say(
                    host,
                    format!("keybindbundles: takeover armed mappings={}", keys.len()),
                ),
            }
        } else if !trigger && was_down {
            let held = self.state().priority.release();
            for key in &held {
                let _ = host.set_mapping_down(key, false);
            }
            Self::say(host, "keybindbundles: takeover restored");
        }
        self.state().trigger_down = trigger;

        // `triggerKeymappingOnRelease`: a ring armed its bookmark on the press;
        // the release is where it commits, once.
        if !trigger {
            let armed = { self.state().radial.take_armed() };
            if let Some(key) = armed {
                match host.click_mapping(&key) {
                    Ok(()) => {
                        {
                            let mut state = self.state();
                            state.dispatched = Some(key.clone());
                            state.triggers += 1;
                        }
                        Self::say(host, format!("keybindbundles: released {key}"));
                    }
                    Err(err) => Self::say(host, format!("keybindbundles: release refused {err:?}")),
                }
            }
        }

        // The jar's default `toggleMenu = false` keeps the ring open only while
        // the bundle key is held; a toggled ring waits for a second press.
        if !trigger {
            let was_open = { self.state().radial.open };
            self.state().radial.release();
            let still_open = { self.state().radial.open };
            // `close` runs `restoreAll`: a mapping the overlay was holding is
            // let go when the ring closes.
            if was_open && !still_open {
                let held = { self.state().radial.let_go() };
                if let Some(key) = held {
                    let _ = host.set_mapping_down(&key, false);
                }
            }
        }

        // `tickHeld`: `mapping` is the pinned read for a held vanilla key (the
        // 0.1.2 gate). Re-assert the bookmark while the takeover still holds it.
        let reassert = {
            let state = self.state();
            if state.priority.engaged() {
                state.priority.pressed_key().and_then(|key| {
                    let down = host
                        .mapping(key)
                        .ok()
                        .flatten()
                        .is_some_and(|mapping| mapping.down);
                    (!down).then(|| key.to_owned())
                })
            } else {
                None
            }
        };
        if let Some(key) = reassert {
            let _ = host.set_mapping_down(&key, true);
        }

        // The client config follows every change: one write when the text
        // differs from the last saved one (the pin reloads a changed file once
        // a second and fires nothing for an unchanged one).
        self.persist(&*host);
    }

    /// The mod's one client config: the bundles, the active bundle and the four
    /// `KBClientConfig` options, in `config/keybindbundles-client.json`. The
    /// pin writes this default text when the file is missing and hands the
    /// text back through `config_loading`.
    fn register_configs(&self, _host: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        let default = self.config_text();
        let config = Config::new(MOD_ID, ConfigKind::Client, &default).file(runtime::CONFIG_FILE);
        event.configs.push(config);
    }

    /// Our config was read: restore the bundles, the active bundle and the options.
    fn config_loading(&self, _host: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        self.apply_config(event.config.mod_id.as_str(), event.config.text.as_str());
    }

    /// Our config file changed on disk: apply its new text.
    fn config_reloading(&self, _host: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        self.apply_config(event.config.mod_id.as_str(), event.config.text.as_str());
    }

    /// A physical press of a mapping the active bundle holds is taken over:
    /// cancel it for vanilla and click the bookmarked mapping instead. This is
    /// the jar's `PriorityKeyMapping` winning `compareTo`, expressed with the
    /// pin's cancellable `key_mapping_pre` hook. `click_mapping` is not itself
    /// physical input, so it cannot recurse into this hook.
    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if !event.pressed || event.cancelled {
            return Flow::Continue;
        }
        let (source, winner) = {
            let mut state = self.state();
            let source = event.mapping.to_owned();
            (source, state.priority.click(event.mapping))
        };
        let Some(winner) = winner else {
            return Flow::Continue;
        };
        match host.click_mapping(&winner.name) {
            Ok(()) => {
                {
                    let mut state = self.state();
                    state.dispatched = Some(winner.name.clone());
                    state.triggers += 1;
                }
                Self::say(
                    host,
                    format!("keybindbundles: takeover {source} -> {}", winner.name),
                );
                event.cancelled = true;
                Flow::Cancel
            }
            Err(err) => {
                Self::say(host, format!("keybindbundles: click refused {err:?}"));
                Flow::Continue
            }
        }
    }

    /// The jar's `KeybindSelectionOverlay.mouseClick`: while the ring is up it
    /// owns every mouse button, as its screen did. The left button presses and
    /// holds the hovered entry's mapping until its release; the right button
    /// moves the bookmark to it on release.
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        let (open, gui, entries) = {
            let state = self.state();
            let mut entries = Vec::new();
            if let Some(bundle) = state.manager.active() {
                for entry in &bundle.entries {
                    entries.push(entry.key.clone());
                }
            }
            (state.radial.open, state.gui_size, entries)
        };
        if !open {
            return Flow::Continue;
        }
        // The jar's release runs before its distance check, so a held mapping
        // is let go even when the cursor has left the ring. A picked release
        // also closes a toggled ring (`closeAndGrabMouse(false)`), the
        // `toggleMenu` rule.
        if (event.button, event.pressed) == (0, false) {
            let picked = { self.state().radial.release_picked() };
            if let Some((key, closed)) = picked {
                let _ = host.set_mapping_down(&key, false);
                let count = self.state().priority.tick_held();
                if closed {
                    // `close` runs `clearState`: the hover animation and the
                    // hovered wedge are forgotten with the ring.
                    let mut state = self.state();
                    state.hover.clear();
                    state.hovered = None;
                }
                Self::say(host, format!("keybindbundles: released {key} held={count}"));
            }
            return Flow::Cancel;
        }
        let hovered = RadialMenu::hovered(
            host.cursor(),
            [gui[0] as f32, gui[1] as f32],
            entries.len(),
            false,
        );
        let Some(index) = hovered else {
            return Flow::Cancel;
        };
        match (event.button, event.pressed) {
            // The jar toggles the bookmark on the right button's release: a
            // click on the bookmarked wedge clears it (the jar's -1), any other
            // wedge takes it.
            (1, false) => {
                let mut state = self.state();
                let id = state.manager.active().map(|bundle| bundle.id.clone());
                if let Some(id) = id {
                    let _ = state.manager.toggle_bookmark(&id, index);
                }
            }
            // The jar presses the hovered mapping down and clicks it on the
            // left press; the release above lets it go.
            (0, true) => {
                let key = entries[index].clone();
                let held = { self.state().radial.hold(&key).map(str::to_owned) };
                if let Some(key) = held {
                    let _ = host.set_mapping_down(&key, true);
                    let count = self.state().priority.tick_held() + 1;
                    Self::say(host, format!("keybindbundles: holding {key} held={count}"));
                }
                match host.click_mapping(&key) {
                    Ok(()) => {
                        {
                            let mut state = self.state();
                            state.dispatched = Some(key.clone());
                            state.triggers += 1;
                        }
                        Self::say(host, format!("keybindbundles: dispatched {key}"));
                    }
                    Err(err) => {
                        {
                            let mut state = self.state();
                            state.dispatched = None;
                            state.notice = Some(format!("could not dispatch {key}"));
                        }
                        Self::say(host, format!("keybindbundles: dispatch refused {err:?}"));
                    }
                }
            }
            _ => {}
        }
        Flow::Cancel
    }

    /// `/keybindbundles …`: the parsed readout the harness asserts.
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let mut words = event.command.split_whitespace();
        if words.next() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let action = words.next().unwrap_or("status").to_owned();
        let rest = words.collect::<Vec<_>>();
        match action.as_str() {
            "open" => self.open(host),
            "close" => host.mod_screen_close(MOD_ID),
            "status" => Self::say(host, self.status()),
            "help" => Self::say(
                host,
                "/keybindbundles open|close|status|add NAME|select NAME|delete NAME|key NAME MAPPING|bookmark NAME INDEX|toggle-menu|trigger-on-release|ignore-invalid-key-checks|clip-mouse-to-menu|font-size [VALUE]|takeover on|off|trigger",
            ),
            "takeover" => {
                let enable = match rest.first().map(|s| &s[..]) {
                    Some("on") => true,
                    Some("off") => false,
                    _ => {
                        Self::say(host, "keybindbundles: takeover takes on or off");
                        return Flow::Cancel;
                    }
                };
                let mut state = self.state();
                state.priority.set_enabled(enable);
                if !enable {
                    // The control leg must start with a clean dispatch readout:
                    // disabling the takeover also forgets its last result.
                    state.dispatched = None;
                }
                Self::say(
                    host,
                    format!(
                        "keybindbundles: takeover={}",
                        if enable { "on" } else { "off" }
                    ),
                );
            }
            "toggle-menu" => {
                let toggle = {
                    let mut state = self.state();
                    state.radial.toggle = !state.radial.toggle;
                    state.radial.toggle
                };
                Self::say(host, format!("keybindbundles: toggle-menu={toggle}"));
            }
            "trigger-on-release" => {
                let on = {
                    let mut state = self.state();
                    state.radial.trigger_on_release = !state.radial.trigger_on_release;
                    state.radial.trigger_on_release
                };
                Self::say(host, format!("keybindbundles: trigger-on-release={on}"));
            }
            "ignore-invalid-key-checks" => {
                let on = {
                    let mut state = self.state();
                    let on = !state.manager.ignore_invalid_key_checks();
                    state.manager.set_ignore_invalid_key_checks(on);
                    on
                };
                Self::say(
                    host,
                    format!("keybindbundles: ignore-invalid-key-checks={on}"),
                );
            }
            "clip-mouse-to-menu" => {
                let on = {
                    let mut state = self.state();
                    state.radial.clip_mouse_to_menu = !state.radial.clip_mouse_to_menu;
                    state.radial.clip_mouse_to_menu
                };
                Self::say(host, format!("keybindbundles: clip-mouse-to-menu={on}"));
            }
            "font-size" => {
                // The jar's FONT_SIZE is a defineInRange double: a given value
                // is clamped to 0.1-2, no value reports the current one.
                let reply = match rest.first() {
                    Some(text) => match runtime::font_size_from_text(text) {
                        Ok(tenths) => {
                            let value = self.state().radial.set_font_size_tenths(tenths);
                            format!("font-size={:.1}", f32::from(value) / 10.0)
                        }
                        Err(err) => {
                            Self::say(host, format!("keybindbundles: {err}"));
                            return Flow::Cancel;
                        }
                    },
                    None => format!("font-size={:.1}", self.state().radial.font_size()),
                };
                Self::say(host, format!("keybindbundles: {reply}"));
            }
            "add" => {
                let name = rest.join(" ");
                match self.state().manager.add(&name) {
                    Ok(_) => Self::say(host, format!("keybindbundles: added {name}")),
                    Err(err) => Self::say(host, format!("keybindbundles: {err}")),
                }
            }
            "select" => {
                let name = rest.first().map(|s| &s[..]).unwrap_or("");
                let ok = self.state().manager.select(name);
                Self::say(
                    host,
                    if ok {
                        format!("keybindbundles: selected {name}")
                    } else {
                        format!("keybindbundles: no bundle {name:?}")
                    },
                );
            }
            "delete" => {
                let name = rest.first().map(|s| &s[..]).unwrap_or("");
                let id = {
                    let state = self.state();
                    state
                        .manager
                        .bundles()
                        .iter()
                        .find(|bundle| bundle.id == name || bundle.name == name)
                        .map(|bundle| bundle.id.clone())
                };
                let ok = id
                    .as_deref()
                    .is_some_and(|id| self.state().manager.delete(id));
                Self::say(
                    host,
                    if ok {
                        format!("keybindbundles: deleted {name}")
                    } else {
                        format!("keybindbundles: no bundle {name:?}")
                    },
                );
            }
            "key" => {
                let name = rest.first().map(|s| &s[..]).unwrap_or("");
                let mapping = rest.get(1).map(|s| &s[..]).unwrap_or("");
                let title = rest.get(2).map(|s| &s[..]).unwrap_or(mapping);
                let id = {
                    let state = self.state();
                    state
                        .manager
                        .bundles()
                        .iter()
                        .find(|bundle| bundle.id == name || bundle.name == name)
                        .map(|bundle| bundle.id.clone())
                };
                let result = id
                    .as_deref()
                    .ok_or_else(|| format!("no bundle {name:?}"))
                    .and_then(|id| {
                        self.state()
                            .manager
                            .add_entry(id, mapping, title, "minecraft:stone")
                    });
                Self::say(
                    host,
                    match result {
                        Ok(()) => format!("keybindbundles: added {mapping} to {name}"),
                        Err(err) => format!("keybindbundles: {err}"),
                    },
                );
            }
            "bookmark" => {
                let name = rest.first().map(|s| &s[..]).unwrap_or("");
                let index = rest
                    .get(1)
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                let id = {
                    let state = self.state();
                    state
                        .manager
                        .bundles()
                        .iter()
                        .find(|bundle| bundle.id == name || bundle.name == name)
                        .map(|bundle| bundle.id.clone())
                };
                let ok = id
                    .as_deref()
                    .is_some_and(|id| self.state().manager.bookmark(id, index));
                Self::say(
                    host,
                    if ok {
                        format!("keybindbundles: bookmarked {index} in {name}")
                    } else {
                        format!("keybindbundles: cannot bookmark {index} in {name}")
                    },
                );
            }
            "trigger" => self.trigger(host),
            other => Self::say(
                host,
                format!("keybindbundles: unknown action {other:?} (try /keybindbundles help)"),
            ),
        }
        Flow::Cancel
    }

    fn screen_closing(&self, _: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == "mod" {
            self.state().screen = None;
        }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if !self.is_open(host) {
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen.active_widgets().char_typed(host, event.c)
        };
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !self.is_open(host) {
            return Flow::Continue;
        }
        if event.key == "key.keyboard.escape" {
            // Escape leaves the topmost view first: the edit-box dialog and
            // the delete confirmation return to the edit screen (the jar's
            // Screen closes them); elsewhere it closes the whole mod screen.
            let mut state = self.state();
            if let Some(screen) = state.screen.as_mut() {
                if screen.edit_box.state.is_open() {
                    screen.edit_box.state.close();
                    return Flow::Cancel;
                }
                if screen.delete_confirm.state.is_open() {
                    screen.delete_confirm.state.cancel();
                    return Flow::Cancel;
                }
            }
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen
                .active_widgets()
                .key_pressed(host, event.key, event.modifiers)
        };
        self.press(host, outcome, event.modifiers);
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !self.is_open(host) {
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen.active_widgets().mouse_pressed(
                host,
                event.screen.mouse,
                event.button,
                event.modifiers,
            )
        };
        self.press(host, outcome, event.modifiers);
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if !self.is_open(host) {
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen.active_widgets().mouse_released(event.button)
        };
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if !self.is_open(host) {
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen
                .active_widgets()
                .mouse_dragged(host, event.screen.mouse, event.button)
        };
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// A mod's own screen draws nothing by itself: the frame, widgets and the
    /// bundle rows are all painted here.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !self.is_open(host) {
            return;
        }
        let mut state = self.state();
        let bundles: Vec<(String, usize, Option<usize>, bool)> = state
            .manager
            .bundles()
            .iter()
            .map(|bundle| {
                (
                    bundle.name.clone(),
                    bundle.entries.len(),
                    bundle.bookmark,
                    state.manager.active().is_some_and(|a| a.id == bundle.id),
                )
            })
            .collect();
        let empty = bundles.is_empty();
        let active_name = state.manager.active().map(|bundle| bundle.name.clone());
        let Some(screen) = state.screen.as_mut() else {
            return;
        };
        // The key-selection overlay replaces the edit widgets while it is
        // open: only its own buttons are drawn, so `ctl ui` lists exactly what
        // can be clicked and input can never reach a hidden widget.
        if screen.picker.open {
            let draw = &mut *event.draw;
            let [width, height] = draw.size();
            let frame_y = (height * PANEL_TOP_FRACTION).floor().max(0.0);
            let rows = screen.picker.mappings.len().div_ceil(3);
            let frame_h = PANEL_PAD
                + TITLE_HEIGHT
                + rows as f32 * (FIELD_HEIGHT + PANEL_PAD)
                + FIELD_HEIGHT
                + PANEL_PAD;
            let frame = [
                ((width - PANEL_WIDTH) / 2.0).floor().max(0.0),
                frame_y,
                PANEL_WIDTH,
                frame_h,
            ];
            draw.fill(frame, PANEL_COLOUR);
            draw.text(
                "Pick a key",
                [frame[0] + PANEL_PAD, frame[1] + PANEL_PAD],
                LABEL_COLOUR,
                true,
            );
            for index in 0..screen.picker.mappings.len() {
                let id = screen.picker.mappings[index].1;
                let col = index % 3;
                let row = index / 3;
                if let Some(button) = screen.picker.widgets.button_mut(id) {
                    button.rect = [
                        frame[0] + PANEL_PAD + col as f32 * (BUTTON_WIDTH + BUTTON_GAP),
                        frame[1]
                            + PANEL_PAD
                            + TITLE_HEIGHT
                            + row as f32 * (FIELD_HEIGHT + PANEL_PAD),
                        BUTTON_WIDTH,
                        FIELD_HEIGHT,
                    ];
                }
            }
            let back = screen.picker.back;
            if let Some(button) = screen.picker.widgets.button_mut(back) {
                button.rect = [
                    frame[0] + (frame[2] - BUTTON_WIDTH) / 2.0,
                    frame[1] + PANEL_PAD + TITLE_HEIGHT + rows as f32 * (FIELD_HEIGHT + PANEL_PAD),
                    BUTTON_WIDTH,
                    FIELD_HEIGHT,
                ];
            }
            let _ = screen.picker.widgets.draw(draw, host, event.screen.mouse);
            return;
        }
        // The jar's EditBoxScreen: one text box and its Done button, with the
        // edit screen behind it inert until the dialog closes.
        if screen.edit_box.state.is_open() {
            let draw = &mut *event.draw;
            let [width, height] = draw.size();
            let frame_y = (height * PANEL_TOP_FRACTION).floor().max(0.0);
            let frame_h = PANEL_PAD + TITLE_HEIGHT + FIELD_HEIGHT + PANEL_PAD;
            let frame = [
                ((width - PANEL_WIDTH) / 2.0).floor().max(0.0),
                frame_y,
                PANEL_WIDTH,
                frame_h,
            ];
            draw.fill(frame, PANEL_COLOUR);
            draw.text(
                "Insert key bundle name",
                [frame[0] + PANEL_PAD, frame[1] + PANEL_PAD],
                LABEL_COLOUR,
                true,
            );
            let field_rect = [
                frame[0] + PANEL_PAD,
                frame[1] + PANEL_PAD + TITLE_HEIGHT,
                frame[2] - PANEL_PAD * 2.0 - BUTTON_WIDTH - BUTTON_GAP,
                FIELD_HEIGHT,
            ];
            let commit_rect = [
                frame[0] + frame[2] - PANEL_PAD - BUTTON_WIDTH,
                field_rect[1],
                BUTTON_WIDTH,
                FIELD_HEIGHT,
            ];
            if let Some(field) = screen
                .edit_box
                .widgets
                .text_field_mut(screen.edit_box.field)
            {
                field.rect = field_rect;
                field.suggestion = Some("Insert key bundle name".to_owned());
            }
            if let Some(button) = screen.edit_box.widgets.button_mut(screen.edit_box.commit) {
                button.rect = commit_rect;
                button.label = Text::literal("Commit");
            }
            let _ = screen.edit_box.widgets.draw(draw, host, event.screen.mouse);
            return;
        }
        // The jar's ConfirmScreen: deleting a bundle asks first; the edit
        // screen behind it is inert until Confirm or Cancel.
        if screen.delete_confirm.state.is_open() {
            let draw = &mut *event.draw;
            let [width, height] = draw.size();
            let frame_y = (height * PANEL_TOP_FRACTION).floor().max(0.0);
            let frame_h =
                PANEL_PAD + TITLE_HEIGHT + FIELD_HEIGHT + PANEL_PAD + FIELD_HEIGHT + PANEL_PAD;
            let frame = [
                ((width - PANEL_WIDTH) / 2.0).floor().max(0.0),
                frame_y,
                PANEL_WIDTH,
                frame_h,
            ];
            draw.fill(frame, PANEL_COLOUR);
            draw.text(
                "Delete key bundle?",
                [frame[0] + PANEL_PAD, frame[1] + PANEL_PAD],
                LABEL_COLOUR,
                true,
            );
            let name = screen.delete_confirm.state.target_name().unwrap_or("-");
            let message = format!("This removes {name} and all its entries.");
            draw.text(
                &message,
                [frame[0] + PANEL_PAD, frame[1] + PANEL_PAD + TITLE_HEIGHT],
                MUTED_COLOUR,
                false,
            );
            let button_y = frame[1] + PANEL_PAD + TITLE_HEIGHT + FIELD_HEIGHT + PANEL_PAD;
            let confirm_rect = [frame[0] + PANEL_PAD, button_y, BUTTON_WIDTH, FIELD_HEIGHT];
            let cancel_rect = [
                frame[0] + frame[2] - PANEL_PAD - BUTTON_WIDTH,
                button_y,
                BUTTON_WIDTH,
                FIELD_HEIGHT,
            ];
            if let Some(button) = screen
                .delete_confirm
                .widgets
                .button_mut(screen.delete_confirm.confirm)
            {
                button.rect = confirm_rect;
                button.label = Text::literal("Confirm");
            }
            if let Some(button) = screen
                .delete_confirm
                .widgets
                .button_mut(screen.delete_confirm.cancel)
            {
                button.rect = cancel_rect;
                button.label = Text::literal("Cancel");
            }
            let _ = screen
                .delete_confirm
                .widgets
                .draw(draw, host, event.screen.mouse);
            return;
        }
        let Screen {
            widgets,
            name,
            add,
            mapping,
            add_entry,
            remove_entry,
            move_entry,
            entry_title,
            set_title,
            entry_icon,
            set_icon,
            pick,
            next,
            delete,
            new_bundle,
            ..
        } = screen;
        let draw = &mut *event.draw;
        let [width, height] = draw.size();
        let rows = bundles.len().max(1);
        let body = TITLE_HEIGHT
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD
            + (rows as f32) * ROW_HEIGHT
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD;
        let frame_y = (height * PANEL_TOP_FRACTION).floor().max(0.0);
        // Cap the panel to the screen: with many bundles the natural height
        // overflows and the game culls the bottom-row widgets from `ctl ui`.
        let frame_h = (PANEL_PAD + body + PANEL_PAD).min((height - frame_y - 2.0).max(0.0));
        let frame = [
            ((width - PANEL_WIDTH) / 2.0).floor().max(0.0),
            frame_y,
            PANEL_WIDTH,
            frame_h,
        ];
        draw.fill(frame, PANEL_COLOUR);
        draw.text(
            "Key Bundles",
            [frame[0] + PANEL_PAD, frame[1] + PANEL_PAD],
            LABEL_COLOUR,
            true,
        );
        let field_rect = [
            frame[0] + PANEL_PAD,
            frame[1] + PANEL_PAD + TITLE_HEIGHT,
            frame[2] - PANEL_PAD * 2.0 - BUTTON_WIDTH - BUTTON_GAP,
            FIELD_HEIGHT,
        ];
        let button_rect = [
            frame[0] + frame[2] - PANEL_PAD - BUTTON_WIDTH,
            field_rect[1],
            BUTTON_WIDTH,
            FIELD_HEIGHT,
        ];
        if let Some(field) = widgets.text_field_mut(*name) {
            field.rect = field_rect;
            field.suggestion = Some("Insert key bundle name".to_owned());
        }
        if let Some(button) = widgets.button_mut(*add) {
            button.rect = button_rect;
            button.label = Text::literal("Add key bundle");
        }
        let mapping_rect = [
            field_rect[0],
            field_rect[1] + FIELD_HEIGHT + PANEL_PAD,
            field_rect[2],
            FIELD_HEIGHT,
        ];
        let mapping_button_rect = [button_rect[0], mapping_rect[1], BUTTON_WIDTH, FIELD_HEIGHT];
        if let Some(field) = widgets.text_field_mut(*mapping) {
            field.rect = mapping_rect;
            field.suggestion = Some("Insert mapping name (e.g. key.jump)".to_owned());
        }
        if let Some(button) = widgets.button_mut(*add_entry) {
            button.rect = mapping_button_rect;
            button.label = Text::literal("Add entry");
        }
        let title_rect = [
            field_rect[0],
            mapping_rect[1] + FIELD_HEIGHT + PANEL_PAD,
            field_rect[2],
            FIELD_HEIGHT,
        ];
        let title_button_rect = [button_rect[0], title_rect[1], BUTTON_WIDTH, FIELD_HEIGHT];
        if let Some(field) = widgets.text_field_mut(*entry_title) {
            field.rect = title_rect;
            field.suggestion = Some("Insert entry title".to_owned());
        }
        if let Some(button) = widgets.button_mut(*set_title) {
            button.rect = title_button_rect;
            button.label = Text::literal("Set title");
        }
        let icon_rect = [
            field_rect[0],
            title_rect[1] + FIELD_HEIGHT + PANEL_PAD,
            field_rect[2],
            FIELD_HEIGHT,
        ];
        let icon_button_rect = [button_rect[0], icon_rect[1], BUTTON_WIDTH, FIELD_HEIGHT];
        if let Some(field) = widgets.text_field_mut(*entry_icon) {
            field.rect = icon_rect;
            field.suggestion = Some("Insert icon item id (e.g. minecraft:stone)".to_owned());
        }
        if let Some(button) = widgets.button_mut(*set_icon) {
            button.rect = icon_button_rect;
            button.label = Text::literal("Set icon");
        }
        let row_button_rect = |which: usize| -> [f32; 4] {
            let count = 3.0 * BUTTON_WIDTH + 2.0 * BUTTON_GAP;
            let start = frame[0] + (frame[2] - count) / 2.0;
            [
                start + which as f32 * (BUTTON_WIDTH + BUTTON_GAP),
                frame[1] + frame[3] - PANEL_PAD - FIELD_HEIGHT,
                BUTTON_WIDTH,
                FIELD_HEIGHT,
            ]
        };
        let gesture_button_rect = |which: usize| -> [f32; 4] {
            let count = 3.0 * BUTTON_WIDTH + 2.0 * BUTTON_GAP;
            let start = frame[0] + (frame[2] - count) / 2.0;
            [
                start + which as f32 * (BUTTON_WIDTH + BUTTON_GAP),
                frame[1] + frame[3] - PANEL_PAD - FIELD_HEIGHT - PANEL_PAD - FIELD_HEIGHT,
                BUTTON_WIDTH,
                FIELD_HEIGHT,
            ]
        };
        if let Some(button) = widgets.button_mut(*remove_entry) {
            button.rect = gesture_button_rect(0);
            button.label = Text::literal("Remove entry");
        }
        if let Some(button) = widgets.button_mut(*move_entry) {
            button.rect = gesture_button_rect(1);
            button.label = Text::literal("Move entry");
        }
        if let Some(button) = widgets.button_mut(*pick) {
            button.rect = gesture_button_rect(2);
            button.label = Text::literal("Pick key");
        }
        if let Some(button) = widgets.button_mut(*next) {
            button.rect = row_button_rect(0);
            button.label = Text::literal("Select");
        }
        if let Some(button) = widgets.button_mut(*delete) {
            button.rect = row_button_rect(1);
            button.label = Text::literal("Delete");
        }
        if let Some(button) = widgets.button_mut(*new_bundle) {
            button.rect = row_button_rect(2);
            button.label = Text::literal("New bundle");
        }
        if widgets.draw(draw, host, event.screen.mouse).is_err() {
            return;
        }
        let first_row = frame[1]
            + PANEL_PAD
            + TITLE_HEIGHT
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD
            + FIELD_HEIGHT
            + PANEL_PAD;
        if empty {
            draw.text(
                "No bundles yet - add one above",
                [frame[0] + PANEL_PAD, first_row + 2.0],
                EMPTY_COLOUR,
                false,
            );
        }
        for (index, (name, entries, bookmark, is_active)) in bundles.iter().enumerate() {
            let y = first_row + index as f32 * ROW_HEIGHT;
            let colour = if *is_active {
                ACTIVE_COLOUR
            } else {
                LABEL_COLOUR
            };
            let marker = if *is_active { "* " } else { "  " };
            // The jar's screen shows the raw int: -1 is no bookmark.
            let bookmark = match *bookmark {
                Some(at) => at.to_string(),
                None => "-1".to_owned(),
            };
            let line = format!("{marker}{name} [{entries} keys, #{bookmark}]");
            draw.text(&line, [frame[0] + PANEL_PAD, y], colour, *is_active);
        }
        if let Some(name) = active_name {
            let line = format!("active: {name}");
            draw.text(
                &line,
                [
                    frame[0] + PANEL_PAD,
                    first_row + rows as f32 * ROW_HEIGHT + 2.0,
                ],
                MUTED_COLOUR,
                false,
            );
        }
    }

    /// The radial ring. The pure rule fixes each wedge's sample band as a
    /// torus sector in GUI pixels, names the highlighted wedge and lays out the
    /// entry's title and icon; the host only turns those into pixels and
    /// paints them. A single-entry ring is painted too when its bookmark is
    /// cleared (the jar's -1), so the screenshot oracle can fail.
    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != RADIAL_LAYER_ID {
            return;
        }
        let [width, height] = event.draw.size();
        let cursor = host.cursor();
        let now = host.millis();
        {
            let mut state = self.state();
            state.gui_size = [width.max(0.0) as u32, height.max(0.0) as u32];
        }
        let (open, entries, bookmark, menu) = {
            let state = self.state();
            let entries: Vec<(String, String)> = state
                .manager
                .active()
                .map(|bundle| {
                    bundle
                        .entries
                        .iter()
                        .map(|entry| (entry.title.clone(), entry.icon.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let bookmark = state.manager.active().and_then(|bundle| bundle.bookmark);
            let menu = state.radial.clone();
            let open = state.radial.open;
            (open, entries, bookmark, menu)
        };
        if !open {
            let mut state = self.state();
            state.hover.clear();
            state.hovered = None;
            return;
        }
        let highlight = RadialMenu::highlight(entries.len(), bookmark);
        // The jar's `render` reads the cursor each frame and feeds
        // `getElementUnderMouse(!trackOffCircleMouse())`; `trackOffCircleMouse`
        // is true by default, so the overlay keeps selecting past `OUTER`.
        let hovered = RadialMenu::hovered(cursor, [width, height], entries.len(), false);
        let outers: Vec<f32> = {
            let mut state = self.state();
            state.hovered = hovered;
            state.hover.tick(now, hovered, entries.len());
            (0..entries.len())
                .map(|index| state.hover.outer_radius(index))
                .collect()
        };
        for (index, (title, icon)) in entries.iter().enumerate() {
            // The jar's wedge: an annular sector of quads around the centre,
            // painted at 0.6 (0.7 for the hovered or highlighted wedge).
            let colour = RadialMenu::segment_color(index, entries.len(), hovered, highlight);
            let alpha = RadialMenu::wedge_alpha(index, hovered, highlight);
            let argb = wedge_fill(colour, alpha);
            for quad in RadialMenu::torus_quads_at(index, entries.len(), outers[index]) {
                let points = quad.map(|[x, y]| [x + width / 2.0, y + height / 2.0]);
                event.draw.quad(points, argb);
            }
            let stack = Self::icon_stack(host, icon);
            let label = menu.label(
                index,
                entries.len(),
                title,
                stack.is_some(),
                [width, height],
                |text| event.draw.text_width(text),
            );
            let Some(label) = label else {
                continue;
            };
            if let (Some(at), Some(stack)) = (label.icon, stack.as_ref()) {
                let at = [at[0] as f32, at[1] as f32];
                let _ = event.draw.item_stack(stack, at, RADIAL_ICON_SIZE);
            }
            // The jar translates to the wedge middle, scales by FONT_SIZE and
            // draws every line in that space.
            let mut draws = vec![GuiDraw::Push(vec![
                PoseOp::Translate(label.centre[0], label.centre[1]),
                PoseOp::Scale(menu.font_size(), menu.font_size()),
            ])];
            for line in &label.lines {
                draws.push(GuiDraw::Text {
                    text: Text::literal(line.text.clone()),
                    x: line.at[0],
                    y: line.at[1],
                    color: RADIAL_LABEL_COLOUR,
                    shadow: true,
                });
            }
            draws.push(GuiDraw::Pop);
            let _ = event.draw.gui_paint(&draws);
        }
    }
}
