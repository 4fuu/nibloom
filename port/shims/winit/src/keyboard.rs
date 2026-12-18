//! Key codes, logical keys, and modifiers, matching winit 0.30.
//!
//! The variant names of [`KeyCode`] and [`NamedKey`] follow the W3C UI Events
//! specification as exposed by winit.
//!
//! W3C Software and Document Notice: Copyright © 2017 World Wide Web
//! Consortium, (Massachusetts Institute of Technology, European Research
//! Consortium for Informatics and Mathematics, Keio University, Beihang).
//! This work is distributed under the W3C® Software and Document License
//! (https://www.w3.org/Consortium/Legal/2015/copyright-software-and-document).
//! It includes material copied from or derived from the W3C UI Events
//! KeyboardEvent key and code values specifications.

use bitflags::bitflags;
pub use smol_str::SmolStr;

macro_rules! named_keys {
    ($($variant:ident),* $(,)?) => {
        /// A named logical key (the UI Events `KeyboardEvent.key` value).
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum NamedKey {
            $($variant,)*
        }

        impl NamedKey {
            /// The named key for a DOM `KeyboardEvent.key` value or a winit
            /// variant name.
            pub(crate) fn from_name(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($variant) => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

macro_rules! key_codes {
    ($($variant:ident),* $(,)?) => {
        /// A physical key code (the UI Events `KeyboardEvent.code` value).
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum KeyCode {
            $($variant,)*
        }

        impl KeyCode {
            /// The key code for a DOM `KeyboardEvent.code` string.
            pub(crate) fn from_dom_code(code: &str) -> Option<Self> {
                match code {
                    "MetaLeft" => Some(Self::SuperLeft),
                    "MetaRight" => Some(Self::SuperRight),
                    $(stringify!($variant) => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

key_codes!(
    Backquote, Backslash, BracketLeft, BracketRight, Comma, Digit0, Digit1, Digit2,
    Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Equal,
    IntlBackslash, IntlRo, IntlYen, KeyA, KeyB, KeyC, KeyD, KeyE,
    KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
    KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU,
    KeyV, KeyW, KeyX, KeyY, KeyZ, Minus, Period, Quote,
    Semicolon, Slash, AltLeft, AltRight, Backspace, CapsLock, ContextMenu, ControlLeft,
    ControlRight, Enter, SuperLeft, SuperRight, ShiftLeft, ShiftRight, Space, Tab,
    Convert, KanaMode, Lang1, Lang2, Lang3, Lang4, Lang5, NonConvert,
    Delete, End, Help, Home, Insert, PageDown, PageUp, ArrowDown,
    ArrowLeft, ArrowRight, ArrowUp, NumLock, Numpad0, Numpad1, Numpad2, Numpad3,
    Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, NumpadAdd, NumpadBackspace,
    NumpadClear, NumpadClearEntry, NumpadComma, NumpadDecimal, NumpadDivide, NumpadEnter, NumpadEqual, NumpadHash,
    NumpadMemoryAdd, NumpadMemoryClear, NumpadMemoryRecall, NumpadMemoryStore, NumpadMemorySubtract, NumpadMultiply, NumpadParenLeft, NumpadParenRight,
    NumpadStar, NumpadSubtract, Escape, Fn, FnLock, PrintScreen, ScrollLock, Pause,
    BrowserBack, BrowserFavorites, BrowserForward, BrowserHome, BrowserRefresh, BrowserSearch, BrowserStop, Eject,
    LaunchApp1, LaunchApp2, LaunchMail, MediaPlayPause, MediaSelect, MediaStop, MediaTrackNext, MediaTrackPrevious,
    Power, Sleep, AudioVolumeDown, AudioVolumeMute, AudioVolumeUp, WakeUp, Meta, Hyper,
    Turbo, Abort, Resume, Suspend, Again, Copy, Cut, Find,
    Open, Paste, Props, Select, Undo, Hiragana, Katakana, F1,
    F2, F3, F4, F5, F6, F7, F8, F9,
    F10, F11, F12, F13, F14, F15, F16, F17,
    F18, F19, F20, F21, F22, F23, F24, F25,
    F26, F27, F28, F29, F30, F31, F32, F33,
    F34, F35,
);

named_keys!(
    Alt, AltGraph, CapsLock, Control, Fn, FnLock, NumLock, ScrollLock,
    Shift, Symbol, SymbolLock, Meta, Hyper, Super, Enter, Tab,
    Space, ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home, PageDown,
    PageUp, Backspace, Clear, Copy, CrSel, Cut, Delete, EraseEof,
    ExSel, Insert, Paste, Redo, Undo, Accept, Again, Attn,
    Cancel, ContextMenu, Escape, Execute, Find, Help, Pause, Play,
    Props, Select, ZoomIn, ZoomOut, BrightnessDown, BrightnessUp, Eject, LogOff,
    Power, PowerOff, PrintScreen, Hibernate, Standby, WakeUp, AllCandidates, Alphanumeric,
    CodeInput, Compose, Convert, FinalMode, GroupFirst, GroupLast, GroupNext, GroupPrevious,
    ModeChange, NextCandidate, NonConvert, PreviousCandidate, Process, SingleCandidate, HangulMode, HanjaMode,
    JunjaMode, Eisu, Hankaku, Hiragana, HiraganaKatakana, KanaMode, KanjiMode, Katakana,
    Romaji, Zenkaku, ZenkakuHankaku, Soft1, Soft2, Soft3, Soft4, ChannelDown,
    ChannelUp, Close, MailForward, MailReply, MailSend, MediaClose, MediaFastForward, MediaPause,
    MediaPlay, MediaPlayPause, MediaRecord, MediaRewind, MediaStop, MediaTrackNext, MediaTrackPrevious, New,
    Open, Print, Save, SpellCheck, Key11, Key12, AudioBalanceLeft, AudioBalanceRight,
    AudioBassBoostDown, AudioBassBoostToggle, AudioBassBoostUp, AudioFaderFront, AudioFaderRear, AudioSurroundModeNext, AudioTrebleDown, AudioTrebleUp,
    AudioVolumeDown, AudioVolumeUp, AudioVolumeMute, MicrophoneToggle, MicrophoneVolumeDown, MicrophoneVolumeUp, MicrophoneVolumeMute, SpeechCorrectionList,
    SpeechInputToggle, LaunchApplication1, LaunchApplication2, LaunchCalendar, LaunchContacts, LaunchMail, LaunchMediaPlayer, LaunchMusicPlayer,
    LaunchPhone, LaunchScreenSaver, LaunchSpreadsheet, LaunchWebBrowser, LaunchWebCam, LaunchWordProcessor, BrowserBack, BrowserFavorites,
    BrowserForward, BrowserHome, BrowserRefresh, BrowserSearch, BrowserStop, AppSwitch, Call, Camera,
    CameraFocus, EndCall, GoBack, GoHome, HeadsetHook, LastNumberRedial, Notification, MannerMode,
    VoiceDial, TV, TV3DMode, TVAntennaCable, TVAudioDescription, TVAudioDescriptionMixDown, TVAudioDescriptionMixUp, TVContentsMenu,
    TVDataService, TVInput, TVInputComponent1, TVInputComponent2, TVInputComposite1, TVInputComposite2, TVInputHDMI1, TVInputHDMI2,
    TVInputHDMI3, TVInputHDMI4, TVInputVGA1, TVMediaContext, TVNetwork, TVNumberEntry, TVPower, TVRadioService,
    TVSatellite, TVSatelliteBS, TVSatelliteCS, TVSatelliteToggle, TVTerrestrialAnalog, TVTerrestrialDigital, TVTimer, AVRInput,
    AVRPower, ColorF0Red, ColorF1Green, ColorF2Yellow, ColorF3Blue, ColorF4Grey, ColorF5Brown, ClosedCaptionToggle,
    Dimmer, DisplaySwap, DVR, Exit, FavoriteClear0, FavoriteClear1, FavoriteClear2, FavoriteClear3,
    FavoriteRecall0, FavoriteRecall1, FavoriteRecall2, FavoriteRecall3, FavoriteStore0, FavoriteStore1, FavoriteStore2, FavoriteStore3,
    Guide, GuideNextDay, GuidePreviousDay, Info, InstantReplay, Link, ListProgram, LiveContent,
    Lock, MediaApps, MediaAudioTrack, MediaLast, MediaSkipBackward, MediaSkipForward, MediaStepBackward, MediaStepForward,
    MediaTopMenu, NavigateIn, NavigateNext, NavigateOut, NavigatePrevious, NextFavoriteChannel, NextUserProfile, OnDemand,
    Pairing, PinPDown, PinPMove, PinPToggle, PinPUp, PlaySpeedDown, PlaySpeedReset, PlaySpeedUp,
    RandomToggle, RcLowBattery, RecordSpeedNext, RfBypass, ScanChannelsToggle, ScreenModeNext, Settings, SplitScreenToggle,
    STBInput, STBPower, Subtitle, Teletext, VideoModeNext, Wink, ZoomToggle, F1,
    F2, F3, F4, F5, F6, F7, F8, F9,
    F10, F11, F12, F13, F14, F15, F16, F17,
    F18, F19, F20, F21, F22, F23, F24, F25,
    F26, F27, F28, F29, F30, F31, F32, F33,
    F34, F35,
);

/// Contains the platform-native physical key identifier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NativeKeyCode {
    Unidentified,
    Android(u32),
    MacOS(u16),
    Windows(u16),
    Xkb(u32),
}

impl std::fmt::Debug for NativeKeyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unidentified => f.debug_tuple("Unidentified").finish(),
            Self::Android(code) => f.debug_tuple("Android").field(code).finish(),
            Self::MacOS(code) => f.debug_tuple("MacOS").field(code).finish(),
            Self::Windows(code) => f.debug_tuple("Windows").field(code).finish(),
            Self::Xkb(code) => f.debug_tuple("Xkb").field(code).finish(),
        }
    }
}

/// Contains the platform-native logical key identifier.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NativeKey {
    Unidentified,
    Android(u32),
    MacOS(u16),
    Windows(u16),
    Xkb(u32),
    Web(SmolStr),
}

impl std::fmt::Debug for NativeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unidentified => f.debug_tuple("Unidentified").finish(),
            Self::Android(code) => f.debug_tuple("Android").field(code).finish(),
            Self::MacOS(code) => f.debug_tuple("MacOS").field(code).finish(),
            Self::Windows(code) => f.debug_tuple("Windows").field(code).finish(),
            Self::Xkb(code) => f.debug_tuple("Xkb").field(code).finish(),
            Self::Web(code) => f.debug_tuple("Web").field(code).finish(),
        }
    }
}

impl From<NativeKeyCode> for NativeKey {
    fn from(code: NativeKeyCode) -> Self {
        match code {
            NativeKeyCode::Unidentified => Self::Unidentified,
            NativeKeyCode::Android(x) => Self::Android(x),
            NativeKeyCode::MacOS(x) => Self::MacOS(x),
            NativeKeyCode::Windows(x) => Self::Windows(x),
            NativeKeyCode::Xkb(x) => Self::Xkb(x),
        }
    }
}

impl PartialEq<NativeKey> for NativeKeyCode {
    fn eq(&self, rhs: &NativeKey) -> bool {
        NativeKey::from(*self) == *rhs
    }
}

impl PartialEq<NativeKeyCode> for NativeKey {
    fn eq(&self, rhs: &NativeKeyCode) -> bool {
        rhs == self
    }
}

/// A physical key: a known code or an unidentified native one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PhysicalKey {
    Code(KeyCode),
    Unidentified(NativeKeyCode),
}

impl From<KeyCode> for PhysicalKey {
    fn from(code: KeyCode) -> Self {
        Self::Code(code)
    }
}

impl From<NativeKeyCode> for PhysicalKey {
    fn from(code: NativeKeyCode) -> Self {
        Self::Unidentified(code)
    }
}

impl PartialEq<KeyCode> for PhysicalKey {
    fn eq(&self, rhs: &KeyCode) -> bool {
        matches!(self, Self::Code(code) if code == rhs)
    }
}

impl PartialEq<PhysicalKey> for KeyCode {
    fn eq(&self, rhs: &PhysicalKey) -> bool {
        rhs == self
    }
}

impl PartialEq<NativeKeyCode> for PhysicalKey {
    fn eq(&self, rhs: &NativeKeyCode) -> bool {
        matches!(self, Self::Unidentified(code) if code == rhs)
    }
}

impl PartialEq<PhysicalKey> for NativeKeyCode {
    fn eq(&self, rhs: &PhysicalKey) -> bool {
        rhs == self
    }
}

/// A logical key, with its string type parameter.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key<Str = SmolStr> {
    Named(NamedKey),
    Character(Str),
    Unidentified(NativeKey),
    Dead(Option<char>),
}

impl From<NamedKey> for Key {
    fn from(key: NamedKey) -> Self {
        Self::Named(key)
    }
}

impl From<NativeKey> for Key {
    fn from(key: NativeKey) -> Self {
        Self::Unidentified(key)
    }
}

impl<Str> PartialEq<NamedKey> for Key<Str> {
    fn eq(&self, rhs: &NamedKey) -> bool {
        matches!(self, Self::Named(key) if key == rhs)
    }
}

impl<Str: PartialEq<str>> PartialEq<str> for Key<Str> {
    fn eq(&self, rhs: &str) -> bool {
        matches!(self, Self::Character(s) if s == rhs)
    }
}

impl<Str: PartialEq<str>> PartialEq<&str> for Key<Str> {
    fn eq(&self, rhs: &&str) -> bool {
        self == *rhs
    }
}

impl<Str> PartialEq<NativeKey> for Key<Str> {
    fn eq(&self, rhs: &NativeKey) -> bool {
        matches!(self, Self::Unidentified(key) if key == rhs)
    }
}

impl<Str> PartialEq<Key<Str>> for NativeKey {
    fn eq(&self, rhs: &Key<Str>) -> bool {
        rhs == self
    }
}

impl Key<SmolStr> {
    /// Borrow the character as a `&str`, matching winit's convenience method.
    pub fn as_ref(&self) -> Key<&str> {
        match self {
            Self::Named(key) => Key::Named(*key),
            Self::Character(text) => Key::Character(text.as_str()),
            Self::Unidentified(key) => Key::Unidentified(key.clone()),
            Self::Dead(ch) => Key::Dead(*ch),
        }
    }
}

impl NamedKey {
    /// Convert an action to its approximate textual equivalent.
    pub fn to_text(&self) -> Option<&str> {
        match self {
            Self::Enter => Some("\r"),
            Self::Backspace => Some("\x08"),
            Self::Tab => Some("\t"),
            Self::Space => Some(" "),
            Self::Escape => Some("\x1b"),
            _ => None,
        }
    }

    /// The named key for a DOM `KeyboardEvent.key` value or a winit variant
    /// name.
    pub(crate) fn from_dom_value(value: &str) -> Option<Self> {
        match value {
            " " => Some(Self::Space),
            "Meta" => Some(Self::Super),
            "OS" => Some(Self::Super),
            "Esc" => Some(Self::Escape),
            "Del" => Some(Self::Delete),
            "[Enter]" => Some(Self::Enter),
            _ => Self::from_name(value),
        }
    }
}

impl Key {
    /// Convert a key to its approximate textual equivalent.
    pub fn to_text(&self) -> Option<&str> {
        match self {
            Self::Named(key) => key.to_text(),
            Self::Character(text) => Some(text.as_str()),
            _ => None,
        }
    }
}

/// The location of a key on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyLocation {
    Standard,
    Left,
    Right,
    Numpad,
}

bitflags! {
    /// The state of the keyboard modifiers.
    #[derive(Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct ModifiersState: u32 {
        const SHIFT = 0b100;
        const CONTROL = 0b100 << 3;
        const ALT = 0b100 << 6;
        const SUPER = 0b100 << 9;
    }
}

impl ModifiersState {
    pub fn shift_key(&self) -> bool {
        self.intersects(Self::SHIFT)
    }

    pub fn control_key(&self) -> bool {
        self.intersects(Self::CONTROL)
    }

    pub fn alt_key(&self) -> bool {
        self.intersects(Self::ALT)
    }

    pub fn super_key(&self) -> bool {
        self.intersects(Self::SUPER)
    }
}

/// The state of a particular modifier key.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifiersKeyState {
    Pressed,
    #[default]
    Unknown,
}

bitflags! {
    /// Which side of each modifier key is held.
    #[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub(crate) struct ModifiersKeys: u8 {
        const LSHIFT = 0b0000_0001;
        const RSHIFT = 0b0000_0010;
        const LCONTROL = 0b0000_0100;
        const RCONTROL = 0b0000_1000;
        const LALT = 0b0001_0000;
        const RALT = 0b0010_0000;
        const LSUPER = 0b0100_0000;
        const RSUPER = 0b1000_0000;
    }
}
