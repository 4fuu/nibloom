//! System file dialogs on macOS, run through NSH's `file_dialog()`.
//!
//! The main thread queues a request without waiting; the engine-side task
//! awaits NSH's answer and reports the picked path (or `None` when cancelled
//! or failed) back through the callback.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::platform::macos::{FileDialogMode, FileDialogOptions};

type Done = Box<dyn FnOnce(Option<PathBuf>) + Send>;

pub(crate) struct FileDialogRequest {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    options: OwnedOptions,
    done: Done,
}

struct OwnedOptions {
    mode: FileDialogMode,
    directory: Option<PathBuf>,
    file_name: Option<String>,
    extensions: Vec<String>,
    button_label: Option<String>,
}

impl OwnedOptions {
    fn new(options: FileDialogOptions<'_>) -> Self {
        Self {
            mode: options.mode,
            directory: options.directory.map(PathBuf::from),
            file_name: options.file_name.map(str::to_owned),
            extensions: options
                .extensions
                .iter()
                .map(|extension| (*extension).to_owned())
                .collect(),
            button_label: options.button_label.map(str::to_owned),
        }
    }

    fn filter(&self) -> Option<nsh_core::file_dialog::FileFilter> {
        if self.mode == FileDialogMode::OpenFolder || self.extensions.is_empty() {
            return None;
        }
        Some(nsh_core::file_dialog::FileFilter::new(
            "Files",
            self.extensions.iter().cloned(),
        ))
    }

    fn dialog(&self) -> nsh_core::file_dialog::FileDialog {
        let mut dialog = nsh_core::element::file_dialog();
        if let Some(label) = &self.button_label {
            dialog = dialog.button_label(label.clone());
        }
        if let Some(directory) = &self.directory {
            dialog = dialog.directory(directory.clone());
        }
        if self.mode == FileDialogMode::SaveFile {
            if let Some(name) = &self.file_name {
                dialog = dialog.file_name(name.clone());
            }
        }
        if let Some(filter) = self.filter() {
            dialog = dialog.filter(filter);
        }
        dialog
    }

    #[cfg(target_os = "macos")]
    async fn ask(self) -> Result<Option<PathBuf>, String> {
        let dialog = self.dialog();
        match self.mode {
            FileDialogMode::OpenFile => dialog.open_file().await,
            FileDialogMode::OpenFolder => dialog.open_folder().await,
            FileDialogMode::SaveFile => dialog.save_file().await,
        }
    }
}

pub(crate) struct FileDialogQueue {
    tx: UnboundedSender<FileDialogRequest>,
    rx: Mutex<Option<UnboundedReceiver<FileDialogRequest>>>,
    pending: AtomicBool,
}

impl FileDialogQueue {
    pub(crate) fn new() -> Arc<Self> {
        let (tx, rx) = unbounded_channel();
        Arc::new(Self {
            tx,
            rx: Mutex::new(Some(rx)),
            pending: AtomicBool::new(false),
        })
    }

    pub(crate) fn show(
        &self,
        options: FileDialogOptions<'_>,
        done: impl FnOnce(Option<PathBuf>) + Send + 'static,
    ) -> bool {
        if self.pending.swap(true, Ordering::AcqRel) {
            return false;
        }
        let request = FileDialogRequest {
            options: OwnedOptions::new(options),
            done: Box::new(done),
        };
        if self.tx.send(request).is_err() {
            self.pending.store(false, Ordering::Release);
            return false;
        }
        true
    }

    pub(crate) fn take_rx(&self) -> Option<UnboundedReceiver<FileDialogRequest>> {
        self.rx
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    fn finish(&self) {
        self.pending.store(false, Ordering::Release);
    }
}

struct Answer {
    done: Option<Done>,
    queue: Arc<FileDialogQueue>,
}

impl Answer {
    fn deliver(mut self, path: Option<PathBuf>) {
        self.queue.finish();
        if let Some(done) = self.done.take() {
            done(path);
        }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.queue.finish();
        if let Some(done) = self.done.take() {
            done(None);
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) async fn run(mut rx: UnboundedReceiver<FileDialogRequest>, queue: Arc<FileDialogQueue>) {
    while let Some(request) = rx.recv().await {
        let FileDialogRequest { options, done } = request;
        let answer = Answer {
            done: Some(done),
            queue: queue.clone(),
        };
        let path = match options.ask().await {
            Ok(path) => path,
            Err(error) => {
                log::debug!("winit-nsh: file dialog failed: {error}");
                None
            }
        };
        answer.deliver(path);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use nsh_core::file_dialog::FileFilter;

    #[test]
    fn save_dialog_keeps_directory_name_filter_and_label() {
        let dialog = OwnedOptions::new(FileDialogOptions {
            mode: FileDialogMode::SaveFile,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("Note.md"),
            extensions: &["md", "markdown"],
            button_label: Some("Save"),
        })
        .dialog();
        assert_eq!(dialog.directory.as_deref(), Some(Path::new("/tmp/docs")));
        assert_eq!(dialog.file_name.as_deref(), Some("Note.md"));
        assert_eq!(dialog.button_label.as_deref(), Some("Save"));
        assert_eq!(
            dialog.filters,
            vec![FileFilter::new("Files", ["md", "markdown"])]
        );
    }

    #[test]
    fn open_file_dialog_drops_save_name_and_keeps_filters() {
        let dialog = OwnedOptions::new(FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("ignored.md"),
            extensions: &["rs", "toml"],
            button_label: Some("Open"),
        })
        .dialog();
        assert_eq!(dialog.directory.as_deref(), Some(Path::new("/tmp/docs")));
        assert_eq!(dialog.file_name, None);
        assert_eq!(dialog.button_label.as_deref(), Some("Open"));
        assert_eq!(
            dialog.filters,
            vec![FileFilter::new("Files", ["rs", "toml"])]
        );
    }

    #[test]
    fn folder_dialog_ignores_file_name_and_filters() {
        let dialog = OwnedOptions::new(FileDialogOptions {
            mode: FileDialogMode::OpenFolder,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("ignored.md"),
            extensions: &["rs"],
            button_label: Some("Open"),
        })
        .dialog();
        assert_eq!(dialog.directory.as_deref(), Some(Path::new("/tmp/docs")));
        assert_eq!(dialog.file_name, None);
        assert!(dialog.filters.is_empty());
    }

    #[test]
    fn dialog_without_extensions_or_directory_leaves_them_unset() {
        let dialog = OwnedOptions::new(FileDialogOptions {
            mode: FileDialogMode::SaveFile,
            directory: None,
            file_name: Some("nibloom-settings.json"),
            extensions: &[],
            button_label: None,
        })
        .dialog();
        assert_eq!(dialog.directory, None);
        assert_eq!(dialog.file_name.as_deref(), Some("nibloom-settings.json"));
        assert_eq!(dialog.button_label, None);
        assert!(dialog.filters.is_empty());
    }

    #[test]
    fn a_second_dialog_is_rejected_until_the_first_finishes() {
        let queue = FileDialogQueue::new();
        let _rx = queue.take_rx().unwrap();
        let options = || FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: None,
            file_name: None,
            extensions: &[],
            button_label: None,
        };
        assert!(queue.show(options(), |_| {}));
        assert!(!queue.show(options(), |_| {}));
        queue.finish();
        assert!(queue.show(options(), |_| {}));
    }

    #[test]
    fn a_dialog_without_a_receiver_is_rejected() {
        let queue = FileDialogQueue::new();
        drop(queue.take_rx());
        let options = FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: None,
            file_name: None,
            extensions: &[],
            button_label: None,
        };
        assert!(!queue.show(options, |_| {}));
    }

    #[test]
    fn dropping_an_unanswered_dialog_reports_cancellation_and_unblocks() {
        let queue = FileDialogQueue::new();
        let options = FileDialogOptions {
            mode: FileDialogMode::SaveFile,
            directory: None,
            file_name: Some("Note.md"),
            extensions: &[],
            button_label: None,
        };
        let delivered = Arc::new(Mutex::new(None));
        let seen = delivered.clone();
        assert!(queue.show(options, move |path| {
            *seen.lock().unwrap() = Some(path);
        }));
        let mut rx = queue.take_rx().unwrap();
        let request = rx.try_recv().expect("the queued request");
        let answer = Answer {
            done: Some(request.done),
            queue: queue.clone(),
        };
        drop(answer);
        assert_eq!(*delivered.lock().unwrap(), Some(None));
        assert!(queue.show(options, |_| {}));
    }

    #[test]
    fn delivering_a_picked_path_reports_it_once_and_unblocks() {
        let queue = FileDialogQueue::new();
        let options = FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: None,
            file_name: None,
            extensions: &[],
            button_label: None,
        };
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        assert!(queue.show(options, move |path| {
            seen.lock().unwrap().push(path);
        }));
        let mut rx = queue.take_rx().unwrap();
        let request = rx.try_recv().expect("the queued request");
        let answer = Answer {
            done: Some(request.done),
            queue: queue.clone(),
        };
        answer.deliver(Some(PathBuf::from("/tmp/picked.txt")));
        assert_eq!(
            *calls.lock().unwrap(),
            vec![Some(PathBuf::from("/tmp/picked.txt"))]
        );
        assert!(queue.show(options, |_| {}));
    }
}
