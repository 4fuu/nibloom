//! Route B: Winc's `winc-pty` helper owns the pseudo-terminal and the
//! emulator. This module drives the helper with `winc_pty::client::Client`
//! and exposes what it computes through NSH's `TerminalEmulator` trait.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use nsh_base::{
    TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalLine,
    TerminalModes, TerminalRun, TerminalSize, TerminalStyle,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use winc_pty::client::{Client, Poll};
use winc_pty::input::{self, Key, Mods};
use winc_pty::protocol::{
    Attrs, Block, Color, Event, Frame, FromHelper, Line, MAGIC, Modes, Size, StartFailure, Style,
    ToHelper, Underline, VERSION,
};

/// Where the `winc-pty` helper is found: `WINC_PTY`, beside the running
/// executable, in the packaged app's assets, or a development build under
/// this crate's `target/`.
pub fn helper_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WINC_PTY") {
        let path = PathBuf::from(path);
        return (!path.as_os_str().is_empty()).then_some(path);
    }
    let name = format!("winc-pty{}", std::env::consts::EXE_SUFFIX);
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        if let Some(found) = usable_helper(dir.join(&name)) {
            return Some(found);
        }
        let linux_asset = dir.join("nsh/assets/@terminal-native").join(&name);
        if let Some(found) = usable_helper(linux_asset) {
            return Some(found);
        }
        if let Some(contents) = dir.parent() {
            let macos_asset = contents
                .join("Resources/nsh/assets/@terminal-native")
                .join(&name);
            if let Some(found) = usable_helper(macos_asset) {
                return Some(found);
            }
        }
    }
    #[cfg(debug_assertions)]
    {
        for candidate in [
            Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(&name),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(&name),
        ] {
            if let Some(found) = usable_helper(candidate) {
                return Some(found);
            }
        }
    }
    None
}

/// A helper file must be executable; a packaged asset that lost its executable
/// bit is copied to the app's cache directory with `0755`.
fn usable_helper(path: PathBuf) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata(&path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0) {
            return Some(path);
        }
        let dir = nsh_core::cache_dir()
            .or_else(nsh_core::data_dir)
            .unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&dir).ok()?;
        let target = dir.join(format!("winc-pty-{}", std::process::id()));
        if !target.is_file() {
            let bytes = std::fs::read(&path).ok()?;
            std::fs::write(&target, bytes).ok()?;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).ok()?;
        }
        Some(target)
    }
    #[cfg(not(unix))]
    {
        Some(path)
    }
}

/// How the helper starts the shell.
#[derive(Debug, Clone)]
pub struct WincConfig {
    /// Program, or `None` for the user's shell.
    pub program: Option<Vec<u8>>,
    /// Arguments.
    pub args: Vec<Vec<u8>>,
    /// Start as a login shell.
    pub login: bool,
    /// Starting directory.
    pub cwd: Vec<u8>,
    /// Environment variables.
    pub env: Vec<(Vec<u8>, Vec<u8>)>,
    /// Scrollback limit in lines.
    pub scrollback: u32,
    /// Shell integration script directory, if any.
    pub integration: Option<Vec<u8>>,
    /// File in which the helper records the recent output, if any.
    pub record: Option<Vec<u8>>,
}

impl WincConfig {
    /// The shell from `$SHELL` (else the login shell, else `/bin/sh`),
    /// inheriting this process's environment.
    pub fn shell(scrollback: u32) -> Self {
        let env = std::env::vars_os()
            .map(|(key, value)| (os_bytes(key), os_bytes(value)))
            .collect();
        let cwd = std::env::current_dir()
            .map(|dir| os_bytes(dir.into_os_string()))
            .unwrap_or_default();
        Self {
            program: None,
            args: Vec::new(),
            login: false,
            cwd,
            env,
            scrollback,
            integration: None,
            record: None,
        }
    }
}

/// What the Winc helper has reported that the NSH view does not draw, kept
/// so the spike can show which Winc features the helper still provides.
#[derive(Debug, Clone, Default)]
pub struct FeatureReport {
    /// Number of command blocks in the latest `Blocks` message.
    pub blocks: usize,
    /// The last block's command line, if any.
    pub last_block_text: Option<String>,
    /// The last block's exit code, once it finished.
    pub last_block_exit: Option<i32>,
    /// The foreground process name.
    pub process: String,
    /// Number of OSC 7501 program-status events.
    pub status_events: usize,
    /// The last reported status (debug form).
    pub last_status: Option<String>,
    /// Number of OSC 8 link events.
    pub links: usize,
    /// The last link URI.
    pub last_link: Option<String>,
    /// Number of screen frames received.
    pub frames: usize,
    /// Number of Kitty graphics events.
    pub images: usize,
    /// Number of OSC 52 clipboard events.
    pub clipboard: usize,
    /// Number of notification events.
    pub notifications: usize,
    /// Number of OSC 7 directory reports.
    pub cwd_reports: usize,
    /// Exit code, once the shell exited.
    pub exit: Option<i32>,
}

/// The outcome of draining helper messages once.
#[derive(Debug, Default)]
pub struct PumpOutcome {
    /// Something the terminal view must redraw.
    pub dirty: bool,
    /// The shell exited with this code.
    pub exit: Option<i32>,
    /// A failure to show.
    pub error: Option<String>,
    /// The helper connection closed.
    pub closed: bool,
}

struct WincState {
    cols: u16,
    rows: u16,
    screen: Vec<Line>,
    primary: Option<Vec<Line>>,
    alt_screen: bool,
    history: BTreeMap<u64, Line>,
    history_range: (u64, u64),
    cursor: Option<TerminalCursor>,
    cursor_pos: TerminalCursor,
    modes: TerminalModes,
    winc_modes: Modes,
    keyboard: u8,
    events: Vec<TerminalEmulatorEvent>,
    exit: Option<i32>,
    blocks: Vec<Block>,
    frames: usize,
    process: String,
    status: Option<String>,
    status_events: usize,
    links: usize,
    last_link: Option<String>,
    images: usize,
    clipboard: usize,
    notifications: usize,
    cwd_reports: usize,
    error: Option<String>,
}

impl WincState {
    fn new() -> Self {
        Self {
            cols: 80,
            rows: 24,
            screen: vec![Line::default(); 24],
            primary: None,
            alt_screen: false,
            history: BTreeMap::new(),
            history_range: (0, 0),
            cursor: Some(TerminalCursor::default()),
            cursor_pos: TerminalCursor::default(),
            modes: TerminalModes::default(),
            winc_modes: Modes::default(),
            keyboard: 0,
            events: Vec::new(),
            exit: None,
            blocks: Vec::new(),
            frames: 0,
            process: String::new(),
            status: None,
            status_events: 0,
            links: 0,
            last_link: None,
            images: 0,
            clipboard: 0,
            notifications: 0,
            cwd_reports: 0,
            error: None,
        }
    }

    fn history_len(&self) -> usize {
        self.history_range
            .1
            .saturating_sub(self.history_range.0) as usize
    }

    fn line_count(&self) -> usize {
        self.history_len() + self.screen.len()
    }

    fn terminal_line(&self, index: usize) -> TerminalLine {
        let history_len = self.history_len();
        if index < history_len {
            let absolute = self.history_range.0 + index as u64;
            self.history
                .get(&absolute)
                .map(convert_line)
                .unwrap_or_default()
        } else {
            self.screen
                .get(index - history_len)
                .map(convert_line)
                .unwrap_or_default()
        }
    }
}

/// A live connection to the Winc helper for one terminal tab.
pub struct WincSession {
    tab: u16,
    client: Rc<Client>,
    state: RefCell<WincState>,
    size: Cell<Size>,
    requested_id: Cell<Option<u32>>,
    next_request: Cell<u32>,
    spawned: Cell<bool>,
    closed: Cell<bool>,
    pending_input: RefCell<Vec<u8>>,
}

impl WincSession {
    /// Starts the helper at `helper`, spawns the shell tab, and returns the
    /// session and the wake receiver its read thread signals.
    pub fn start(
        helper: &Path,
        config: WincConfig,
    ) -> Result<(Rc<Self>, UnboundedReceiver<()>), String> {
        let (wake_tx, wake_rx) = unbounded_channel::<()>();
        let wake = move || {
            let _ = wake_tx.send(());
        };
        let client = Client::start(helper, wake)
            .map_err(|error| format!("start {}: {error}", helper.display()))?;
        let size = Size {
            cols: 80,
            rows: 24,
            width: 0,
            height: 0,
        };
        let session = Rc::new(Self {
            tab: 0,
            client: Rc::new(client),
            state: RefCell::new(WincState::new()),
            size: Cell::new(size),
            requested_id: Cell::new(None),
            next_request: Cell::new(0),
            spawned: Cell::new(false),
            closed: Cell::new(false),
            pending_input: RefCell::new(Vec::new()),
        });
        session.client.send(&ToHelper::Spawn {
            tab: session.tab,
            program: config.program,
            args: config.args,
            login: config.login,
            cwd: config.cwd,
            env: config.env,
            scrollback: config.scrollback,
            size,
            integration: config.integration,
            banner: Vec::new(),
            replay: Vec::new(),
            record: config.record,
        });
        session.spawned.set(true);
        Ok((session, wake_rx))
    }

    /// Drains everything the helper sent and requests any missing history.
    pub fn pump(&self) -> PumpOutcome {
        let mut outcome = PumpOutcome::default();
        if self.closed.get() {
            return outcome;
        }
        loop {
            match self.client.poll() {
                Poll::Message(message) => {
                    let step = self.handle(message);
                    outcome.dirty |= step.dirty;
                    if step.exit.is_some() {
                        outcome.exit = step.exit;
                    }
                    if step.error.is_some() {
                        outcome.error = step.error;
                    }
                }
                Poll::Empty => break,
                Poll::Closed => {
                    outcome.closed = true;
                    if let Some(error) = self.state.borrow_mut().error.take() {
                        outcome.error = Some(error);
                    } else if self.state.borrow().exit.is_none() {
                        outcome.error = Some("the terminal helper exited".into());
                    }
                    break;
                }
            }
        }
        self.sync_history();
        if self.state.borrow().error.is_some() {
            outcome.error = self.state.borrow_mut().error.take();
        }
        outcome
    }

    fn handle(&self, message: FromHelper) -> PumpOutcome {
        let mut step = PumpOutcome::default();
        match message {
            FromHelper::Hello { magic, version, .. } => {
                if magic != MAGIC || version != VERSION {
                    self.state.borrow_mut().error = Some(format!(
                        "winc-pty protocol mismatch (got {magic:?} v{version}, need {MAGIC:?} v{VERSION})"
                    ));
                    step.error = self.state.borrow().error.clone();
                }
            }
            FromHelper::Frame { tab, frame } if tab == self.tab => {
                let full = frame.full;
                {
                    let mut state = self.state.borrow_mut();
                    state.frames += 1;
                    apply_frame(&mut state, frame);
                }
                if full {
                    self.requested_id.set(None);
                }
                self.client.send(&ToHelper::Credit { tab: self.tab });
                step.dirty = true;
            }
            FromHelper::History {
                tab,
                id,
                start,
                lines,
                more,
            } if tab == self.tab => {
                if self.requested_id.get() == Some(id) {
                    let mut state = self.state.borrow_mut();
                    for (offset, line) in lines.into_iter().enumerate() {
                        state.history.insert(start + offset as u64, line);
                    }
                    if !more {
                        self.requested_id.set(None);
                    }
                    step.dirty = true;
                }
            }
            FromHelper::Event { tab, event } if tab == self.tab => {
                let dirty = apply_event(&mut self.state.borrow_mut(), event);
                step.dirty = dirty;
            }
            FromHelper::Blocks { tab, blocks, .. } if tab == self.tab => {
                let mut state = self.state.borrow_mut();
                state.blocks = blocks;
            }
            FromHelper::Process { tab, name } if tab == self.tab => {
                self.state.borrow_mut().process = name;
            }
            FromHelper::Exited { tab, code } if tab == self.tab => {
                let mut state = self.state.borrow_mut();
                let first = state.exit.is_none();
                state.exit = Some(code);
                if first {
                    step.exit = Some(code);
                }
                step.dirty = true;
            }
            FromHelper::Disconnected { tab } if tab == self.tab => {
                let mut state = self.state.borrow_mut();
                state.error = Some("the pseudo-terminal disconnected".into());
                step.error = state.error.clone();
            }
            FromHelper::Failed {
                tab,
                reason,
                program,
                error,
            } if tab == self.tab => {
                let message = match reason {
                    StartFailure::NotFound => format!("program not found: {program}"),
                    StartFailure::Refused => format!("could not start {program}: {error}"),
                };
                let mut state = self.state.borrow_mut();
                state.error = Some(message);
                step.error = state.error.clone();
            }
            _ => {}
        }
        step
    }

    fn sync_history(&self) {
        if self.closed.get() || self.requested_id.get().is_some() {
            return;
        }
        let missing = {
            let mut state = self.state.borrow_mut();
            let (start, end) = state.history_range;
            state
                .history
                .retain(|&line, _| line >= start && line < end);
            if start >= end || state.history.len() as u64 >= end - start {
                return;
            }
            if state.history.is_empty() {
                Some((start, end))
            } else {
                let mut cursor = start;
                let mut need = None;
                for &line in state.history.keys() {
                    if line > cursor {
                        need = Some((cursor, line));
                        break;
                    }
                    cursor = line + 1;
                }
                if need.is_none() && cursor < end {
                    need = Some((cursor, end));
                }
                need
            }
        };
        if let Some((start, end)) = missing {
            let id = self.next_request.get().wrapping_add(1).max(1);
            self.next_request.set(id);
            self.requested_id.set(Some(id));
            self.client.send(&ToHelper::History {
                tab: self.tab,
                id,
                start,
                end,
            });
        }
    }

    /// Writes user input bytes as if typed into the helper's terminal.
    pub fn write(&self, bytes: &[u8]) {
        if self.closed.get() || bytes.is_empty() {
            return;
        }
        if !self.spawned.get() {
            self.pending_input.borrow_mut().extend_from_slice(bytes);
            return;
        }
        self.client.send(&ToHelper::Input {
            tab: self.tab,
            bytes: bytes.to_vec(),
            rest: 0,
        });
    }

    /// Encodes a string received from NSH's `onData` through Winc's input
    /// encoder. NSH has already encoded keys and pastes; `Key::Text` passes
    /// those bytes through unchanged.
    pub fn encode_input(&self, data: &str) -> Vec<u8> {
        let (modes, keyboard) = {
            let state = self.state.borrow();
            (state.winc_modes, state.keyboard)
        };
        let mut out = Vec::new();
        input::encode(
            Key::Text(data),
            Mods::default(),
            modes,
            keyboard,
            &mut out,
        );
        out
    }

    /// Tells the helper the terminal's new size.
    pub fn resize(&self, cols: u16, rows: u16) {
        if self.closed.get() {
            return;
        }
        let cols = cols.max(1);
        let rows = rows.max(1);
        let size = Size {
            cols,
            rows,
            width: 0,
            height: 0,
        };
        self.size.set(size);
        {
            let mut state = self.state.borrow_mut();
            if state.cols != cols || state.rows != rows {
                state.cols = cols;
                state.rows = rows;
                state.screen.resize(rows as usize, Line::default());
            }
        }
        if self.spawned.get() {
            self.client.send(&ToHelper::Resize { tab: self.tab, size });
        }
    }

    /// Asks the helper to write the recent output to its recording file.
    pub fn save_record(&self) {
        if !self.closed.get() {
            self.client.send(&ToHelper::Record {
                tab: self.tab,
                save: true,
            });
        }
    }

    /// Hangs up the tab and asks the helper to exit.
    pub fn shutdown(&self) {
        if self.closed.replace(true) {
            return;
        }
        self.client.send(&ToHelper::Close { tab: self.tab });
    }

    /// The view has to read the same state the pump updates.
    pub fn terminal_state(&self) -> WincView<'_> {
        WincView { session: self }
    }

    /// Drains the Title and Bell events for NSH's `Terminal`.
    pub fn take_events(&self) -> Vec<TerminalEmulatorEvent> {
        std::mem::take(&mut self.state.borrow_mut().events)
    }

    /// What Winc's helper computed that the NSH view does not render.
    pub fn features(&self) -> FeatureReport {
        let state = self.state.borrow();
        FeatureReport {
            blocks: state.blocks.len(),
            last_block_text: state
                .blocks
                .iter()
                .rev()
                .map(|block| block.text.clone())
                .find(|text| !text.is_empty()),
            last_block_exit: state.blocks.iter().rev().find_map(|block| block.exit),
            process: state.process.clone(),
            status_events: state.status_events,
            last_status: state.status.clone(),
            links: state.links,
            last_link: state.last_link.clone(),
            frames: state.frames,
            images: state.images,
            clipboard: state.clipboard,
            notifications: state.notifications,
            cwd_reports: state.cwd_reports,
            exit: state.exit,
        }
    }

    /// The screen text, one line per row, for tests.
    pub fn screen_text(&self) -> String {
        let state = self.state.borrow();
        state
            .screen
            .iter()
            .map(|line| line.trimmed())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The cursor position `(row, col)`, for tests.
    pub fn cursor_position(&self) -> (u16, u16) {
        let state = self.state.borrow();
        (state.cursor_pos.row, state.cursor_pos.col)
    }

    /// Number of lines (scrollback and screen), for tests.
    pub fn line_count(&self) -> usize {
        self.state.borrow().line_count()
    }

    /// Line `index` as plain text, for tests.
    pub fn line_text(&self, index: usize) -> String {
        self.state.borrow().terminal_line(index).text()
    }
}

impl Drop for WincSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A borrow-scoped view of the session's state for tests. The terminal
/// emulator reads through the same accessors.
pub struct WincView<'a> {
    session: &'a WincSession,
}

impl WincView<'_> {
    /// Lines, scrollback and screen.
    pub fn line_count(&self) -> usize {
        self.session.state.borrow().line_count()
    }

    /// Line `index`.
    pub fn line(&self, index: usize) -> TerminalLine {
        self.session.state.borrow().terminal_line(index)
    }

    /// Cursor.
    pub fn cursor(&self) -> Option<TerminalCursor> {
        self.session.state.borrow().cursor
    }

    /// Modes.
    pub fn modes(&self) -> TerminalModes {
        self.session.state.borrow().modes
    }

    /// Screen size of the last frame.
    pub fn screen_size(&self) -> TerminalSize {
        let state = self.session.state.borrow();
        TerminalSize::new(state.cols, state.rows)
    }
}

/// NSH's `TerminalEmulator` over Winc's helper.
pub struct WincEmulator {
    session: Rc<WincSession>,
}

impl WincEmulator {
    /// An emulator reading the state of `session`.
    pub fn new(session: Rc<WincSession>) -> Self {
        Self { session }
    }
}

impl TerminalEmulator for WincEmulator {
    fn feed(&mut self, _bytes: &[u8]) {
        // The helper owns the emulator; the Terminal is poked with empty
        // writes when the helper reports a frame.
    }

    fn resize(&mut self, size: TerminalSize) {
        self.session.resize(size.cols, size.rows);
    }

    fn line_count(&self) -> usize {
        self.session.state.borrow().line_count()
    }

    fn line(&self, index: usize) -> TerminalLine {
        self.session.state.borrow().terminal_line(index)
    }

    fn cursor(&self) -> Option<TerminalCursor> {
        self.session.state.borrow().cursor
    }

    fn cursor_position(&self) -> TerminalCursor {
        self.session.state.borrow().cursor_pos
    }

    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        self.session.take_events()
    }

    fn modes(&self) -> TerminalModes {
        self.session.state.borrow().modes
    }
}

fn apply_frame(state: &mut WincState, frame: Frame) {
    let new_rows = frame.rows.max(1) as usize;
    let alt = frame.modes.has(Modes::ALT_SCREEN);
    if alt && !state.alt_screen {
        state.primary = Some(std::mem::take(&mut state.screen));
        state.screen = vec![Line::default(); new_rows];
    } else if !alt && state.alt_screen {
        if let Some(mut primary) = state.primary.take() {
            primary.resize(new_rows, Line::default());
            state.screen = primary;
        }
    }
    state.alt_screen = alt;
    if frame.full || state.screen.len() != new_rows {
        state.screen = vec![Line::default(); new_rows];
    }
    if frame.full {
        state.history.clear();
    }
    if frame.scroll > 0 && !frame.full && !state.screen.is_empty() {
        let count = (frame.scroll as usize).min(state.screen.len());
        for _ in 0..count {
            state.screen.remove(0);
            state.screen.push(Line::default());
        }
    }
    for (row, line) in frame.lines {
        if let Some(slot) = state.screen.get_mut(row as usize) {
            *slot = line;
        }
    }
    state.cols = frame.cols.max(1);
    state.rows = frame.rows.max(1);
    state.history_range = frame.history;
    state.winc_modes = frame.modes;
    state.keyboard = frame.keyboard;
    let mut modes = TerminalModes::default();
    modes.application_cursor = frame.modes.has(Modes::APP_CURSOR);
    modes.bracketed_paste = frame.modes.has(Modes::BRACKETED_PASTE);
    state.modes = modes;
    let mut pos = TerminalCursor::default();
    pos.row = frame.cursor.row;
    pos.col = frame.cursor.col;
    state.cursor_pos = pos;
    state.cursor = frame.cursor.visible.then_some(pos);
}

fn apply_event(state: &mut WincState, event: Event) -> bool {
    match event {
        Event::Title(title) => {
            state.events.push(TerminalEmulatorEvent::Title(title));
            true
        }
        Event::Bell => {
            state.events.push(TerminalEmulatorEvent::Bell);
            true
        }
        Event::Status(status) => {
            state.status_events += 1;
            state.status = status.map(|status| format!("{status:?}"));
            false
        }
        Event::Link(_id, uri) => {
            state.links += 1;
            state.last_link = Some(uri);
            false
        }
        Event::Graphics(_) => {
            state.images += 1;
            false
        }
        Event::Clipboard(_) => {
            state.clipboard += 1;
            false
        }
        Event::Notify { .. } => {
            state.notifications += 1;
            false
        }
        Event::Cwd(_) => {
            state.cwd_reports += 1;
            false
        }
        Event::Open { .. } | Event::Command(_) => false,
    }
}

fn convert_color(color: Color) -> Option<TerminalColor> {
    match color {
        Color::Default => None,
        Color::Indexed(index) => Some(TerminalColor::Indexed(index)),
        Color::Rgb(r, g, b) => Some(TerminalColor::Rgb(r, g, b)),
    }
}

fn convert_style(style: &Style) -> TerminalStyle {
    let mut out = TerminalStyle::default();
    out.fg = convert_color(style.fg);
    out.bg = convert_color(style.bg);
    out.bold = style.attrs.has(Attrs::BOLD);
    out.dim = style.attrs.has(Attrs::DIM);
    out.italic = style.attrs.has(Attrs::ITALIC);
    out.inverse = style.attrs.has(Attrs::INVERSE);
    out.hidden = style.attrs.has(Attrs::HIDDEN);
    out.strikethrough = style.attrs.has(Attrs::STRIKE);
    out.underline = !matches!(style.attrs.underline(), Underline::None);
    out
}

fn byte_for_cell(starts: &[(u16, usize)], cell: u16, text_len: usize) -> usize {
    starts
        .iter()
        .find(|(start, _)| *start >= cell)
        .map(|(_, byte)| (*byte).min(text_len))
        .unwrap_or(text_len)
}

fn convert_line(line: &Line) -> TerminalLine {
    if line.text.is_empty() {
        return TerminalLine::default();
    }
    if line.runs.is_empty() {
        return TerminalLine::new(vec![TerminalRun::new(
            line.text.clone(),
            TerminalStyle::default(),
        )]);
    }
    let mut starts = Vec::new();
    let mut byte = 0usize;
    let mut cell = 0u32;
    for (ch, width) in winc_pty::width::cells(&line.text) {
        starts.push((cell.min(u16::MAX as u32) as u16, byte));
        byte += ch.len_utf8();
        cell += width as u32;
    }
    starts.push((cell.min(u16::MAX as u32) as u16, line.text.len()));

    let mut runs = Vec::new();
    for (index, run) in line.runs.iter().enumerate() {
        let start = byte_for_cell(&starts, run.start, line.text.len());
        let end = match line.runs.get(index + 1) {
            Some(next) => byte_for_cell(&starts, next.start, line.text.len()),
            None => line.text.len(),
        };
        if end > start
            && line.text.is_char_boundary(start)
            && line.text.is_char_boundary(end)
        {
            runs.push(TerminalRun::new(
                line.text[start..end].to_owned(),
                convert_style(&run.style),
            ));
        }
    }
    if runs.is_empty() {
        runs.push(TerminalRun::new(
            line.text.clone(),
            TerminalStyle::default(),
        ));
    }
    TerminalLine::new(runs)
}

fn os_bytes(value: std::ffi::OsString) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        value.into_vec()
    }
    #[cfg(not(unix))]
    {
        value.to_string_lossy().into_owned().into_bytes()
    }
}
