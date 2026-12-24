# Nibloom platform notes

## Threads

NSH runs the platform's main loop on the main thread and the app's Rust code on
an engine thread. Winc's `winc_app::run` sets up its state on the main thread
and calls `EventLoop::run_app`; the winit shim turns that into
`platform::run_app`, which keeps the main thread in NSH's loop. The app root
(`src/lib.rs`) spawns the pump task that drives Winc's `ApplicationHandler` on
the engine thread, where NSH text measurement and canvas drawing are
available. Events from NSH input handlers and from Winc's own background
threads reach the pump through channels; frames go the other way to the
window's canvas.

Winc's entry point marks the thread it runs on as the UI thread, which must
not wait for a remote host's reply (`winc_backend::remote::forbid_blocking`).
That flag is per thread, and here the UI thread is the engine thread, so the
app root (`src/lib.rs`) sets it there too. Without it, work on remote files
runs inline on the engine thread and the window stops responding until the
host answers.

## Screen capture

On Windows and macOS, Settings → General → Window → Limit Screen Capture asks
the system to exclude editor windows from screenshots and recordings. It is
off by default. The setting (`editor.protectWindowContent`) applies to open
windows and persists across restarts.

Check the result in the tool you use before sharing your screen. On macOS 27,
`screencapture` omitted the protected windows, but FFmpeg's AVFoundation screen
recording still showed them. This setting does not protect files on disk.

## File drops

Files and folders dragged from Explorer on Windows arrive through NSH's OLE
drop target as local `file:` URLs. The winit shim converts each URL into an
absolute native path before emitting `DroppedFile`, so Winc receives `C:\...`
rather than `/C:/...`. Encoded names, spaces, Chinese names, folders and
multiple dropped items are preserved in order, and the same conversion applies
to POSIX paths on Linux and macOS. The shim accepts only local `file:` URLs
(empty host or `localhost`); web links, other schemes, remote hosts and
malformed URLs are ignored.

## Font features

Nibloom reads Winc's `editor.fontFeatures` and `terminal.fontFeatures` settings,
but the NSH canvas cannot apply custom OpenType features. Changing those settings
does not change glyphs in the editor or terminal.

## macOS

Winc's macOS code calls AppKit directly, and AppKit requires the main thread,
so on macOS Winc's handler, text measurement and canvas recording run there.
NSH's runtime, windows and presentation stay on the engine thread; the winit
shim passes bounded batches of events from the engine to the main thread, and
the cpui-render shim measures through NSH's own CoreText engine on the main
thread. Linux and Windows run Winc's handler on the engine thread.

On the first dispatch the winit shim reclasses NSH's application delegate as
`WinitApplicationDelegate` and removes NSH's default Edit and Window menus, so
that Winc's menu bar and quit handling attach. A generic app using this shim
gets the same treatment.

Winc's macOS file panel (`macos::dialogs::show_panel`) does not need the
`NSWindow`. It queues a dialog request on the main thread, and the window's
engine task awaits NSH's `file_dialog()` and reports the picked path, or `None`
when cancelled, back through `UserEvent::Picked`. Filters, the starting
directory, the save file name and the localized confirm label map onto NSH's
dialog; one panel can be outstanding per window, as with Winc's attached-sheet
check. Opening files and folders and saving all use NSH's system panels.

Known limitations:

- There is no raw window handle. Features that need the `NSWindow` or `NSView`
  (the native text-input hook, display link, native sheets, window tweaks) take
  Winc's fallback paths; file dialogs go through NSH's `file_dialog()` instead.
- Winc's hooks that run before `EventLoop::run_app` (Finder file-open,
  key-equivalent localization) do not find the app delegate yet.
- Extra windows are queued to the engine thread and have not been run on a Mac.
- Files cannot be dragged out of the window, the frame is not synchronized with
  the display link, and the accessibility selection is not exposed.

## Input method

Each window carries a transparent focusable view positioned at the winit IME
cursor area and focused only while Winc allows IME. It listens with NSH's
`on_text_input` and `on_composition_change`, which deliver committed text and
the input method's composition as winit `Ime::Commit` and `Ime::Preedit`; there
is no native `Input` overlay or text diffing. NSH places the platform candidate
window at the focused view's top-left, so the view moves with the cursor on
Windows and macOS, and Linux uses the view origin by default. While the view is
focused, named keys and modified character keys are forwarded as synthetic key
events built from the US layout, with an immediate release and `repeat: false`,
and unmodified character keys arrive as `Ime::Commit`. A modified character
that a layout would type (AltGr, Option) is taken as a shortcut. On Linux,
`Ctrl+Shift+U` stays with GTK's input method so it can compose a Unicode
character instead of triggering Winc's Toggle Case shortcut. Winc's Windows
code input never passes through NSH's native `Input`, so NSH's default
autocorrection does not alter it.
