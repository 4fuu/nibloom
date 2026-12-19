//! Input method composition and key forwarding for NSH.
//!
//! NSH's native text inputs are the only views on which a platform input
//! method composes. Each window therefore contains a transparent, one-point
//! `Input` overlay focused only while its winit window allows IME. NSH sends
//! the overlay's composition and committed text through its ordinary
//! `CompositionChange` and `ChangeText` events, which become winit `Ime`
//! events.
//!
//! A focused native input owns its keys in NSH, so the window's root view no
//! longer hears them. While the overlay is focused, a window-scoped NSH
//! keymap consumes named keys, editing/navigation keys and modified character
//! keys and turns its handlers into synthetic winit key events. Bindings are
//! registered `pass_through`, and are switched to consuming only while the
//! overlay holds NSH's keyboard focus; otherwise keys continue to the root's
//! raw handlers as before. Unmodified character keys are deliberately not
//! bound: they type into the native overlay, whose text deltas and
//! composition reach the application as `Ime::Commit` / `Ime::Preedit`.
//!
//! While an input method composes, every binding becomes pass-through again
//! so the native input receives Enter, Escape, arrows and character keys for
//! candidate selection and commit/cancel. Committed text reported before the
//! composition's end is held until the end event, which emits the empty
//! preedit followed by the commit.
//!
//! NSH ignores a controlled `Input` value write equal to the previous bound
//! value, so clearing the overlay writes one of several invisible marker
//! values and the next reported full text is diffed against the previous
//! one: growth while a clear is still pending contributes only its suffix,
//! and text after an applied clear has its marker stripped. Markers rotate
//! away from both the last applied and last observed marker so a fresh buffer
//! is distinguishable from un-applied growth. Forwarded
//! keys are synthesized from the US layout with an immediate release, since
//! a focused native input owns key-up events. Modified character keys and
//! named keys therefore become winit key events, while layout-composed or
//! input-method text reaches the application through `Ime`. A modified
//! character that a layout would type (AltGr, Option) is taken as a shortcut
//! before the native input can compose it, and synthetic key repeats report
//! `repeat: false`.

use std::rc::Rc;
use std::sync::Arc;

use nsh_core::element::{
    input, on_key_with_handle, Composition, ElementRef, KeyBindingHandle, KeyOptions, KeyScope,
    Length, PointerEvents,
};
use nsh_core::geometry::px;
use nsh_core::keymap::{Keystroke, Modifiers as NshModifiers, OverFocused, When};
use nsh_core::platform::Os;
use nsh_core::prelude::*;
use nsh_core::Color as NshColor;

use crate::event::{Ime, WindowEvent};
use crate::keyboard::{KeyCode, NamedKey};
use crate::nsh::WindowShared;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BindingMods {
    pub(crate) ctrl: bool,
    pub(crate) alt: bool,
    pub(crate) shift: bool,
    pub(crate) cmd: bool,
}

impl BindingMods {
    pub(crate) fn nsh(self) -> NshModifiers {
        NshModifiers {
            ctrl: self.ctrl,
            alt: self.alt,
            shift: self.shift,
            cmd: self.cmd,
            alt_graph: false,
        }
    }

    fn text(self) -> String {
        let mut text = String::new();
        if self.ctrl {
            text.push_str("ctrl+");
        }
        if self.alt {
            text.push_str("alt+");
        }
        if self.shift {
            text.push_str("shift+");
        }
        if self.cmd {
            text.push_str("cmd+");
        }
        text
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SyntheticLogical {
    Char(char),
    Named(NamedKey),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SyntheticKey {
    pub(crate) logical: SyntheticLogical,
    pub(crate) code: KeyCode,
}

const CHAR_KEYS: &[(&str, char, KeyCode)] = &[
    ("a", 'a', KeyCode::KeyA),
    ("b", 'b', KeyCode::KeyB),
    ("c", 'c', KeyCode::KeyC),
    ("d", 'd', KeyCode::KeyD),
    ("e", 'e', KeyCode::KeyE),
    ("f", 'f', KeyCode::KeyF),
    ("g", 'g', KeyCode::KeyG),
    ("h", 'h', KeyCode::KeyH),
    ("i", 'i', KeyCode::KeyI),
    ("j", 'j', KeyCode::KeyJ),
    ("k", 'k', KeyCode::KeyK),
    ("l", 'l', KeyCode::KeyL),
    ("m", 'm', KeyCode::KeyM),
    ("n", 'n', KeyCode::KeyN),
    ("o", 'o', KeyCode::KeyO),
    ("p", 'p', KeyCode::KeyP),
    ("q", 'q', KeyCode::KeyQ),
    ("r", 'r', KeyCode::KeyR),
    ("s", 's', KeyCode::KeyS),
    ("t", 't', KeyCode::KeyT),
    ("u", 'u', KeyCode::KeyU),
    ("v", 'v', KeyCode::KeyV),
    ("w", 'w', KeyCode::KeyW),
    ("x", 'x', KeyCode::KeyX),
    ("y", 'y', KeyCode::KeyY),
    ("z", 'z', KeyCode::KeyZ),
    ("0", '0', KeyCode::Digit0),
    ("1", '1', KeyCode::Digit1),
    ("2", '2', KeyCode::Digit2),
    ("3", '3', KeyCode::Digit3),
    ("4", '4', KeyCode::Digit4),
    ("5", '5', KeyCode::Digit5),
    ("6", '6', KeyCode::Digit6),
    ("7", '7', KeyCode::Digit7),
    ("8", '8', KeyCode::Digit8),
    ("9", '9', KeyCode::Digit9),
    ("-", '-', KeyCode::Minus),
    ("=", '=', KeyCode::Equal),
    ("[", '[', KeyCode::BracketLeft),
    ("]", ']', KeyCode::BracketRight),
    ("\\", '\\', KeyCode::Backslash),
    (";", ';', KeyCode::Semicolon),
    ("'", '\'', KeyCode::Quote),
    (",", ',', KeyCode::Comma),
    (".", '.', KeyCode::Period),
    ("/", '/', KeyCode::Slash),
    ("`", '`', KeyCode::Backquote),
];

const NAMED_KEYS: &[(&str, NamedKey, KeyCode)] = &[
    ("enter", NamedKey::Enter, KeyCode::Enter),
    ("escape", NamedKey::Escape, KeyCode::Escape),
    ("tab", NamedKey::Tab, KeyCode::Tab),
    ("backspace", NamedKey::Backspace, KeyCode::Backspace),
    ("delete", NamedKey::Delete, KeyCode::Delete),
    ("insert", NamedKey::Insert, KeyCode::Insert),
    ("home", NamedKey::Home, KeyCode::Home),
    ("end", NamedKey::End, KeyCode::End),
    ("pageup", NamedKey::PageUp, KeyCode::PageUp),
    ("pagedown", NamedKey::PageDown, KeyCode::PageDown),
    ("up", NamedKey::ArrowUp, KeyCode::ArrowUp),
    ("down", NamedKey::ArrowDown, KeyCode::ArrowDown),
    ("left", NamedKey::ArrowLeft, KeyCode::ArrowLeft),
    ("right", NamedKey::ArrowRight, KeyCode::ArrowRight),
    ("space", NamedKey::Space, KeyCode::Space),
    ("f1", NamedKey::F1, KeyCode::F1),
    ("f2", NamedKey::F2, KeyCode::F2),
    ("f3", NamedKey::F3, KeyCode::F3),
    ("f4", NamedKey::F4, KeyCode::F4),
    ("f5", NamedKey::F5, KeyCode::F5),
    ("f6", NamedKey::F6, KeyCode::F6),
    ("f7", NamedKey::F7, KeyCode::F7),
    ("f8", NamedKey::F8, KeyCode::F8),
    ("f9", NamedKey::F9, KeyCode::F9),
    ("f10", NamedKey::F10, KeyCode::F10),
    ("f11", NamedKey::F11, KeyCode::F11),
    ("f12", NamedKey::F12, KeyCode::F12),
    ("f13", NamedKey::F13, KeyCode::F13),
    ("f14", NamedKey::F14, KeyCode::F14),
    ("f15", NamedKey::F15, KeyCode::F15),
    ("f16", NamedKey::F16, KeyCode::F16),
    ("f17", NamedKey::F17, KeyCode::F17),
    ("f18", NamedKey::F18, KeyCode::F18),
    ("f19", NamedKey::F19, KeyCode::F19),
    ("f20", NamedKey::F20, KeyCode::F20),
    ("f21", NamedKey::F21, KeyCode::F21),
    ("f22", NamedKey::F22, KeyCode::F22),
    ("f23", NamedKey::F23, KeyCode::F23),
    ("f24", NamedKey::F24, KeyCode::F24),
];

/// The US-layout character typed by `c` while Shift is held.
pub(crate) fn shifted_char(c: char) -> char {
    match c {
        'a'..='z' => c.to_ascii_uppercase(),
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        '`' => '~',
        other => other,
    }
}

fn should_bind(logical: SyntheticLogical, mods: BindingMods) -> bool {
    match logical {
        SyntheticLogical::Char(_) | SyntheticLogical::Named(NamedKey::Space) => {
            mods.ctrl || mods.alt || mods.cmd
        }
        SyntheticLogical::Named(_) => true,
    }
}

fn bind_key(
    shared: &Arc<WindowShared>,
    handles: &mut Vec<KeyBindingHandle>,
    token: &str,
    key: SyntheticKey,
    mods: BindingMods,
    os: Os,
) {
    let text = format!("{}{token}", mods.text());
    let Ok(parsed) = Keystroke::parse(&text, os) else {
        return;
    };
    if parsed.reserved(os).is_some() {
        return;
    }
    let handler_shared = shared.clone();
    let handle = on_key_with_handle(
        &text,
        KeyOptions {
            scope: KeyScope::Window,
            when: When::Always,
            repeat: true,
            pass_through: true,
            for_focus: false,
            over_focused: OverFocused::Never,
        },
        move |_| {
            if handler_shared.ime_forwards_keys() {
                handler_shared.emit_ime_key(key, mods);
            }
        },
    );
    handles.push(handle);
}

/// Registers the keymap that forwards keys while a window's IME overlay is
/// focused. All bindings are window-scoped and initially pass through.
pub(crate) fn register_keymap(shared: Arc<WindowShared>) -> Rc<Vec<KeyBindingHandle>> {
    let os = nsh_core::element::os();
    let mut handles = Vec::with_capacity(1280);
    for ctrl in [false, true] {
        for alt in [false, true] {
            for shift in [false, true] {
                for cmd in [false, true] {
                    let mods = BindingMods {
                        ctrl,
                        alt,
                        shift,
                        cmd,
                    };
                    for &(token, ch, code) in CHAR_KEYS {
                        let logical = SyntheticLogical::Char(ch);
                        if should_bind(logical, mods) {
                            bind_key(
                                &shared,
                                &mut handles,
                                token,
                                SyntheticKey { logical, code },
                                mods,
                                os,
                            );
                        }
                    }
                    for &(token, named, code) in NAMED_KEYS {
                        let logical = SyntheticLogical::Named(named);
                        if should_bind(logical, mods) {
                            bind_key(
                                &shared,
                                &mut handles,
                                token,
                                SyntheticKey { logical, code },
                                mods,
                                os,
                            );
                        }
                    }
                }
            }
        }
    }
    Rc::new(handles)
}

fn set_pass_through(handles: &[KeyBindingHandle], pass_through: bool) {
    for handle in handles {
        handle.set_pass_through(pass_through);
    }
}

/// The reactive position, size and clearing value of a window's IME overlay.
#[derive(Clone, Copy)]
pub(crate) struct ImeSignals {
    pub(crate) value: Signal<String>,
    pub(crate) left: Signal<Length>,
    pub(crate) top: Signal<Length>,
    pub(crate) width: Signal<Length>,
    pub(crate) height: Signal<Length>,
}

impl ImeSignals {
    pub(crate) fn new() -> Self {
        Self {
            value: signal_with(String::new(), SignalEquals::Never),
            left: signal(Length::from(px(0.0))),
            top: signal(Length::from(px(0.0))),
            width: signal(Length::from(px(1.0))),
            height: signal(Length::from(px(1.0))),
        }
    }

    pub(crate) fn set_area(&self, x: f32, y: f32, width: f32, height: f32) {
        self.left.set(Length::from(px(x)));
        self.top.set(Length::from(px(y)));
        self.width.set(Length::from(px(width.max(1.0))));
        self.height.set(Length::from(px(height.max(1.0))));
    }

    /// Clears the native input with a marker different from both the current
    /// bound value and `avoid`, the marker of the text last observed.
    pub(crate) fn clear_avoiding(&self, avoid: Option<char>) {
        let current = self.value.get_untracked();
        let avoid = avoid.filter(|c| is_overlay_marker(*c));
        let next = OVERLAY_MARKERS
            .iter()
            .copied()
            .find(|marker| {
                *marker != current.as_str()
                    && marker.chars().next().is_some_and(|c| Some(c) != avoid)
            })
            .unwrap_or(OVERLAY_MARKERS[0]);
        self.value.set(next.to_owned());
    }
}

/// Invisible sentinels that make a cleared controlled input update even when
/// the bound value was already empty. Each is a single zero-width character.
const OVERLAY_MARKERS: [&str; 3] = ["\u{200b}", "\u{200c}", "\u{200d}"];

fn is_overlay_marker(c: char) -> bool {
    OVERLAY_MARKERS
        .iter()
        .any(|marker| marker.chars().next() == Some(c))
}

fn overlay_marker_char(text: &str) -> Option<char> {
    text.chars().next().filter(|c| is_overlay_marker(*c))
}

fn strip_overlay_marker(text: &str) -> Option<&str> {
    OVERLAY_MARKERS
        .iter()
        .find_map(|marker| text.strip_prefix(marker))
}

/// The text a full native-input value adds since `last_raw`. Growth while a
/// clear is pending keeps `last_raw` as its prefix; after an applied clear
/// the value starts with a rotated marker instead.
fn overlay_delta<'a>(last_raw: &str, raw: &'a str) -> &'a str {
    if raw == last_raw {
        return "";
    }
    if !last_raw.is_empty() {
        if let Some(suffix) = raw.strip_prefix(last_raw) {
            return suffix;
        }
    }
    strip_overlay_marker(raw).unwrap_or(raw)
}

/// The invisible native text input that receives IME input for one window.
pub(crate) fn overlay(
    shared: Arc<WindowShared>,
    signals: ImeSignals,
    input_ref: ElementRef,
    handles: Rc<Vec<KeyBindingHandle>>,
) -> impl IntoElement {
    let change_shared = shared.clone();
    let focus_handles = handles.clone();
    let blur_handles = handles.clone();
    let composition_handles = handles;
    let composition_shared = change_shared.clone();
    let focus_shared = change_shared.clone();
    let blur_shared = change_shared.clone();
    input()
        .absolute()
        .left(signals.left)
        .top(signals.top)
        .w(signals.width)
        .h(signals.height)
        .opacity(0.0)
        .pointer_events(PointerEvents::None)
        .text_color(NshColor::TRANSPARENT)
        .caret(false)
        .value(signals.value)
        .element_ref(&input_ref)
        .on_change(move |text: &str| {
            signals.clear_avoiding(overlay_marker_char(text));
            change_shared.on_ime_overlay_change(text);
        })
        .on_composition_change(move |composition: &Composition| {
            if composition.composing {
                set_pass_through(&composition_handles, true);
            }
            let focused = composition_shared.ime_focused();
            composition_shared.on_ime_composition(composition);
            if !composition.composing && focused {
                set_pass_through(&composition_handles, false);
            }
        })
        .on_focus(move || {
            if focus_shared.cache().ime_allowed {
                set_pass_through(&focus_handles, false);
                focus_shared.on_ime_focus();
            }
        })
        .on_blur(move || {
            set_pass_through(&blur_handles, true);
            blur_shared.on_ime_blur();
        })
}

pub(crate) fn focus_overlay(input_ref: &ElementRef, shared: &WindowShared) {
    if shared.cache().ime_allowed && !shared.ime_focused() {
        input_ref.focus();
    }
}

#[derive(Default)]
pub(crate) struct ImeState {
    pub(crate) focused: bool,
    pub(crate) announced: bool,
    pub(crate) composing: bool,
    pending_commit: String,
    overlay_text: String,
}

impl WindowShared {
    pub(crate) fn ime_focused(&self) -> bool {
        self.ime.lock().unwrap_or_else(|e| e.into_inner()).focused
    }

    pub(crate) fn ime_forwards_keys(&self) -> bool {
        let ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
        ime.focused && !ime.composing
    }

    pub(crate) fn set_ime_announced(&self, allowed: bool) {
        let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
        ime.composing = false;
        ime.pending_commit.clear();
        ime.announced = allowed;
    }

    pub(crate) fn reset_ime_composition(&self) {
        let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
        ime.composing = false;
        ime.pending_commit.clear();
    }

    pub(crate) fn on_ime_focus(&self) {
        let enabled = {
            let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
            ime.focused = true;
            ime.composing = false;
            ime.pending_commit.clear();
            if ime.announced {
                false
            } else {
                ime.announced = true;
                true
            }
        };
        if enabled {
            self.emit_window_event(WindowEvent::Ime(Ime::Enabled));
        }
    }

    pub(crate) fn on_ime_blur(&self) {
        let disabled = {
            let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
            ime.focused = false;
            ime.composing = false;
            ime.pending_commit.clear();
            std::mem::take(&mut ime.announced)
        };
        if disabled {
            self.emit_window_event(WindowEvent::Ime(Ime::Disabled));
        }
    }

    pub(crate) fn clear_ime_overlay(&self, signals: &ImeSignals) {
        let avoid = {
            let ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
            overlay_marker_char(&ime.overlay_text)
        };
        signals.clear_avoiding(avoid);
    }

    pub(crate) fn on_ime_overlay_change(&self, raw: &str) {
        let allowed = self.cache().ime_allowed;
        let commit = {
            let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
            let delta = overlay_delta(&ime.overlay_text, raw).to_owned();
            ime.overlay_text.clear();
            ime.overlay_text.push_str(raw);
            if !allowed || delta.is_empty() {
                None
            } else if ime.composing {
                ime.pending_commit.clear();
                ime.pending_commit.push_str(&delta);
                None
            } else {
                Some(delta)
            }
        };
        if let Some(text) = commit {
            self.emit_window_event(WindowEvent::Ime(Ime::Commit(text)));
        }
    }

    pub(crate) fn on_ime_composition(&self, composition: &Composition) {
        if !self.cache().ime_allowed {
            return;
        }
        if composition.composing {
            {
                let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
                ime.composing = true;
                ime.pending_commit.clear();
            }
            let len = composition.text.len();
            let cursor = (!composition.text.is_empty()).then_some((len, len));
            self.emit_window_event(WindowEvent::Ime(Ime::Preedit(
                composition.text.clone(),
                cursor,
            )));
            return;
        }
        let (was_composing, pending) = {
            let mut ime = self.ime.lock().unwrap_or_else(|e| e.into_inner());
            let was = ime.composing;
            ime.composing = false;
            let pending = std::mem::take(&mut ime.pending_commit);
            (was, pending)
        };
        if was_composing {
            self.emit_window_event(WindowEvent::Ime(Ime::Preedit(String::new(), None)));
        }
        if !pending.is_empty() {
            self.emit_window_event(WindowEvent::Ime(Ime::Commit(pending)));
        }
    }
}
