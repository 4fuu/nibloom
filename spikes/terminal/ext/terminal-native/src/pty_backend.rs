//! Route A: the app owns a pseudo-terminal and spawns the user's shell in it.
//! Output bytes go to NSH's own terminal emulator; the emulator's replies and
//! the user's input go back to the pseudo-terminal.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc::UnboundedSender;

/// What the pseudo-terminal reports to the component.
#[derive(Debug)]
pub enum PtyEvent {
    /// Bytes the program wrote.
    Output(Vec<u8>),
    /// The shell exited with this code.
    Exited(i32),
    /// Reading or waiting on the shell failed.
    Error(String),
}

/// One shell in a pseudo-terminal.
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    pid: Option<u32>,
    closed: AtomicBool,
    reader: Mutex<Option<JoinHandle<()>>>,
    waiter: Mutex<Option<JoinHandle<()>>>,
}

impl PtySession {
    /// Opens a pseudo-terminal, starts `shell` (or the user's shell when
    /// `None`), and starts reading its output into `tx`.
    pub fn spawn(tx: UnboundedSender<PtyEvent>, shell: Option<String>) -> Result<Self, String> {
        let program = shell
            .filter(|shell| !shell.is_empty())
            .or_else(|| std::env::var("SHELL").ok().filter(|s| !s.is_empty()))
            .or_else(user_shell)
            .unwrap_or_else(|| "/bin/sh".to_owned());
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| format!("openpty: {error}"))?;
        let mut command = CommandBuilder::new(&program);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        if let Ok(cwd) = std::env::current_dir() {
            command.cwd(cwd);
        }
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("spawn {program}: {error}"))?;
        drop(pair.slave);

        let master = pair.master;
        let reader = master
            .try_clone_reader()
            .map_err(|error| format!("pty reader: {error}"))?;
        let writer = master
            .take_writer()
            .map_err(|error| format!("pty writer: {error}"))?;
        let killer = child.clone_killer();
        let pid = child.process_id();

        let reader_tx = tx.clone();
        let reader_handle = thread::Builder::new()
            .name("terminal-pty-read".into())
            .spawn(move || {
                let mut reader = reader;
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if reader_tx.send(PtyEvent::Output(buf[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|error| format!("pty reader thread: {error}"))?;

        let waiter_handle = thread::Builder::new()
            .name("terminal-pty-wait".into())
            .spawn(move || match child.wait() {
                Ok(status) => {
                    let code = i32::try_from(status.exit_code()).unwrap_or(1);
                    let _ = tx.send(PtyEvent::Exited(code));
                }
                Err(error) => {
                    let _ = tx.send(PtyEvent::Error(error.to_string()));
                }
            })
            .map_err(|error| format!("pty waiter thread: {error}"))?;

        Ok(Self {
            master,
            writer: Mutex::new(Some(writer)),
            killer: Mutex::new(killer),
            pid,
            closed: AtomicBool::new(false),
            reader: Mutex::new(Some(reader_handle)),
            waiter: Mutex::new(Some(waiter_handle)),
        })
    }

    /// Writes `bytes` to the shell's input.
    pub fn write(&self, bytes: &[u8]) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        let mut writer = lock(&self.writer);
        if let Some(writer) = writer.as_mut() {
            let _ = writer.write_all(bytes);
            let _ = writer.flush();
        }
    }

    /// Tells the kernel the new size in cells; it sends SIGWINCH to the
    /// foreground process group.
    pub fn resize(&self, cols: u16, rows: u16) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        let _ = self.master.resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    /// Hangs up the shell and its foreground job, then kills whatever is left
    /// so closing a terminal leaves no orphan process.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        #[cfg(unix)]
        {
            let mut groups = Vec::new();
            if let Some(pid) = self.pid
                && pid > 1
            {
                groups.push(-(pid as libc::pid_t));
            }
            if let Some(fd) = self.master.as_raw_fd() {
                let foreground = unsafe { libc::tcgetpgrp(fd) };
                if foreground > 1 && !groups.contains(&-foreground) {
                    groups.push(-foreground);
                }
            }
            for &group in &groups {
                unsafe {
                    libc::kill(group, libc::SIGHUP);
                }
            }
            thread::sleep(Duration::from_millis(60));
            for &group in &groups {
                unsafe {
                    libc::kill(group, libc::SIGKILL);
                }
            }
        }
        if let Ok(mut killer) = self.killer.lock() {
            let _ = killer.kill();
        }
        *lock(&self.writer) = None;
        if let Some(handle) = lock(&self.waiter).take() {
            let _ = handle.join();
        }
        if let Some(handle) = lock(&self.reader).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(unix)]
fn user_shell() -> Option<String> {
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        let shell = std::ffi::CStr::from_ptr((*entry).pw_shell).to_str().ok()?;
        (!shell.is_empty()).then(|| shell.to_owned())
    }
}

#[cfg(not(unix))]
fn user_shell() -> Option<String> {
    None
}
