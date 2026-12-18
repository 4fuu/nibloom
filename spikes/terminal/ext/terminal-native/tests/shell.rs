//! Real-shell checks for both routes, driven without a window: the same
//! emulator implementations the `Terminal` view uses, fed by the same
//! backends the component uses.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use nsh_base::{
    TerminalEmulator, TerminalEmulatorEvent, TerminalSize, VtEmulator,
};
use terminal_native::pty_backend::{PtyEvent, PtySession};
use terminal_native::winc_backend::{WincConfig, WincEmulator, WincSession};
use tokio::sync::mpsc::UnboundedReceiver;

const COLS: u16 = 80;
const ROWS: u16 = 24;
const WAIT: Duration = Duration::from_secs(10);

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn helper_path() -> PathBuf {
    if let Some(path) = std::env::var_os("WINC_PTY") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return path;
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/winc-pty");
    assert!(
        path.is_file(),
        "winc-pty helper is not built; run scripts/build-winc-pty.sh first ({})",
        path.display()
    );
    path
}

fn fixture_path() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/alt-screen.txt")
        .to_string_lossy()
        .into_owned()
}

fn temp_path(name: &str) -> PathBuf {
    let unique = format!(
        "terminal-spike-{}-{}-{name}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    std::env::temp_dir().join(unique)
}

fn parse_number_after(text: &str, prefix: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let prefix = prefix.as_bytes();
    for start in 0..bytes.len().saturating_sub(prefix.len()) {
        if &bytes[start..start + prefix.len()] == prefix {
            let digits: String = bytes[start + prefix.len()..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .map(|b| *b as char)
                .collect();
            if !digits.is_empty() {
                return digits.parse().ok();
            }
        }
    }
    None
}

struct RouteA {
    session: Rc<PtySession>,
    rx: UnboundedReceiver<PtyEvent>,
    emu: VtEmulator,
    cols: u16,
    rows: u16,
    titles: Vec<String>,
    exited: Option<i32>,
    error: Option<String>,
}

impl RouteA {
    fn start() -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let session = Rc::new(PtySession::spawn(tx, None).expect("pty session"));
        Self {
            session,
            rx,
            emu: VtEmulator::new(TerminalSize::new(COLS, ROWS), 2000),
            cols: COLS,
            rows: ROWS,
            titles: Vec::new(),
            exited: None,
            error: None,
        }
    }

    fn pump(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                PtyEvent::Output(bytes) => {
                    self.emu.feed(&bytes);
                    for event in self.emu.take_events() {
                        match event {
                            TerminalEmulatorEvent::Title(title) => self.titles.push(title),
                            TerminalEmulatorEvent::Reply(bytes) => self.session.write(&bytes),
                            _ => {}
                        }
                    }
                }
                PtyEvent::Exited(code) => self.exited = Some(code),
                PtyEvent::Error(message) => self.error = Some(message),
            }
        }
    }

    fn write(&self, text: &str) {
        self.session.write(text.as_bytes());
    }

    fn send_line(&self, line: &str) {
        self.write(&format!("{line}\r"));
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
        self.session.resize(cols, rows);
        self.emu.resize(TerminalSize::new(cols, rows));
    }

    fn all_lines(&self) -> Vec<String> {
        (0..self.emu.line_count())
            .map(|i| self.emu.line(i).text())
            .collect()
    }

    fn all_text(&self) -> String {
        self.all_lines().join("\n")
    }

    fn screen_text(&self) -> String {
        let count = self.emu.line_count();
        let start = count.saturating_sub(self.rows as usize);
        (start..count)
            .map(|i| self.emu.line(i).text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn wait_until(
        &mut self,
        what: &str,
        timeout: Duration,
        mut condition: impl FnMut(&Self) -> bool,
    ) {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump();
            if condition(self) {
                return;
            }
            if let Some(error) = &self.error {
                panic!("route A backend error while waiting for {what}: {error}");
            }
            if Instant::now() >= deadline {
                panic!(
                    "route A timed out waiting for {what}\nscreen:\n{}\nall:\n{}",
                    self.screen_text(),
                    self.all_text()
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_for(&mut self, needle: &str, timeout: Duration) {
        let owned = needle.to_owned();
        self.wait_until(&format!("{needle:?}"), timeout, |this| {
            this.all_text().contains(&owned)
        });
    }
}

struct RouteB {
    session: Rc<WincSession>,
    emu: WincEmulator,
    _wake: UnboundedReceiver<()>,
    rows: u16,
    titles: Vec<String>,
    exited: Option<i32>,
    error: Option<String>,
}

impl RouteB {
    fn start(config: WincConfig) -> Self {
        Self::start_with(&helper_path(), config)
    }

    fn start_with(helper: &Path, config: WincConfig) -> Self {
        let (session, wake) =
            WincSession::start(helper, config).expect("winc-pty helper starts");
        let emu = WincEmulator::new(session.clone());
        Self {
            session,
            emu,
            _wake: wake,
            rows: ROWS,
            titles: Vec::new(),
            exited: None,
            error: None,
        }
    }

    fn pump(&mut self) {
        let outcome = self.session.pump();
        if let Some(code) = outcome.exit {
            self.exited = Some(code);
        }
        if let Some(error) = outcome.error {
            self.error = Some(error);
        }
        for event in self.emu.take_events() {
            if let TerminalEmulatorEvent::Title(title) = event {
                self.titles.push(title);
            }
        }
    }

    fn write(&self, text: &str) {
        let bytes = self.session.encode_input(text);
        self.session.write(&bytes);
    }

    fn send_line(&self, line: &str) {
        self.write(&format!("{line}\r"));
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.rows = rows;
        self.emu.resize(TerminalSize::new(cols, rows));
    }

    fn all_lines(&self) -> Vec<String> {
        (0..self.emu.line_count())
            .map(|i| self.emu.line(i).text())
            .collect()
    }

    fn all_text(&self) -> String {
        self.all_lines().join("\n")
    }

    fn screen_text(&self) -> String {
        let count = self.emu.line_count();
        let start = count.saturating_sub(self.rows as usize);
        (start..count)
            .map(|i| self.emu.line(i).text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn wait_until(
        &mut self,
        what: &str,
        timeout: Duration,
        mut condition: impl FnMut(&Self) -> bool,
    ) {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump();
            if condition(self) {
                return;
            }
            if let Some(error) = &self.error {
                panic!("route B backend error while waiting for {what}: {error}");
            }
            if Instant::now() >= deadline {
                panic!(
                    "route B timed out waiting for {what}\nscreen:\n{}\nall:\n{}",
                    self.screen_text(),
                    self.all_text()
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_for(&mut self, needle: &str, timeout: Duration) {
        let owned = needle.to_owned();
        self.wait_until(&format!("{needle:?}"), timeout, |this| {
            this.all_text().contains(&owned)
        });
    }
}

fn tty_and_resize(route_a: bool) {
    if route_a {
        let mut t = RouteA::start();
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line("if test -t 0; then printf 'TT%s\\n' ON; else printf 'TT%s\\n' OFF; fi");
        t.wait_for("TTON", WAIT);
        assert!(!t.all_text().contains("TTOFF"));
        t.send_line("printf 'SZA%s:%s\\n' OK \"$(stty size | tr ' ' x)\"");
        t.wait_for("SZAOK:24x80", WAIT);
        t.resize(100, 30);
        t.send_line("printf 'SZB%s:%s\\n' OK \"$(stty size | tr ' ' x)\"");
        t.wait_for("SZBOK:30x100", WAIT);
        t.send_line("printf '\\033]0;SpikeTitle\\007'");
        t.wait_until("title", WAIT, |t| t.titles.iter().any(|x| x == "SpikeTitle"));
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line("if test -t 0; then printf 'TT%s\\n' ON; else printf 'TT%s\\n' OFF; fi");
        t.wait_for("TTON", WAIT);
        assert!(!t.all_text().contains("TTOFF"));
        t.send_line("printf 'SZA%s:%s\\n' OK \"$(stty size | tr ' ' x)\"");
        t.wait_for("SZAOK:24x80", WAIT);
        t.resize(100, 30);
        t.send_line("printf 'SZB%s:%s\\n' OK \"$(stty size | tr ' ' x)\"");
        t.wait_for("SZBOK:30x100", WAIT);
        t.send_line("printf '\\033]0;SpikeTitle\\007'");
        t.wait_until("title", WAIT, |t| t.titles.iter().any(|x| x == "SpikeTitle"));
    }
}

#[test]
fn route_a_shell_is_a_pty_and_resizes() {
    let _guard = serial();
    tty_and_resize(true);
}

#[test]
fn route_b_shell_is_a_pty_and_resizes() {
    let _guard = serial();
    tty_and_resize(false);
}

fn unicode_and_replies(route_a: bool) {
    let command = "stty -echo; printf '\\033[2J\\033[H汉字\\033[6n'; IFS= read -r -t 5 -d R x; printf '\\r\\nG%s:%s\\r\\n' OT \"${x#?}\"; stty echo";
    if route_a {
        let mut t = RouteA::start();
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line(command);
        t.wait_for("GOT:[1;5", WAIT);
        assert!(t.screen_text().contains("汉字"), "screen:\n{}", t.screen_text());
        assert!(t.screen_text().contains("GOT:[1;5"), "screen:\n{}", t.screen_text());
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line(command);
        t.wait_for("GOT:[1;5", WAIT);
        assert!(t.screen_text().contains("汉字"), "screen:\n{}", t.screen_text());
        assert!(t.screen_text().contains("GOT:[1;5"), "screen:\n{}", t.screen_text());
    }
}

#[test]
fn route_a_unicode_wide_chars_and_query_reply() {
    let _guard = serial();
    unicode_and_replies(true);
}

#[test]
fn route_b_unicode_wide_chars_and_query_reply() {
    let _guard = serial();
    unicode_and_replies(false);
}

fn alternate_screen(route_a: bool) {
    let fixture = fixture_path();
    let less = format!("less '{fixture}'");
    if route_a {
        let mut t = RouteA::start();
        t.send_line("printf 'BEF%s\\n' ORE");
        t.wait_for("BEFORE", WAIT);
        t.send_line(&less);
        t.wait_for("FIXTURE-END-MARKER", WAIT);
        assert!(!t.screen_text().contains("BEFORE"));
        t.write("q");
        t.wait_until("screen restored", WAIT, |t| {
            t.screen_text().contains("BEFORE")
                && !t.all_text().contains("FIXTURE-END-MARKER")
        });
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line("printf 'BEF%s\\n' ORE");
        t.wait_for("BEFORE", WAIT);
        t.send_line(&less);
        t.wait_for("FIXTURE-END-MARKER", WAIT);
        assert!(!t.screen_text().contains("BEFORE"));
        t.write("q");
        t.wait_until("screen restored", WAIT, |t| {
            t.screen_text().contains("BEFORE")
                && !t.all_text().contains("FIXTURE-END-MARKER")
        });
    }
}

#[test]
fn route_a_alternate_screen_restores_screen() {
    let _guard = serial();
    alternate_screen(true);
}

#[test]
fn route_b_alternate_screen_restores_screen() {
    let _guard = serial();
    alternate_screen(false);
}

fn ctrl_c_interrupts(route_a: bool) {
    let start = Instant::now();
    if route_a {
        let mut t = RouteA::start();
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line("printf 'RUN%s\\n' NING");
        t.wait_for("RUNNING", WAIT);
        t.send_line("sleep 30");
        std::thread::sleep(Duration::from_millis(200));
        t.write("\x03");
        std::thread::sleep(Duration::from_millis(300));
        t.send_line("printf 'AFT%s\\n' ER");
        t.wait_for("AFTER", Duration::from_secs(5));
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line("printf 'RUN%s\\n' NING");
        t.wait_for("RUNNING", WAIT);
        t.send_line("sleep 30");
        std::thread::sleep(Duration::from_millis(200));
        t.write("\x03");
        std::thread::sleep(Duration::from_millis(300));
        t.send_line("printf 'AFT%s\\n' ER");
        t.wait_for("AFTER", Duration::from_secs(5));
    }
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "Ctrl-C took too long: {:?}",
        start.elapsed()
    );
}

#[test]
fn route_a_ctrl_c_interrupts_a_running_program() {
    let _guard = serial();
    ctrl_c_interrupts(true);
}

#[test]
fn route_b_ctrl_c_interrupts_a_running_program() {
    let _guard = serial();
    ctrl_c_interrupts(false);
}

fn scrollback(route_a: bool) {
    let command = "i=1; while [ $i -le 80 ]; do printf 'LN%s-%s\\n' R $i; i=$((i+1)); done; printf 'SC%s\\n' ROLL";
    if route_a {
        let mut t = RouteA::start();
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line(command);
        t.wait_for("SCROLL", WAIT);
        t.wait_until("scrollback", WAIT, |t| {
            t.emu.line_count() > ROWS as usize
                && (0..t.emu.line_count()).any(|i| t.emu.line(i).text().contains("LNR-1"))
        });
        assert!(t.screen_text().contains("SCROLL"));
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line("printf 'RD%s\\n' Y");
        t.wait_for("RDY", WAIT);
        t.send_line(command);
        t.wait_for("SCROLL", WAIT);
        t.wait_until("scrollback", WAIT, |t| {
            t.emu.line_count() > ROWS as usize
                && (0..t.emu.line_count()).any(|i| t.emu.line(i).text().contains("LNR-1"))
        });
        assert!(t.screen_text().contains("SCROLL"));
    }
}

#[test]
fn route_a_scrollback_keeps_lines_that_scrolled_off() {
    let _guard = serial();
    scrollback(true);
}

#[test]
fn route_b_scrollback_keeps_lines_that_scrolled_off() {
    let _guard = serial();
    scrollback(false);
}

fn process_gone(pid: i32) -> bool {
    !Path::new("/proc").join(pid.to_string()).exists()
}

fn wait_gone(what: &str, pid: i32) {
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if process_gone(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("{what} process {pid} is still alive");
}

fn process_with_exe(path: &Path) -> Option<i32> {
    let exe = std::fs::canonicalize(path).ok()?;
    for entry in std::fs::read_dir("/proc").ok()? {
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse::<i32>().ok()) else {
            continue;
        };
        if let Ok(found) = std::fs::read_link(format!("/proc/{pid}/exe"))
            && found == exe
        {
            return Some(pid);
        }
    }
    None
}

fn no_orphans(route_a: bool) {
    let start = "printf 'SHPID:%s\\n' \"$$\"; sh -c 'printf \"JOBPID:%s\\n\" \"$$\"; exec sleep 300'";
    if route_a {
        let mut t = RouteA::start();
        t.send_line(start);
        t.wait_until("shell pid", WAIT, |t| {
            parse_number_after(&t.all_text(), "SHPID:").is_some()
        });
        let shell_pid = parse_number_after(&t.all_text(), "SHPID:").unwrap();
        t.wait_until("job pid", WAIT, |t| {
            parse_number_after(&t.all_text(), "JOBPID:").is_some()
        });
        let job_pid = parse_number_after(&t.all_text(), "JOBPID:").unwrap();
        assert!(!process_gone(shell_pid), "shell should be running");
        assert!(!process_gone(job_pid), "job should be running");
        t.session.close();
        wait_gone("shell", shell_pid);
        wait_gone("job", job_pid);
    } else {
        let mut t = RouteB::start(WincConfig::shell(2000));
        t.send_line(start);
        t.wait_until("shell pid", WAIT, |t| {
            parse_number_after(&t.all_text(), "SHPID:").is_some()
        });
        let shell_pid = parse_number_after(&t.all_text(), "SHPID:").unwrap();
        t.wait_until("job pid", WAIT, |t| {
            parse_number_after(&t.all_text(), "JOBPID:").is_some()
        });
        let job_pid = parse_number_after(&t.all_text(), "JOBPID:").unwrap();
        assert!(!process_gone(shell_pid), "shell should be running");
        assert!(!process_gone(job_pid), "job should be running");
        let helper = process_with_exe(&helper_path());
        assert!(helper.is_some(), "the winc-pty helper process should be running");
        t.session.shutdown();
        drop(t);
        wait_gone("shell", shell_pid);
        wait_gone("job", job_pid);
        if let Some(helper) = helper {
            wait_gone("helper", helper);
        }
    }
}

#[test]
fn route_a_close_leaves_no_orphan_process() {
    let _guard = serial();
    no_orphans(true);
}

#[test]
fn route_b_close_leaves_no_orphan_process() {
    let _guard = serial();
    no_orphans(false);
}

#[test]
fn route_b_shell_integration_reports_command_blocks() {
    let _guard = serial();
    let integration = temp_path("integration");
    std::fs::create_dir_all(&integration).unwrap();
    let mut config = WincConfig::shell(2000);
    config.program = Some(b"/bin/bash".to_vec());
    config.integration = Some(integration.to_string_lossy().into_owned().into_bytes());
    let mut t = RouteB::start(config);
    t.send_line("printf 'BL%s\\n' OCK");
    t.wait_for("BLOCK", WAIT);
    t.wait_until("command block finished", WAIT, |t| {
        let features = t.session.features();
        features.blocks >= 1 && features.last_block_exit == Some(0)
    });
    let features = t.session.features();
    assert!(
        features
            .last_block_text
            .as_deref()
            .is_some_and(|text| text.contains("printf")),
        "last block text: {:?}",
        features.last_block_text
    );
    drop(t);
    let _ = std::fs::remove_dir_all(&integration);
}

#[test]
fn route_b_helper_parses_links_status_graphics_clipboard_and_cwd() {
    let _guard = serial();
    let mut t = RouteB::start(WincConfig::shell(2000));
    t.send_line("printf 'RD%s\\n' Y");
    t.wait_for("RDY", WAIT);
    t.send_line("printf '\\033]8;;https://example.com\\007link\\033]8;;\\007\\n'");
    t.send_line("printf '\\033]7501;state=working:app=demo:progress=42\\007\\n'");
    t.send_line("printf '\\033]52;c;aGk=\\007\\n'");
    t.send_line("printf '\\033]7;file://localhost/tmp\\007\\n'");
    t.send_line("printf '\\033_Ga=t,f=24,s=1,v=1;AAAA\\033\\\\\\n'");
    t.send_line("printf 'EV%s\\n' TS");
    t.wait_for("EVTS", WAIT);
    t.wait_until("helper events", WAIT, |t| {
        let f = t.session.features();
        f.links >= 1
            && f.last_link.as_deref() == Some("https://example.com")
            && f.status_events >= 1
            && f.images >= 1
            && f.clipboard >= 1
            && f.cwd_reports >= 1
    });
    let features = t.session.features();
    assert!(
        features.last_status.as_deref().is_some_and(|s| s.contains("Working")),
        "status: {:?}",
        features.last_status
    );
}

#[test]
fn route_b_helper_records_recent_output() {
    let _guard = serial();
    let record = temp_path("record.log");
    let mut config = WincConfig::shell(2000);
    config.record = Some(record.to_string_lossy().into_owned().into_bytes());
    let mut t = RouteB::start(config);
    t.send_line("printf 'REC%s\\n' ORD");
    t.wait_for("RECORD", WAIT);
    t.session.save_record();
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(bytes) = std::fs::read(&record) {
            let text = String::from_utf8_lossy(&bytes);
            if text.contains("RECORD") {
                break;
            }
        }
        assert!(Instant::now() < deadline, "record file was not written");
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(t);
    let _ = std::fs::remove_file(&record);
}

#[test]
fn route_b_missing_helper_reports_an_error() {
    let _guard = serial();
    let result = WincSession::start(
        Path::new("/nonexistent/winc-pty-terminal-spike"),
        WincConfig::shell(2000),
    );
    assert!(result.is_err());
}
