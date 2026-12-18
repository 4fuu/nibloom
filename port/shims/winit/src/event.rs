//! Event types matching winit 0.30.

use std::path::PathBuf;
use std::sync::{Mutex, Weak};
use std::time::Instant;

use crate::dpi::{PhysicalPosition, PhysicalSize};
use crate::error::ExternalError;
use crate::event_loop::AsyncRequestSerial;
use crate::keyboard::{
    Key, KeyLocation, ModifiersKeyState, ModifiersKeys, ModifiersState, PhysicalKey, SmolStr,
};
use crate::window::{ActivationToken, Theme, WindowId};

/// A generic event, mirroring winit's `Event`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event<T: 'static> {
    NewEvents(StartCause),
    WindowEvent { window_id: WindowId, event: WindowEvent },
    DeviceEvent { device_id: DeviceId, event: DeviceEvent },
    UserEvent(T),
    Suspended,
    Resumed,
    AboutToWait,
    LoopExiting,
    MemoryWarning,
}

impl<T> Event<T> {
    pub fn map_nonuser_event<U>(self) -> Result<Event<U>, Event<T>> {
        use self::Event::*;
        match self {
            UserEvent(_) => Err(self),
            WindowEvent { window_id, event } => Ok(WindowEvent { window_id, event }),
            DeviceEvent { device_id, event } => Ok(DeviceEvent { device_id, event }),
            NewEvents(cause) => Ok(NewEvents(cause)),
            AboutToWait => Ok(AboutToWait),
            LoopExiting => Ok(LoopExiting),
            Suspended => Ok(Suspended),
            Resumed => Ok(Resumed),
            MemoryWarning => Ok(MemoryWarning),
        }
    }
}

/// Describes why a new batch of events is being delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartCause {
    ResumeTimeReached { start: Instant, requested_resume: Instant },
    WaitCancelled { start: Instant, requested_resume: Option<Instant> },
    Poll,
    Init,
}

/// An event from a window.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowEvent {
    ActivationTokenDone { serial: AsyncRequestSerial, token: ActivationToken },
    Resized(PhysicalSize<u32>),
    Moved(PhysicalPosition<i32>),
    CloseRequested,
    Destroyed,
    DroppedFile(PathBuf),
    HoveredFile(PathBuf),
    HoveredFileCancelled,
    Focused(bool),
    KeyboardInput { device_id: DeviceId, event: KeyEvent, is_synthetic: bool },
    ModifiersChanged(Modifiers),
    Ime(Ime),
    CursorMoved { device_id: DeviceId, position: PhysicalPosition<f64> },
    CursorEntered { device_id: DeviceId },
    CursorLeft { device_id: DeviceId },
    MouseWheel { device_id: DeviceId, delta: MouseScrollDelta, phase: TouchPhase },
    MouseInput { device_id: DeviceId, state: ElementState, button: MouseButton },
    PinchGesture { device_id: DeviceId, delta: f64, phase: TouchPhase },
    PanGesture { device_id: DeviceId, delta: PhysicalPosition<f32>, phase: TouchPhase },
    DoubleTapGesture { device_id: DeviceId },
    RotationGesture { device_id: DeviceId, delta: f32, phase: TouchPhase },
    TouchpadPressure { device_id: DeviceId, pressure: f32, stage: i64 },
    AxisMotion { device_id: DeviceId, axis: AxisId, value: f64 },
    Touch(Touch),
    ScaleFactorChanged { scale_factor: f64, inner_size_writer: InnerSizeWriter },
    ThemeChanged(Theme),
    Occluded(bool),
    RedrawRequested,
}

/// Identifier of an input device.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub(crate) u64);

impl DeviceId {
    pub const fn dummy() -> Self {
        Self(0)
    }
}

/// Raw hardware events not associated with a window.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceEvent {
    Added,
    Removed,
    MouseMotion { delta: (f64, f64) },
    MouseWheel { delta: MouseScrollDelta },
    Motion { axis: AxisId, value: f64 },
    Button { button: ButtonId, state: ElementState },
    Key(RawKeyEvent),
}

/// A keyboard event as a raw device event.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct RawKeyEvent {
    pub physical_key: PhysicalKey,
    pub state: ElementState,
}

/// Platform-specific data attached to every [`KeyEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct KeyEventExtra {
    pub(crate) text_with_all_modifiers: Option<SmolStr>,
    pub(crate) key_without_modifiers: Key,
}

/// A keyboard input event targeting a window.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct KeyEvent {
    pub physical_key: PhysicalKey,
    pub logical_key: Key,
    pub text: Option<SmolStr>,
    pub location: KeyLocation,
    pub state: ElementState,
    pub repeat: bool,
    pub(crate) platform_specific: KeyEventExtra,
}

impl KeyEvent {
    pub(crate) fn new(
        physical_key: PhysicalKey,
        logical_key: Key,
        text: Option<SmolStr>,
        location: KeyLocation,
        state: ElementState,
        repeat: bool,
        text_with_all_modifiers: Option<SmolStr>,
        key_without_modifiers: Key,
    ) -> Self {
        Self {
            physical_key,
            logical_key,
            text,
            location,
            state,
            repeat,
            platform_specific: KeyEventExtra { text_with_all_modifiers, key_without_modifiers },
        }
    }
}

/// The current keyboard modifiers and which side modifiers are held.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers {
    pub(crate) state: ModifiersState,
    pub(crate) pressed_mods: ModifiersKeys,
}

impl Modifiers {
    pub(crate) fn new(state: ModifiersState, pressed_mods: ModifiersKeys) -> Self {
        Self { state, pressed_mods }
    }

    pub fn state(&self) -> ModifiersState {
        self.state
    }

    pub fn lshift_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::LSHIFT)
    }

    pub fn rshift_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::RSHIFT)
    }

    pub fn lalt_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::LALT)
    }

    pub fn ralt_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::RALT)
    }

    pub fn lcontrol_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::LCONTROL)
    }

    pub fn rcontrol_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::RCONTROL)
    }

    pub fn lsuper_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::LSUPER)
    }

    pub fn rsuper_state(&self) -> ModifiersKeyState {
        self.mod_state(ModifiersKeys::RSUPER)
    }

    fn mod_state(&self, modifier: ModifiersKeys) -> ModifiersKeyState {
        if self.pressed_mods.contains(modifier) {
            ModifiersKeyState::Pressed
        } else {
            ModifiersKeyState::Unknown
        }
    }
}

impl From<ModifiersState> for Modifiers {
    fn from(state: ModifiersState) -> Self {
        Self { state, pressed_mods: ModifiersKeys::empty() }
    }
}

/// Input method events (also called composition events).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ime {
    Enabled,
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    Disabled,
}

/// The phase of a touch or gesture.
#[derive(Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub enum TouchPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// A touch event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub device_id: DeviceId,
    pub phase: TouchPhase,
    pub location: PhysicalPosition<f64>,
    pub force: Option<Force>,
    pub id: u64,
}

/// The force of a touch event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Force {
    Calibrated { force: f64, max_possible_force: f64, altitude_angle: Option<f64> },
    Normalized(f64),
}

impl Force {
    pub fn normalized(&self) -> f64 {
        match self {
            Self::Calibrated { force, max_possible_force, altitude_angle } => {
                let force = match altitude_angle {
                    Some(angle) => force / angle.sin(),
                    None => *force,
                };
                force / max_possible_force
            }
            Self::Normalized(force) => *force,
        }
    }
}

pub type AxisId = u32;
pub type ButtonId = u32;

/// The state of a key or button.
#[derive(Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub enum ElementState {
    Pressed,
    Released,
}

impl ElementState {
    pub fn is_pressed(self) -> bool {
        self == Self::Pressed
    }
}

/// A mouse button.
#[derive(Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Mouse wheel or touchpad scroll delta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MouseScrollDelta {
    LineDelta(f32, f32),
    PixelDelta(PhysicalPosition<f64>),
}

/// Handle to synchronously change the inner size during a scale-factor change.
#[derive(Debug, Clone)]
pub struct InnerSizeWriter {
    pub(crate) new_inner_size: Weak<Mutex<PhysicalSize<u32>>>,
}

impl InnerSizeWriter {
    pub(crate) fn new(new_inner_size: Weak<Mutex<PhysicalSize<u32>>>) -> Self {
        Self { new_inner_size }
    }

    pub fn request_inner_size(&mut self, new_inner_size: PhysicalSize<u32>) -> Result<(), ExternalError> {
        if let Some(inner) = self.new_inner_size.upgrade() {
            *inner.lock().unwrap() = new_inner_size;
            Ok(())
        } else {
            Err(ExternalError::Ignored)
        }
    }
}

impl PartialEq for InnerSizeWriter {
    fn eq(&self, other: &Self) -> bool {
        self.new_inner_size.as_ptr() == other.new_inner_size.as_ptr()
    }
}
