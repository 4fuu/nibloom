//! Additional methods for `KeyEvent` which cannot be implemented on every
//! platform.

use crate::event::KeyEvent;
use crate::keyboard::Key;

pub trait KeyEventExtModifierSupplement {
    /// Identical to `KeyEvent::text` but affected by Ctrl as well.
    fn text_with_all_modifiers(&self) -> Option<&str>;

    /// The key ignoring all modifiers (not `Dead`).
    fn key_without_modifiers(&self) -> Key;
}

impl KeyEventExtModifierSupplement for KeyEvent {
    fn text_with_all_modifiers(&self) -> Option<&str> {
        self.platform_specific.text_with_all_modifiers.as_deref()
    }

    fn key_without_modifiers(&self) -> Key {
        self.platform_specific.key_without_modifiers.clone()
    }
}
