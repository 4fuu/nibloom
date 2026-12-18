# Terminal spike

Two ways to put one terminal emulator behind NSH's `Terminal` view, both
running a real shell:

- **Route A** (`mode="pty"`): Rust opens a pseudo-terminal with
  `portable-pty`, starts the user's shell, and streams raw bytes into NSH's
  built-in `VtEmulator`. `onData` (user input and NSH emulator replies) is
  written back to the pty; `onResize` resizes it. Nothing from Winc's emulator
  is used.
- **Route B** (`mode="winc"`): Rust starts Winc's `winc-pty` helper with
  `winc_pty::client::Client` and implements NSH's `TerminalEmulator` trait over
  the frames and history the helper sends. The helper owns the pty and Winc's
  emulator; NSH's view draws the converted lines.

`App.tsx` switches between the two routes; `ext/terminal-native` holds the
Rust component and both backends.

## Running

Route A needs nothing extra:

```sh
nsh check
nsh run
```

Route B needs Winc's helper binary (built from the pinned Winc revision):

```sh
scripts/build-winc-pty.sh          # builds the helper into target/ and assets/
nsh test                           # cargo test + App.test.tsx
```

`helper_path()` looks for `WINC_PTY`, a `winc-pty` next to the executable, a
packaged asset under `nsh/assets/@terminal-native/winc-pty`, then (in debug
builds) `ext/terminal-native/target/winc-pty` and
`ext/terminal-native/assets/winc-pty`. A packaged asset without its executable
bit is copied to the app's cache directory with `0755` before it is started.

## Tests

`ext/terminal-native/tests/shell.rs` runs real shells on both routes and checks:
`test -t 0`, resizing and `stty size`, wide Unicode and cursor-position query
replies, `less` on `fixtures/alt-screen.txt` restoring the primary screen,
Ctrl-C interrupting `sleep`, scrollback retaining lines, and closing a terminal
leaving no shell/job process. Route B also exercises the helper's command
blocks with shell integration, OSC 8 links, OSC 7501 status, Kitty graphics,
OSC 52 clipboard, OSC 7 directory reports and output recording.

`App.test.tsx` drives the actual component through `nsh test`: typing in the
shell on both routes, Unicode rows, title events, Ctrl-C through the Terminal's
key handling, exit codes and switching routes.
