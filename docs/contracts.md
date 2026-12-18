# Shared contracts

Every thread builds against these. A change to a contract goes through the
coordinator; do not change one in a branch.

## Identities

- `DocumentId` and `ViewId` are opaque strings minted by the document service.
  One document has one or more views; a split pane is a second view of the same
  document, never a second document.
- `JobId` is an opaque string for one cancellable operation.

## Documents

The document service owns text, history, revision and dirty state. A view only
displays a document and reports what the user did to it.

- A document has a monotonically increasing `revision` (a number). Every change
  to its text produces a new revision.
- An edit batch is `{ baseRevision, changes: [{ range, text }] }`. The service
  applies it only when `baseRevision` is the document's current revision;
  otherwise it rejects the batch and the caller must rebase or drop it. This is
  what keeps a delayed result (a formatter, a rename, a code action) from
  corrupting text the user has since changed.
- A document reports `dirty`, `readOnly`, `language`, `encoding`, `lineEnding`
  and its path. It notifies the UI of every change with the new revision.
- Undo and redo are the service's, grouped as the service decides. A view must
  not keep a history of its own.

## Positions

Every position that crosses between Rust and TSX is `{ line, column }`, both
zero-based, `column` counted in UTF-16 code units, as NSH's `Editor` and the
Language Server Protocol count them. Winc's Unicode scalar offsets and byte
offsets are converted inside Rust, in one place, and nowhere else. An edit
range is `{ start, end }` of such positions against the named revision.

## Paths and resources

A path is either a local absolute path or a remote one written
`ssh://host/absolute/path`. The backend resolves both; feature code never
inspects a path to decide whether it is remote. A resource is `{ path, kind }`,
where `kind` is `"file"`, `"directory"` or `"remote"`.

## Jobs

Anything that can take long (search, LSP requests, Git operations, remote
access, preview rendering) is a job: it is started with a `JobId`, can be
cancelled by it, and reports its outcome once through an event. Nothing polls.
Cancelling or closing the owning resource (a workspace, a document, a terminal)
cancels its jobs, and a result that arrives after cancellation is dropped.

## Commands and focus

- A command has `id`, `title`, optional `keys`, and a `when` context. The
  command registry owns the order: a focused editor's own keys come first, then
  the active panel's commands, then global ones.
- Each feature area registers its commands, panels, settings and keybindings
  through its own entry module. No feature imports another feature's internals.

## Settings and modules

- Settings are a typed schema registered per area (key, type, default, title,
  description). The settings service stores values, persists them, and notifies
  subscribers of the keys they read.
- Modules (Git, terminal, remote, LSP, plugins, preview) are registered by name
  and can be switched off. A module that is off registers no commands, panels
  or jobs.
- The interface language and the theme are settings; every visible string goes
  through the translation function, never a literal in a feature.
