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

use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    self, ClientHost, ClientTickPostEvent, CommandEvent, Flow, GuiLayer, GuiLayerDrawEvent,
    GuiLayerPlacement, Hooks, KeyMappingPreEvent, KeyRegistration, RegisterGuiLayersEvent,
    Registrar, RegistrationContext, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenRenderPostEvent, Text,
};
use runtime::{MOD_ID, Manager, PriorityKeys, RadialMenu};

/// The HUD layer the radial ring is painted on, above everything else.
const RADIAL_LAYER_ID: &str = "keybindbundles:radial";
/// The bookmarked wedge's band: bright green, absent from the test scene.
const RADIAL_HIGHLIGHT: u32 = 0xFF_00_FF_00;
/// Every other wedge's band: dim blue.
const RADIAL_WEDGE: u32 = 0xFF_10_20_60;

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

/// The screen while it is open.
struct Screen {
    widgets: Widgets,
    name: WidgetId,
    add: WidgetId,
    next: WidgetId,
    delete: WidgetId,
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
    /// `KeyMappingUtil`'s held mappings while the bundle key is down.
    priority: PriorityKeys,
    /// Whether the trigger mapping was down at the last client tick, for the
    /// press/release edge the takeover follows.
    trigger_down: bool,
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

    /// The trigger is the jar's `RadialKeyMapping`: a bundle with a choice opens
    /// the radial overlay (the highlighted wedge is the bookmark); a bundle with
    /// one entry fires the bookmarked mapping through `click_mapping` as before.
    fn trigger(&self, host: &mut dyn ClientHost) {
        let (opened, wedge, target, armed) = {
            let mut state = self.state();
            let entries = state
                .manager
                .active()
                .map_or(0, |bundle| bundle.entries.len());
            let opened = state.radial.press(entries);
            let wedge = state
                .manager
                .active()
                .and_then(|bundle| RadialMenu::highlight(bundle.entries.len(), bundle.bookmark));
            let target = state
                .manager
                .active()
                .and_then(|bundle| bundle.entries.get(bundle.bookmark))
                .map(|entry| entry.key.clone());
            let armed = opened
                .then_some(target.as_deref())
                .flatten()
                .and_then(|key| state.radial.arm(key));
            if !opened {
                state.triggers += 1;
                state.dispatched = target.clone();
            }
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
                Ok(()) => Self::say(host, format!("keybindbundles: dispatched {key}")),
                Err(err) => Self::say(host, format!("keybindbundles: dispatch refused {err:?}")),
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
        let next = widgets.add_button(Button::new([0.0; 4], Text::literal("Select")));
        let delete = widgets.add_button(Button::new([0.0; 4], Text::literal("Delete")));
        widgets.set_focus(host, Some(name));
        state.screen = Some(Screen {
            widgets,
            name,
            add,
            next,
            delete,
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

    /// A widget press: the three buttons act on the manager.
    fn press(&self, outcome: Outcome) {
        let Outcome::Pressed(pressed) = outcome else {
            return;
        };
        let which = {
            let state = self.state();
            let Some(screen) = state.screen.as_ref() else {
                return;
            };
            if screen.add == pressed {
                "add"
            } else if screen.next == pressed {
                "next"
            } else if screen.delete == pressed {
                "delete"
            } else {
                ""
            }
        };
        match which {
            "add" => self.add_from_field(),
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
                let target = {
                    let state = self.state();
                    state.manager.active().map(|bundle| bundle.name.clone())
                };
                if let Some(name) = target {
                    let deleted = {
                        let mut state = self.state();
                        let id = state
                            .manager
                            .active()
                            .map(|bundle| bundle.id.clone())
                            .unwrap_or_default();
                        state.manager.delete(&id)
                    };
                    self.state().notice = Some(if deleted {
                        format!("deleted {name}")
                    } else {
                        format!("could not delete {name}")
                    });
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
        if let Some(notice) = state.notice.as_deref() {
            line.push_str(&format!(" notice={notice}"));
        }
        let wedge = state
            .manager
            .active()
            .and_then(|bundle| RadialMenu::highlight(bundle.entries.len(), bundle.bookmark))
            .map_or_else(|| "-".to_owned(), |w| w.to_string());
        line.push_str(&format!(
            " radial={} toggle={} release={} wedge={wedge} takeover={} held={} presses={}",
            if state.radial.open { "open" } else { "closed" },
            u8::from(state.radial.toggle),
            u8::from(state.radial.trigger_on_release),
            if !state.priority.enabled() {
                "off"
            } else if state.priority.engaged() {
                "on"
            } else {
                "idle"
            },
            state.priority.tick_held(),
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
                    || (Vec::new(), 0),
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
            self.state().radial.release();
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
                "/keybindbundles open|close|status|add NAME|select NAME|delete NAME|key NAME MAPPING|bookmark NAME INDEX|toggle-menu|trigger-on-release|takeover on|off|trigger",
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
            screen.widgets.char_typed(host, event.c)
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
        if !self.is_open(host) || event.key == "key.keyboard.escape" {
            return Flow::Continue;
        }
        let outcome = {
            let mut state = self.state();
            let Some(screen) = state.screen.as_mut() else {
                return Flow::Continue;
            };
            screen.widgets.key_pressed(host, event.key, event.modifiers)
        };
        self.press(outcome);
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
            screen
                .widgets
                .mouse_pressed(host, event.screen.mouse, event.button, event.modifiers)
        };
        self.press(outcome);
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
            screen.widgets.mouse_released(event.button)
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
                .widgets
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
        let bundles: Vec<(String, usize, usize, bool)> = state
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
        let Screen {
            widgets,
            name,
            add,
            next,
            delete,
        } = screen;
        let draw = &mut *event.draw;
        let [width, height] = draw.size();
        let rows = bundles.len().max(1);
        let body = TITLE_HEIGHT
            + FIELD_HEIGHT
            + PANEL_PAD
            + (rows as f32) * ROW_HEIGHT
            + FIELD_HEIGHT
            + PANEL_PAD;
        let frame = [
            ((width - PANEL_WIDTH) / 2.0).floor().max(0.0),
            (height * PANEL_TOP_FRACTION).floor().max(0.0),
            PANEL_WIDTH,
            PANEL_PAD + body + PANEL_PAD,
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
        let row_button_rect = |which: usize| -> [f32; 4] {
            let count = 2.0 * BUTTON_WIDTH + BUTTON_GAP;
            let start = frame[0] + (frame[2] - count) / 2.0;
            [
                start + which as f32 * (BUTTON_WIDTH + BUTTON_GAP),
                frame[1] + frame[3] - PANEL_PAD - FIELD_HEIGHT,
                BUTTON_WIDTH,
                FIELD_HEIGHT,
            ]
        };
        if let Some(button) = widgets.button_mut(*next) {
            button.rect = row_button_rect(0);
            button.label = Text::literal("Select");
        }
        if let Some(button) = widgets.button_mut(*delete) {
            button.rect = row_button_rect(1);
            button.label = Text::literal("Delete");
        }
        if widgets.draw(draw, host, event.screen.mouse).is_err() {
            return;
        }
        let first_row = frame[1] + PANEL_PAD + TITLE_HEIGHT + FIELD_HEIGHT + PANEL_PAD;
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
    /// fraction of the GUI and names the highlighted wedge; the host only turns
    /// those fractions into pixels and paints them. Nothing is drawn for a
    /// single-entry bundle, so the screenshot oracle can fail.
    fn gui_layer_draw(&self, _: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != RADIAL_LAYER_ID {
            return;
        }
        let (open, count, bookmark) = {
            let state = self.state();
            let active = state.manager.active();
            (
                state.radial.open,
                active.map_or(0, |bundle| bundle.entries.len()),
                active.map_or(0, |bundle| bundle.bookmark),
            )
        };
        if !open {
            return;
        }
        let Some(highlight) = RadialMenu::highlight(count, bookmark) else {
            return;
        };
        let [width, height] = event.draw.size();
        for index in 0..count {
            let Some([x, y, w, h]) = RadialMenu::band(index, count) else {
                continue;
            };
            let colour = if index == highlight {
                RADIAL_HIGHLIGHT
            } else {
                RADIAL_WEDGE
            };
            event
                .draw
                .fill([x * width, y * height, w * width, h * height], colour);
        }
    }
}
