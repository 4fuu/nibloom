//! Probes for the whole-text ceiling and independent file helpers used by
//! the measurements. None of these touch the windowed `Document`.

use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use nsh_core::prelude::*;

use crate::winc_highlight::{
    HighlightBench, HighlightComparison, SyntaxCoverage, bench_rust_highlighting,
    compare_rust_highlighting, syntax_coverage,
};

/// What `Bench.readText` returns: the whole file as one JS string, the
/// bytes it holds, and how long Rust spent reading it.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct ReadText {
    /// The whole text.
    pub text: String,
    /// Its length in bytes.
    pub bytes: u64,
    /// The time Rust spent in `read_to_string`, in milliseconds.
    pub rust_read_ms: f64,
}

/// What `Bench.writeText` returns.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct WriteResult {
    /// The bytes written.
    pub bytes: u64,
    /// The time Rust spent writing them, in milliseconds (crossing the JS
    /// string into Rust is outside this).
    pub rust_write_ms: f64,
}

/// What `Document.save_to` returns.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct SaveResult {
    /// The bytes written.
    pub bytes: u64,
    /// The time Rust spent streaming pieces and renaming, in milliseconds.
    pub rust_write_ms: f64,
}

/// File and process probes.
#[module]
pub struct Bench;

#[module]
impl Bench {
    /// Drops the file's cached pages from the OS page cache before a cold
    /// open (`posix_fadvise(POSIX_FADV_DONTNEED)` on Unix).
    pub fn evict_cache(path: String) -> Result<(), String> {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let file = File::open(&path).map_err(|e| e.to_string())?;
            let rc = unsafe {
                libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED)
            };
            if rc != 0 {
                return Err(format!("posix_fadvise failed: {rc}"));
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Ok(())
        }
    }

    /// Reads the whole file into one Rust `String` and hands it to JS as one
    /// string: the whole-text path an `Editor`'s `value` requires.
    pub fn read_text(path: String) -> Result<ReadText, String> {
        let started = Instant::now();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let rust_read_ms = started.elapsed().as_secs_f64() * 1000.0;
        let bytes = text.len() as u64;
        Ok(ReadText {
            text,
            bytes,
            rust_read_ms,
        })
    }

    /// Reads a small file (at most 1 MiB) as text: for test scenario and
    /// result metadata, not document text.
    pub fn read_small_file(path: String) -> Result<String, String> {
        let meta = std::fs::metadata(&path).map_err(|e| format!("{path}: {e}"))?;
        if meta.len() > 1024 * 1024 {
            return Err(format!("{path}: file is {} bytes, over the 1 MiB small-file limit", meta.len()));
        }
        std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))
    }

    /// Writes a whole JS string to `path` (the save side of the whole-text
    /// model: the whole text crosses JS → Rust and is written in one go).
    pub fn write_text(path: String, text: String) -> Result<WriteResult, String> {
        let started = Instant::now();
        let mut file = File::create(&path).map_err(|e| format!("{path}: {e}"))?;
        file.write_all(text.as_bytes())
            .map_err(|e| format!("{path}: {e}"))?;
        file.flush().map_err(|e| format!("{path}: {e}"))?;
        let rust_write_ms = started.elapsed().as_secs_f64() * 1000.0;
        Ok(WriteResult {
            bytes: text.len() as u64,
            rust_write_ms,
        })
    }

    /// The bytes of the file.
    pub fn file_size(path: String) -> Result<u64, String> {
        std::fs::metadata(&path)
            .map(|m| m.len())
            .map_err(|e| format!("{path}: {e}"))
    }

    /// Counts lines in the file the way a line index does: newlines + 1.
    pub fn line_count_file(path: String) -> Result<u64, String> {
        let mut file = File::open(&path).map_err(|e| format!("{path}: {e}"))?;
        let mut buf = vec![0u8; 1 << 20];
        let mut newlines = 0u64;
        loop {
            let n = file.read(&mut buf).map_err(|e| format!("{path}: {e}"))?;
            if n == 0 {
                break;
            }
            newlines += memchr::memchr_iter(b'\n', &buf[..n]).count() as u64;
        }
        Ok(newlines + 1)
    }

    /// Reads line `line` (from 0) of `path` by a fresh streaming scan,
    /// independent of the document's index. Without its line break.
    pub fn read_line_at(path: String, line: u64) -> Result<String, String> {
        let mut file = File::open(&path).map_err(|e| format!("{path}: {e}"))?;
        let mut buf = vec![0u8; 1 << 20];
        let mut at = 0u64;
        let mut out = Vec::new();
        loop {
            let n = file.read(&mut buf).map_err(|e| format!("{path}: {e}"))?;
            if n == 0 {
                break;
            }
            let chunk = &buf[..n];
            let mut start = 0usize;
            while let Some(pos) = memchr::memchr(b'\n', &chunk[start..]) {
                let end = start + pos;
                if at == line {
                    out.extend_from_slice(&chunk[start..end]);
                    if out.last() == Some(&b'\r') {
                        out.pop();
                    }
                    return String::from_utf8(out)
                        .map_err(|e| format!("{path}: line {line}: {e}"));
                }
                at += 1;
                start = end + 1;
            }
            if at == line && start < n {
                out.extend_from_slice(&chunk[start..]);
            }
        }
        if at == line {
            if out.last() == Some(&b'\r') {
                out.pop();
            }
            return String::from_utf8(out).map_err(|e| format!("{path}: line {line}: {e}"));
        }
        Err(format!("{path}: line {line} is past the end ({at} newlines)"))
    }

    /// Current resident set size in KiB (`/proc/self/status` VmRSS).
    pub fn rss_kb() -> u64 {
        status_kb("VmRSS:")
    }

    /// Peak resident set size in KiB (`/proc/self/status` VmHWM).
    pub fn peak_rss_kb() -> u64 {
        status_kb("VmHWM:")
    }

    /// The directory of generated fixtures
    /// (`<repo>/.amp/in/orb-backup/fixtures`), found from the current
    /// directory or the crate's manifest directory.
    pub fn fixtures_dir() -> Result<String, String> {
        find_dir(Path::new(".amp/in/orb-backup/fixtures"))
            .map(|p| p.to_string_lossy().into_owned())
            .ok_or_else(|| "fixtures directory not found; run .amp/in/orb-backup/gen_fixtures.py".to_owned())
    }

    /// Benchmarks Winc's Rust highlighter and NSH's built-in equivalent
    /// over the whole file (read as one string; measurement only).
    pub fn bench_highlight(path: String) -> Result<HighlightBench, String> {
        bench_rust_highlighting(&path)
    }

    /// Compares Winc's Rust tokens with NSH's built-in Rust tokens on the
    /// file: byte-category agreement, mismatched pairs and examples.
    pub fn compare_highlight(path: String) -> Result<HighlightComparison, String> {
        compare_rust_highlighting(&path)
    }

    /// Language counts for both highlighters.
    pub fn syntax_coverage() -> SyntaxCoverage {
        syntax_coverage()
    }

    /// A short Rust sample for the side-by-side highlighting view.
    pub fn highlight_sample() -> String {
        let mut out = String::new();
        for _ in 0..3 {
            out.push_str(DEMO_TEMPLATE);
        }
        out
    }

    /// Writes (once) a ~4 MiB demo source file to the temp directory and
    /// returns its path: the default file for `App.tsx`.
    pub fn demo_file() -> Result<String, String> {
        let dir = std::env::temp_dir().join("nsh-large-file-spike");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join("demo.rs");
        let block = DEMO_TEMPLATE.as_bytes();
        let copies = ((4 * 1024 * 1024) / block.len()).max(1);
        let expected = (block.len() * copies) as u64;
        if std::fs::metadata(&path).map(|m| m.len() == expected).unwrap_or(false) {
            return Ok(path.to_string_lossy().into_owned());
        }
        let mut file = std::io::BufWriter::new(
            File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        );
        for _ in 0..copies {
            file.write_all(block)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        file.flush().map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// The repository root, found by its `spikes/large-file` directory.
    pub fn repo_root() -> Result<String, String> {
        find_dir(Path::new("spikes/large-file"))
            .map(|p| {
                p.parent()
                    .and_then(Path::parent)
                    .map_or_else(|| p.clone(), Path::to_path_buf)
                    .to_string_lossy()
                    .into_owned()
            })
            .ok_or_else(|| "repository root not found".to_owned())
    }
}

fn status_kb(key: &str) -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    status
        .lines()
        .find(|line| line.starts_with(key))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn find_dir(relative: &Path) -> Option<PathBuf> {
    let starts = [
        std::env::current_dir().ok(),
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
    ];
    for start in starts.into_iter().flatten() {
        for dir in start.ancestors() {
            let candidate = dir.join(relative);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

const DEMO_TEMPLATE: &str = r#"// demo source for the large-file spike: syntax and line lengths vary by design

use std::collections::{BTreeMap, HashMap};

/// A struct with a doc comment and a lifetime.
pub struct Record<'a> {
    name: &'a str,
    count: usize,
}

impl<'a> Record<'a> {
    pub fn new(name: &'a str, count: usize) -> Self { Self { name, count } }
    pub fn total(&self) -> usize { self.count * 2 + self.name.len() }
}

#[derive(Debug, Clone, PartialEq)]
enum State { Idle, Running(u64), Failed { code: i32, message: String } }

const TABLE: [u32; 8] = [0, 1, 2, 3, 5, 8, 13, 21];
static BANNER: &str = "a string with \"escapes\" and numbers 12345";
fn long_line_function_name_that_goes_on_and_on(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> usize { a + b + c + d + e + f }
// a medium length comment describing what the next block does in plain words
fn compute(values: &[u64]) -> u64 { values.iter().copied().sum::<u64>() }

macro_rules! twice {
    ($x:expr) => { $x * 2 };
}

fn main() {
    let mut map: HashMap<String, usize> = HashMap::new();
    for (i, item) in ["alpha", "beta", "gamma", "delta"].iter().enumerate() {
        map.insert((*item).to_string(), i * 10 + 1);
    }
    let record = Record::new(BANNER, TABLE[3] as usize);
    println!("{} total={} values={:?}", record.name, record.total(), compute(&[1, 2, 3, 4]));
    let state = State::Failed { code: -7, message: format!("error {}", twice!(3)) };
    match state { State::Idle => {}, State::Running(n) => { let _ = n; }, State::Failed { code, .. } => { let _ = code; } }
}

/* block comment with some text
   and a second line inside it */
impl State {
    fn is_running(&self) -> bool { matches!(self, State::Running(_)) }
}
// short
let unicode_marker = "café λ";

"#;
