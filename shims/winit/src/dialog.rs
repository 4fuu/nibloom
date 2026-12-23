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
    spec: DialogSpec,
    completion: Completion,
}

struct DialogSpec {
    dialog: nsh_core::file_dialog::FileDialog,
    mode: FileDialogMode,
}

impl DialogSpec {
    fn new(options: FileDialogOptions<'_>) -> Self {
        let mut dialog = nsh_core::element::file_dialog();
        if let Some(label) = options.button_label {
            dialog = dialog.button_label(label);
        }
        if let Some(directory) = options.directory {
            dialog = dialog.directory(directory);
        }
        if options.mode == FileDialogMode::SaveFile {
            if let Some(name) = options.file_name {
                dialog = dialog.file_name(name);
            }
        }
        if options.mode != FileDialogMode::OpenFolder && !options.extensions.is_empty() {
            dialog = dialog.filter(nsh_core::file_dialog::FileFilter::new(
                "Files",
                options.extensions.iter().copied(),
            ));
        }
        Self {
            dialog,
            mode: options.mode,
        }
    }

    #[cfg(target_os = "macos")]
    async fn ask(self) -> Result<Option<PathBuf>, String> {
        match self.mode {
            FileDialogMode::OpenFile => self.dialog.open_file().await,
            FileDialogMode::OpenFolder => self.dialog.open_folder().await,
            FileDialogMode::SaveFile => self.dialog.save_file().await,
        }
    }
}

struct Completion {
    pending: Arc<AtomicBool>,
    done: Option<Done>,
}

impl Completion {
    fn new(pending: Arc<AtomicBool>, done: Done) -> Self {
        Self {
            pending,
            done: Some(done),
        }
    }

    fn complete(mut self, path: Option<PathBuf>) {
        let Some(done) = self.done.take() else {
            return;
        };
        self.pending.store(false, Ordering::Release);
        done(path);
    }

    fn disarm(mut self) {
        if let Some(done) = self.done.take() {
            self.pending.store(false, Ordering::Release);
            drop(done);
        }
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        if let Some(done) = self.done.take() {
            self.pending.store(false, Ordering::Release);
            done(None);
        }
    }
}

pub(crate) struct FileDialogQueue {
    tx: UnboundedSender<FileDialogRequest>,
    rx: Mutex<Option<UnboundedReceiver<FileDialogRequest>>>,
    pending: Arc<AtomicBool>,
}

impl FileDialogQueue {
    pub(crate) fn new() -> Arc<Self> {
        let (tx, rx) = unbounded_channel();
        Arc::new(Self {
            tx,
            rx: Mutex::new(Some(rx)),
            pending: Arc::new(AtomicBool::new(false)),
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
            spec: DialogSpec::new(options),
            completion: Completion::new(self.pending.clone(), Box::new(done)),
        };
        match self.tx.send(request) {
            Ok(()) => true,
            Err(error) => {
                let FileDialogRequest { completion, .. } = error.0;
                completion.disarm();
                false
            }
        }
    }

    pub(crate) fn take_rx(&self) -> Option<UnboundedReceiver<FileDialogRequest>> {
        self.rx
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
}

#[cfg(target_os = "macos")]
pub(crate) async fn run(mut rx: UnboundedReceiver<FileDialogRequest>) {
    while let Some(request) = rx.recv().await {
        let FileDialogRequest { spec, completion } = request;
        let path = match spec.ask().await {
            Ok(path) => path,
            Err(error) => {
                log::debug!("winit-nsh: file dialog failed: {error}");
                None
            }
        };
        completion.complete(path);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use nsh_core::file_dialog::FileFilter;

    fn open_options() -> FileDialogOptions<'static> {
        FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: None,
            file_name: None,
            extensions: &[],
            button_label: None,
        }
    }

    #[test]
    fn save_dialog_keeps_directory_name_filter_and_label() {
        let spec = DialogSpec::new(FileDialogOptions {
            mode: FileDialogMode::SaveFile,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("Note.md"),
            extensions: &["md", "markdown"],
            button_label: Some("Save"),
        });
        assert_eq!(spec.mode, FileDialogMode::SaveFile);
        let dialog = spec.dialog;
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
        let spec = DialogSpec::new(FileDialogOptions {
            mode: FileDialogMode::OpenFile,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("ignored.md"),
            extensions: &["rs", "toml"],
            button_label: Some("Open"),
        });
        assert_eq!(spec.mode, FileDialogMode::OpenFile);
        let dialog = spec.dialog;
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
        let spec = DialogSpec::new(FileDialogOptions {
            mode: FileDialogMode::OpenFolder,
            directory: Some(Path::new("/tmp/docs")),
            file_name: Some("ignored.md"),
            extensions: &["rs"],
            button_label: Some("Open"),
        });
        assert_eq!(spec.mode, FileDialogMode::OpenFolder);
        let dialog = spec.dialog;
        assert_eq!(dialog.directory.as_deref(), Some(Path::new("/tmp/docs")));
        assert_eq!(dialog.file_name, None);
        assert!(dialog.filters.is_empty());
    }

    #[test]
    fn dialog_without_extensions_or_directory_leaves_them_unset() {
        let spec = DialogSpec::new(FileDialogOptions {
            mode: FileDialogMode::SaveFile,
            directory: None,
            file_name: Some("nibloom-settings.json"),
            extensions: &[],
            button_label: None,
        });
        assert_eq!(spec.mode, FileDialogMode::SaveFile);
        let dialog = spec.dialog;
        assert_eq!(dialog.directory, None);
        assert_eq!(dialog.file_name.as_deref(), Some("nibloom-settings.json"));
        assert_eq!(dialog.button_label, None);
        assert!(dialog.filters.is_empty());
    }

    #[test]
    fn a_second_dialog_is_rejected_until_the_first_finishes() {
        let queue = FileDialogQueue::new();
        let mut rx = queue.take_rx().unwrap();
        let options = open_options();
        assert!(queue.show(options, |_| {}));
        assert!(!queue.show(options, |_| {}));
        let request = rx.try_recv().expect("the queued request");
        request.completion.complete(None);
        assert!(queue.show(options, |_| {}));
    }

    #[test]
    fn a_dialog_without_a_receiver_is_rejected_without_a_callback() {
        let queue = FileDialogQueue::new();
        drop(queue.take_rx());
        let calls = Arc::new(Mutex::new(0));
        let seen = calls.clone();
        assert!(!queue.show(open_options(), move |_| {
            *seen.lock().unwrap() += 1;
        }));
        assert_eq!(*calls.lock().unwrap(), 0);
        assert!(!queue.pending.load(Ordering::Acquire));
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
        drop(request.completion);
        assert_eq!(*delivered.lock().unwrap(), Some(None));
        assert!(queue.show(options, |_| {}));
    }

    #[test]
    fn delivering_a_picked_path_reports_it_once_and_unblocks() {
        let queue = FileDialogQueue::new();
        let options = open_options();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        assert!(queue.show(options, move |path| {
            seen.lock().unwrap().push(path);
        }));
        let mut rx = queue.take_rx().unwrap();
        let request = rx.try_recv().expect("the queued request");
        request
            .completion
            .complete(Some(PathBuf::from("/tmp/picked.txt")));
        assert_eq!(
            *calls.lock().unwrap(),
            vec![Some(PathBuf::from("/tmp/picked.txt"))]
        );
        assert!(queue.show(options, |_| {}));
    }

    #[test]
    fn a_callback_can_start_the_next_dialog_without_unblocking_a_third() {
        let queue = FileDialogQueue::new();
        let mut rx = queue.take_rx().unwrap();
        let options = open_options();
        let reentrant = queue.clone();
        let second = Arc::new(Mutex::new(None));
        let seen = second.clone();
        assert!(queue.show(options, move |_| {
            let started = reentrant.show(options, |_| {});
            *seen.lock().unwrap() = Some(started);
        }));
        let first = rx.try_recv().expect("the first request");
        first.completion.complete(Some(PathBuf::from("/tmp/first")));
        assert_eq!(*second.lock().unwrap(), Some(true));
        assert!(!queue.show(options, |_| {}));
        let second_request = rx.try_recv().expect("the second request");
        second_request.completion.complete(None);
        assert!(queue.show(options, |_| {}));
    }

    #[test]
    fn dropping_the_receiver_answers_a_queued_request_and_unblocks() {
        let queue = FileDialogQueue::new();
        let rx = queue.take_rx().unwrap();
        let delivered: Arc<Mutex<Option<Option<PathBuf>>>> = Arc::new(Mutex::new(None));
        let seen = delivered.clone();
        assert!(queue.show(open_options(), move |path| {
            *seen.lock().unwrap() = Some(path);
        }));
        drop(rx);
        assert_eq!(*delivered.lock().unwrap(), Some(None));
        assert!(!queue.pending.load(Ordering::Acquire));
    }
}
