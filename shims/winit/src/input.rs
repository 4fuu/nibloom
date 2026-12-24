//! Translates NSH input events into winit 0.30 window events.

use nsh_core::geometry::{Point, Points};
use nsh_core::keymap::Modifiers as NshModifiers;
use nsh_core::element::{FileDragEvent, FileDropEvent};
use nsh_core::{
    AuxClickButton as NshAuxClickButton, AuxClickEvent, ContextMenuEvent, KeyEvent as NshKeyEvent,
    MouseButton as NshMouseButton, MouseEvent, PinchEvent, PinchPhase, PointerType, PressEvent,
    TouchEvent, TouchPhase as NshTouchPhase, WheelDelta, WheelEvent,
};

use crate::event::{
    DeviceId, ElementState, Force, KeyEvent, Modifiers, MouseButton, MouseScrollDelta,
    Touch, TouchPhase, WindowEvent,
};
use crate::keyboard::{
    Key, KeyCode, KeyLocation, ModifiersKeys, ModifiersState, NamedKey, NativeKey,
    NativeKeyCode, PhysicalKey, SmolStr,
};
use crate::nsh::WindowShared;

#[cfg(windows)]
fn wheel_lines_per_notch() -> u32 {
    use std::sync::LazyLock;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWHEELSCROLLLINES};

    static LINES: LazyLock<u32> = LazyLock::new(|| {
        let mut lines = 3u32;
        // SAFETY: SPI_GETWHEELSCROLLLINES writes one u32 to the supplied address.
        unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0) };
        lines
    });
    *LINES
}

#[cfg(any(windows, test))]
fn windows_wheel_delta(x: f32, y: f32, lines: u32) -> MouseScrollDelta {
    // NSH scales both axes by the vertical setting (capped at 20). Winc expects notches.
    let per_notch = lines.clamp(1, 20) as f32;
    MouseScrollDelta::LineDelta(-x / per_notch, -y / per_notch)
}

#[test]
fn windows_wheel_restores_notches_before_editor_scaling() {
    use MouseScrollDelta::LineDelta;
    assert_eq!(windows_wheel_delta(0.0, 3.0, 3), LineDelta(0.0, -1.0));
    assert_eq!(windows_wheel_delta(-10.0, 5.0, 5), LineDelta(2.0, -1.0));
    assert_eq!(windows_wheel_delta(0.0, -20.0, u32::MAX), LineDelta(0.0, 1.0));
    assert_eq!(windows_wheel_delta(1.0, 0.0, 0), LineDelta(-1.0, 0.0));
}

fn key_modifiers(mods: NshModifiers) -> ModifiersState {
    let mut state = ModifiersState::empty();
    state.set(ModifiersState::SHIFT, mods.shift);
    state.set(ModifiersState::CONTROL, mods.ctrl);
    state.set(ModifiersState::ALT, mods.alt);
    state.set(ModifiersState::SUPER, mods.cmd);
    state
}

fn apply_side_bits(code: Option<KeyCode>, state: ElementState, pressed: &mut ModifiersKeys) {
    let down = state == ElementState::Pressed;
    match code {
        Some(KeyCode::ShiftLeft) => pressed.set(ModifiersKeys::LSHIFT, down),
        Some(KeyCode::ShiftRight) => pressed.set(ModifiersKeys::RSHIFT, down),
        Some(KeyCode::ControlLeft) => pressed.set(ModifiersKeys::LCONTROL, down),
        Some(KeyCode::ControlRight) => pressed.set(ModifiersKeys::RCONTROL, down),
        Some(KeyCode::AltLeft) => pressed.set(ModifiersKeys::LALT, down),
        Some(KeyCode::AltRight) => pressed.set(ModifiersKeys::RALT, down),
        Some(KeyCode::SuperLeft) => pressed.set(ModifiersKeys::LSUPER, down),
        Some(KeyCode::SuperRight) => pressed.set(ModifiersKeys::RSUPER, down),
        _ => {}
    }
}

fn normalize_side_bits(state: ModifiersState, pressed: &mut ModifiersKeys) {
    if state.shift_key() {
        if !(pressed.contains(ModifiersKeys::LSHIFT) || pressed.contains(ModifiersKeys::RSHIFT)) {
            pressed.insert(ModifiersKeys::LSHIFT);
        }
    } else {
        pressed.remove(ModifiersKeys::LSHIFT | ModifiersKeys::RSHIFT);
    }
    if state.control_key() {
        if !(pressed.contains(ModifiersKeys::LCONTROL) || pressed.contains(ModifiersKeys::RCONTROL)) {
            pressed.insert(ModifiersKeys::LCONTROL);
        }
    } else {
        pressed.remove(ModifiersKeys::LCONTROL | ModifiersKeys::RCONTROL);
    }
    if state.alt_key() {
        if !(pressed.contains(ModifiersKeys::LALT) || pressed.contains(ModifiersKeys::RALT)) {
            pressed.insert(ModifiersKeys::LALT);
        }
    } else {
        pressed.remove(ModifiersKeys::LALT | ModifiersKeys::RALT);
    }
    if state.super_key() {
        if !(pressed.contains(ModifiersKeys::LSUPER) || pressed.contains(ModifiersKeys::RSUPER)) {
            pressed.insert(ModifiersKeys::LSUPER);
        }
    } else {
        pressed.remove(ModifiersKeys::LSUPER | ModifiersKeys::RSUPER);
    }
}

fn logical_key(key: &str) -> Key {
    if key == "Unidentified" {
        return Key::Unidentified(NativeKey::Unidentified);
    }
    if key == "Dead" {
        return Key::Dead(None);
    }
    if let Some(named) = NamedKey::from_dom_value(key) {
        return Key::Named(named);
    }
    Key::Character(SmolStr::new(key))
}

fn location_of(code: Option<KeyCode>) -> KeyLocation {
    match code {
        Some(
            KeyCode::ShiftLeft
            | KeyCode::ControlLeft
            | KeyCode::AltLeft
            | KeyCode::SuperLeft,
        ) => KeyLocation::Left,
        Some(
            KeyCode::ShiftRight
            | KeyCode::ControlRight
            | KeyCode::AltRight
            | KeyCode::SuperRight,
        ) => KeyLocation::Right,
        Some(
            KeyCode::Numpad0
            | KeyCode::Numpad1
            | KeyCode::Numpad2
            | KeyCode::Numpad3
            | KeyCode::Numpad4
            | KeyCode::Numpad5
            | KeyCode::Numpad6
            | KeyCode::Numpad7
            | KeyCode::Numpad8
            | KeyCode::Numpad9
            | KeyCode::NumpadAdd
            | KeyCode::NumpadBackspace
            | KeyCode::NumpadClear
            | KeyCode::NumpadClearEntry
            | KeyCode::NumpadComma
            | KeyCode::NumpadDecimal
            | KeyCode::NumpadDivide
            | KeyCode::NumpadEnter
            | KeyCode::NumpadEqual
            | KeyCode::NumpadHash
            | KeyCode::NumpadMemoryAdd
            | KeyCode::NumpadMemoryClear
            | KeyCode::NumpadMemoryRecall
            | KeyCode::NumpadMemoryStore
            | KeyCode::NumpadMemorySubtract
            | KeyCode::NumpadMultiply
            | KeyCode::NumpadParenLeft
            | KeyCode::NumpadParenRight
            | KeyCode::NumpadStar
            | KeyCode::NumpadSubtract,
        ) => KeyLocation::Numpad,
        _ => KeyLocation::Standard,
    }
}

fn us_layout_char(code: KeyCode) -> Option<char> {
    Some(match code {
        KeyCode::KeyA => 'a',
        KeyCode::KeyB => 'b',
        KeyCode::KeyC => 'c',
        KeyCode::KeyD => 'd',
        KeyCode::KeyE => 'e',
        KeyCode::KeyF => 'f',
        KeyCode::KeyG => 'g',
        KeyCode::KeyH => 'h',
        KeyCode::KeyI => 'i',
        KeyCode::KeyJ => 'j',
        KeyCode::KeyK => 'k',
        KeyCode::KeyL => 'l',
        KeyCode::KeyM => 'm',
        KeyCode::KeyN => 'n',
        KeyCode::KeyO => 'o',
        KeyCode::KeyP => 'p',
        KeyCode::KeyQ => 'q',
        KeyCode::KeyR => 'r',
        KeyCode::KeyS => 's',
        KeyCode::KeyT => 't',
        KeyCode::KeyU => 'u',
        KeyCode::KeyV => 'v',
        KeyCode::KeyW => 'w',
        KeyCode::KeyX => 'x',
        KeyCode::KeyY => 'y',
        KeyCode::KeyZ => 'z',
        KeyCode::Digit0 => '0',
        KeyCode::Digit1 => '1',
        KeyCode::Digit2 => '2',
        KeyCode::Digit3 => '3',
        KeyCode::Digit4 => '4',
        KeyCode::Digit5 => '5',
        KeyCode::Digit6 => '6',
        KeyCode::Digit7 => '7',
        KeyCode::Digit8 => '8',
        KeyCode::Digit9 => '9',
        KeyCode::Backquote => '`',
        KeyCode::Minus => '-',
        KeyCode::Equal => '=',
        KeyCode::BracketLeft => '[',
        KeyCode::BracketRight => ']',
        KeyCode::Backslash => '\\',
        KeyCode::Semicolon => ';',
        KeyCode::Quote => '\'',
        KeyCode::Comma => ',',
        KeyCode::Period => '.',
        KeyCode::Slash => '/',
        KeyCode::IntlBackslash => '\\',
        KeyCode::IntlRo => '\\',
        KeyCode::IntlYen => '\\',
        KeyCode::Numpad0 => '0',
        KeyCode::Numpad1 => '1',
        KeyCode::Numpad2 => '2',
        KeyCode::Numpad3 => '3',
        KeyCode::Numpad4 => '4',
        KeyCode::Numpad5 => '5',
        KeyCode::Numpad6 => '6',
        KeyCode::Numpad7 => '7',
        KeyCode::Numpad8 => '8',
        KeyCode::Numpad9 => '9',
        KeyCode::NumpadAdd => '+',
        KeyCode::NumpadSubtract => '-',
        KeyCode::NumpadMultiply | KeyCode::NumpadStar => '*',
        KeyCode::NumpadDivide => '/',
        KeyCode::NumpadDecimal => '.',
        KeyCode::NumpadComma => ',',
        KeyCode::NumpadEqual => '=',
        KeyCode::NumpadParenLeft => '(',
        KeyCode::NumpadParenRight => ')',
        KeyCode::NumpadHash => '#',
        KeyCode::Space => ' ',
        _ => return None,
    })
}

fn key_without_modifiers(logical: &Key, physical: PhysicalKey, shift: bool) -> Key {
    match logical {
        Key::Named(named) => Key::Named(*named),
        Key::Character(text) => {
            // Shifted symbols (US `Shift+2` -> `@`) are reported with the
            // symbol; their unshifted key is the physical US character. For
            // letters and unshifted characters the layout's own character
            // (lowercased) is the unshifted key.
            let mut chars = text.chars();
            let shifted_symbol = shift
                && matches!(
                    (chars.next(), chars.next()),
                    (Some(c), None) if c.is_ascii() && !c.is_ascii_alphanumeric()
                );
            if shifted_symbol {
                if let PhysicalKey::Code(code) = physical {
                    if let Some(c) = us_layout_char(code) {
                        return Key::Character(SmolStr::new(c.to_string()));
                    }
                }
            }
            Key::Character(SmolStr::new(text.to_lowercase()))
        }
        Key::Dead(_) => match physical {
            PhysicalKey::Code(code) => us_layout_char(code)
                .map(|c| Key::Character(SmolStr::new(c.to_string())))
                .unwrap_or(Key::Unidentified(NativeKey::Unidentified)),
            PhysicalKey::Unidentified(_) => Key::Unidentified(NativeKey::Unidentified),
        },
        other => other.clone(),
    }
}

fn key_text(logical: &Key) -> Option<SmolStr> {
    match logical {
        Key::Character(text) => Some(text.clone()),
        Key::Named(named) => named.to_text().map(SmolStr::new),
        _ => None,
    }
}

fn text_with_all_modifiers(logical: &Key, mods: NshModifiers) -> Option<SmolStr> {
    if mods.ctrl && !mods.alt && !mods.cmd {
        if let Key::Character(text) = logical {
            let mut chars = text.chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                if c.is_ascii() {
                    let ctrl = (c.to_ascii_lowercase() as u8) & 0x1f;
                    if ctrl != 0 {
                        return Some(SmolStr::new(((ctrl) as char).to_string()));
                    }
                }
            }
        }
    }
    key_text(logical)
}

fn winit_mouse_button(button: NshMouseButton) -> MouseButton {
    match button {
        NshMouseButton::Left => MouseButton::Left,
        NshMouseButton::Right => MouseButton::Right,
        NshMouseButton::Middle => MouseButton::Middle,
        NshMouseButton::Back => MouseButton::Back,
        NshMouseButton::Forward => MouseButton::Forward,
    }
}

fn touch_phase(phase: NshTouchPhase) -> TouchPhase {
    match phase {
        NshTouchPhase::Start => TouchPhase::Started,
        NshTouchPhase::Move => TouchPhase::Moved,
        NshTouchPhase::End => TouchPhase::Ended,
        NshTouchPhase::Cancel => TouchPhase::Cancelled,
    }
}

/// Decodes a local `file://` URI to its percent-decoded path bytes.
///
/// Non-file schemes, remote hosts (including Windows UNC hosts), queries,
/// fragments, NUL bytes and malformed escapes are rejected.
fn local_file_uri_path(uri: &str) -> Option<Vec<u8>> {
    let (scheme, rest) = uri.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    let slash = rest.find('/')?;
    let (host, path) = rest.split_at(slash);
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    if path.contains(['#', '?']) {
        return None;
    }
    let raw = path.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' {
            let hex = raw.get(index + 1..index + 3)?;
            let hi = (hex[0] as char).to_digit(16)?;
            let lo = (hex[1] as char).to_digit(16)?;
            bytes.push((hi * 16 + lo) as u8);
            index += 3;
        } else {
            bytes.push(raw[index]);
            index += 1;
        }
    }
    (!bytes.contains(&0)).then_some(bytes)
}

#[cfg(windows)]
fn file_path(uri: &str) -> Option<std::path::PathBuf> {
    windows_file_path(uri)
}

#[cfg(unix)]
fn file_path(uri: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let bytes = local_file_uri_path(uri)?;
    Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(any(windows, test))]
fn windows_file_path(uri: &str) -> Option<std::path::PathBuf> {
    let decoded = String::from_utf8(local_file_uri_path(uri)?).ok()?;
    // NSH's Windows OLE target writes drive paths as `file:///C:/...`.
    let path = decoded.strip_prefix('/')?;
    let bytes = path.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'/' {
        return None;
    }
    let mut path = path.replace('/', "\\");
    let drive = path[..1].to_ascii_uppercase();
    path.replace_range(..1, &drive);
    Some(std::path::PathBuf::from(path))
}

impl WindowShared {
    fn emit_modifiers(&self, mods: NshModifiers, code: Option<KeyCode>, state: Option<ElementState>) {
        let new_state = key_modifiers(mods);
        let changed = {
            let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
            if let (Some(code), Some(state)) = (code, state) {
                apply_side_bits(Some(code), state, &mut input.pressed_mods);
            }
            normalize_side_bits(new_state, &mut input.pressed_mods);
            let next = Modifiers::new(new_state, input.pressed_mods);
            if next != input.modifiers {
                input.modifiers = next;
                Some(next)
            } else {
                None
            }
        };
        if let Some(modifiers) = changed {
            self.emit_window_event(WindowEvent::ModifiersChanged(modifiers));
        }
    }

    fn physical_position(&self, page: Point<Points>) -> dpi::PhysicalPosition<f64> {
        let scale = self.cache().scale_factor;
        dpi::PhysicalPosition::new(page.x.0 as f64 * scale, page.y.0 as f64 * scale)
    }

    fn update_cursor(&self, page: Point<Points>, always_move: bool) {
        let position = self.physical_position(page);
        let (entered, moved) = {
            let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
            let entered = !input.cursor_inside;
            let moved = input.cursor != position;
            input.cursor = position;
            input.cursor_inside = true;
            (entered, moved)
        };
        if entered {
            self.emit_window_event(WindowEvent::CursorEntered {
                device_id: DeviceId::dummy(),
            });
        }
        if entered || moved || always_move {
            self.emit_window_event(WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position,
            });
        }
    }

    pub(crate) fn emit_ime_key(
        &self,
        key: crate::ime::SyntheticKey,
        mods: crate::ime::BindingMods,
    ) {
        use crate::ime::SyntheticLogical;

        let physical = PhysicalKey::Code(key.code);
        let logical = match key.logical {
            SyntheticLogical::Char(c) => {
                let c = if mods.shift {
                    crate::ime::shifted_char(c)
                } else {
                    c
                };
                Key::Character(SmolStr::new(c.to_string()))
            }
            SyntheticLogical::Named(named) => Key::Named(named),
        };
        let nsh_mods = mods.nsh();
        let key_without = key_without_modifiers(&logical, physical, mods.shift);
        let text_all = text_with_all_modifiers(&logical, nsh_mods);
        let text = key_text(&logical);
        let location = location_of(Some(key.code));
        self.emit_modifiers(nsh_mods, None, None);
        for state in [ElementState::Pressed, ElementState::Released] {
            let key_event = KeyEvent::new(
                physical,
                logical.clone(),
                text.clone(),
                location,
                state,
                false,
                text_all.clone(),
                key_without.clone(),
            );
            self.emit_window_event(WindowEvent::KeyboardInput {
                device_id: DeviceId::dummy(),
                event: key_event,
                is_synthetic: false,
            });
        }
        self.emit_modifiers(NshModifiers::default(), None, None);
    }

    pub(crate) fn handle_key(&self, event: &NshKeyEvent, state: ElementState) {
        let physical = match KeyCode::from_dom_code(&event.code) {
            Some(code) => PhysicalKey::Code(code),
            None => PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
        };
        let code = match physical {
            PhysicalKey::Code(code) => Some(code),
            PhysicalKey::Unidentified(_) => None,
        };
        let logical = logical_key(&event.key);
        let key_without = key_without_modifiers(&logical, physical, event.modifiers.shift);
        let text_all = text_with_all_modifiers(&logical, event.modifiers);
        let text = match state {
            ElementState::Pressed => key_text(&logical),
            ElementState::Released => key_text(&logical),
        };
        let location = location_of(code);
        let repeat = event.repeat && state == ElementState::Pressed;
        self.emit_modifiers(event.modifiers, code, Some(state));
        let key_event = KeyEvent::new(
            physical,
            logical,
            text,
            location,
            state,
            repeat,
            text_all,
            key_without,
        );
        self.emit_window_event(WindowEvent::KeyboardInput {
            device_id: DeviceId::dummy(),
            event: key_event,
            is_synthetic: false,
        });
    }

    pub(crate) fn handle_press_down(&self, event: &PressEvent) {
        if event.clicks == 0 {
            return;
        }
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, false);
        self.clear_pointer_drag();
        self.input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pressed_buttons
            .insert(MouseButton::Left);
        self.emit_window_event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        if self.cache().ime_allowed {
            self.send(crate::nsh::WindowControl::FocusIme);
        }
    }

    pub(crate) fn handle_context_menu(&self, event: &ContextMenuEvent) {
        if event.pointer_type.is_none() {
            return;
        }
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, false);
        self.input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pressed_buttons
            .insert(MouseButton::Right);
        self.emit_window_event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Right,
        });
        if self.cache().ime_allowed {
            self.send(crate::nsh::WindowControl::FocusIme);
        }
    }

    pub(crate) fn handle_mouse_up(&self, event: &MouseEvent) {
        let Some(button) = event.button else {
            return;
        };
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, false);
        let button = winit_mouse_button(button);
        self.apply_pointer_drag();
        if button == MouseButton::Left {
            self.clear_pointer_drag();
        }
        let was_pressed = self
            .input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pressed_buttons
            .remove(&button);
        if !was_pressed {
            self.emit_window_event(WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state: ElementState::Pressed,
                button,
            });
        }
        self.emit_window_event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button,
        });
    }

    pub(crate) fn handle_aux_click(&self, event: &AuxClickEvent) {
        let button = match event.button {
            NshAuxClickButton::Other(n) => MouseButton::Other(n as u16),
            _ => return,
        };
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, false);
        self.emit_window_event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button,
        });
        self.emit_window_event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button,
        });
    }

    pub(crate) fn handle_mouse_enter(&self, event: &MouseEvent) {
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, true);
        self.apply_pointer_drag();
    }

    pub(crate) fn handle_mouse_move(&self, event: &MouseEvent) {
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, true);
        self.apply_pointer_drag();
    }

    pub(crate) fn handle_mouse_leave(&self, _event: &MouseEvent) {
        let was_inside = {
            let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
            let was = input.cursor_inside;
            input.cursor_inside = false;
            was
        };
        if was_inside {
            self.emit_window_event(WindowEvent::CursorLeft {
                device_id: DeviceId::dummy(),
            });
        }
    }

    pub(crate) fn handle_wheel(&self, event: &WheelEvent) {
        self.emit_modifiers(event.modifiers, None, None);
        self.update_cursor(event.page_position, false);
        let scale = self.cache().scale_factor;
        let delta = match event.delta {
            #[cfg(windows)]
            WheelDelta::Lines(point) => windows_wheel_delta(point.x, point.y, wheel_lines_per_notch()),
            #[cfg(not(windows))]
            WheelDelta::Lines(point) => MouseScrollDelta::LineDelta(-point.x, -point.y),
            WheelDelta::Points(point) => MouseScrollDelta::PixelDelta(
                dpi::PhysicalPosition::new(
                    -f64::from(point.x.0) * scale,
                    -f64::from(point.y.0) * scale,
                ),
            ),
        };
        self.emit_window_event(WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase: TouchPhase::Moved,
        });
    }

    pub(crate) fn handle_pinch(&self, event: &PinchEvent) {
        let phase = match event.phase {
            PinchPhase::Start => TouchPhase::Started,
            PinchPhase::Move => TouchPhase::Moved,
            PinchPhase::End => TouchPhase::Ended,
            _ => TouchPhase::Moved,
        };
        self.emit_window_event(WindowEvent::PinchGesture {
            device_id: DeviceId::dummy(),
            delta: f64::from(event.delta.0),
            phase,
        });
    }

    pub(crate) fn handle_touch(&self, event: &TouchEvent) {
        let phase = touch_phase(event.phase);
        let scale = self.cache().scale_factor;
        for point in &event.points {
            if !point.changed || point.pointer_type != PointerType::Touch {
                continue;
            }
            self.emit_window_event(WindowEvent::Touch(Touch {
                device_id: DeviceId::dummy(),
                phase,
                location: dpi::PhysicalPosition::new(
                    f64::from(point.page.x.0) * scale,
                    f64::from(point.page.y.0) * scale,
                ),
                force: Some(Force::Normalized(f64::from(point.pressure.clamp(0.0, 1.0)))),
                id: u64::from(point.id),
            }));
        }
    }

    pub(crate) fn handle_file_drag_enter(&self, event: &FileDragEvent) {
        for uri in &event.uris {
            if let Some(path) = file_path(uri) {
                self.emit_window_event(WindowEvent::HoveredFile(path));
            }
        }
    }

    pub(crate) fn handle_file_drag_leave(&self) {
        self.emit_window_event(WindowEvent::HoveredFileCancelled);
    }

    pub(crate) fn handle_file_drop(&self, event: &FileDropEvent) {
        if let Some(position) = event.page_position {
            self.update_cursor(position, false);
        }
        for uri in &event.uris {
            if let Some(path) = file_path(uri) {
                self.emit_window_event(WindowEvent::DroppedFile(path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn windows_file_paths_are_absolute_native_paths() {
        let cases = [
            ("file:///C:/Users/me/notes.txt", r"C:\Users\me\notes.txt"),
            ("file:///c:/Users/Me/notes.txt", r"C:\Users\Me\notes.txt"),
            (
                "file://localhost/C:/Users/me/notes.txt",
                r"C:\Users\me\notes.txt",
            ),
            (
                "file://LOCALHOST/C%3A/Users/me/notes.txt",
                r"C:\Users\me\notes.txt",
            ),
            (
                "file:///C:/Users/%E4%B8%AD%E6%96%87%20dir/%E6%96%87%E4%BB%B6.txt",
                r"C:\Users\中文 dir\文件.txt",
            ),
            (
                "file:///C:/Users/中文 dir/文件.txt",
                r"C:\Users\中文 dir\文件.txt",
            ),
            (
                "file:///C:/Users/me/a%23b%25c%3Fd.txt",
                r"C:\Users\me\a#b%c?d.txt",
            ),
            (
                "file:///C:/Users/As%20df/folder/",
                r"C:\Users\As df\folder\",
            ),
            ("file:///C:/", r"C:\"),
            (
                "file:///D:/Program%20Files/Tool/%E6%B5%8B%E8%AF%95",
                r"D:\Program Files\Tool\测试",
            ),
            ("FILE:///C:/Users/me/notes.txt", r"C:\Users\me\notes.txt"),
        ];
        for (uri, expected) in cases {
            assert_eq!(
                windows_file_path(uri),
                Some(PathBuf::from(expected)),
                "{uri}"
            );
        }
    }

    #[test]
    fn invalid_or_remote_urls_are_rejected() {
        for uri in [
            "https://example.com/file",
            "http://localhost/file",
            "javascript:alert(1)",
            "ftp://example.com/archive.zip",
            "file://server/share/a.txt",
            "file://127.0.0.1/share/a.txt",
            "file://C:/Users/me/a.txt",
            "file://C%3A/Users/me/a.txt",
            "file://localhost",
            "file://",
            "file:/tmp/a.txt",
            "file:///missing-percent%2",
            "file:///missing-percent%zz",
            "file:///nul%00.txt",
            "file:///tmp/a.txt?query",
            "file:///tmp/a.txt#fragment",
        ] {
            assert!(file_path(uri).is_none(), "file_path accepted {uri}");
            assert!(
                windows_file_path(uri).is_none(),
                "windows_file_path accepted {uri}"
            );
        }
        for uri in [
            "file:///C:",
            "file:///relative",
            "file:///",
            "file:///C:/bad%FF",
            "file:////server/share",
        ] {
            assert!(
                windows_file_path(uri).is_none(),
                "windows_file_path accepted {uri}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_file_paths_keep_absolute_paths_and_decode_names() {
        use std::os::unix::ffi::OsStringExt;

        let cases = [
            ("file:///tmp/notes.txt", PathBuf::from("/tmp/notes.txt")),
            (
                "file://localhost/tmp/notes.txt",
                PathBuf::from("/tmp/notes.txt"),
            ),
            (
                "file:///tmp/%E4%B8%AD%E6%96%87%20dir/%E6%96%87%E4%BB%B6.txt",
                PathBuf::from("/tmp/中文 dir/文件.txt"),
            ),
            (
                "file:///tmp/a%23b%25c%3Fd.txt",
                PathBuf::from("/tmp/a#b%c?d.txt"),
            ),
            ("file:///tmp/folder/", PathBuf::from("/tmp/folder/")),
            ("file:///", PathBuf::from("/")),
        ];
        for (uri, expected) in cases {
            assert_eq!(file_path(uri), Some(expected), "{uri}");
        }
        assert_eq!(
            file_path("file:///tmp/%FF"),
            Some(PathBuf::from(std::ffi::OsString::from_vec(
                b"/tmp/\xff".to_vec()
            )))
        );
    }
}
