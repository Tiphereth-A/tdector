# Application and adapter boundaries

The desktop, browser, command-line, and MCP interfaces share a headless `tdector-app::Session`. Each headless CLI invocation owns one session until it exits. With the optional native `gui-control` feature, the CLI can also connect to a long-lived GUI host. The MCP server owns a long-lived session on a dedicated worker thread and calls this application API directly. Native persistence is shared by the CLI, controlled GUI, and MCP.

## Crates

| Crate | Owns |
| --- | --- |
| `tdector-core` | Runtime `Project`, `Segment`, and `Token` models, indices, filtering, sorting, and cache types |
| `tdector-eval` | Rhai rules, evaluator execution, compilation caches, and evaluation errors |
| `tdector-file` | Saved-format DTOs, migration, JSON conversion, and Typst generation |
| `tdector-text` | Tokenization orchestration, text metrics, and similarity algorithms |
| `tdector-app` | Sessions, validated commands, queries, revisions, cache invalidation, and reusable API request/response types |
| `tdector-io` | Native UTF-8 decoding, file identities, bounded project bindings, conflict checks, and atomic file replacement |
| `tdector-cli` | The `tdector` binary: argument parsing, stdin/stdout handling, persistence policy, text/JSON reports, and exit codes |
| `tdector-mcp` | The `tdector-mcp` binary: stdio protocol, generated schemas, bounded request queue, session envelopes, worker ownership, and launch-bound persistence policy |
| `tdector-gui` | Widgets, drafts, popup state, fonts, and the platform/controller adapters |
| `tdector-wasm` | Browser startup and the instance-local before-unload notification |

The runtime models live in core. File conversion depends on core, never the reverse. The app crate composes the reusable libraries without depending on any GUI crate. The GUI's `platform` module owns file dialogs and native/browser execution, and `controller` delivers their results to the application API. Rendering receives immutable project data and emits explicit commands; it cannot borrow the session's project mutably.

The default CLI depends on the application, evaluator, and native I/O crates without linking a GUI. Its argument parser validates option conflicts and counts stdin consumers before reading input. It converts arguments into requests for `tdector_app::api`; that module owns rule selector resolution, coordinate validation, query response types, and the versioned batch request schema. Saved-project JSON remains a separate format owned by `tdector-file`; the runtime project and caches are not serialized as the CLI query schema. The optional `gui-control` dependency adds `tdector-gui` and `shlex` only to native builds. GUI protocol DTOs, handles, lifecycle metadata, widget identifiers, and transport remain in the GUI adapter, outside `tdector-app`.

## Commands and queries

`Session::execute(Command)` validates an edit and returns whether stored data changed. A successful no-op does not change the revision or dirty state. Rejected operations leave the project, revisions, and cached query results intact. Formation changes are committed as a complete operation, including vocabulary, comments, and every affected token occurrence.

A token references one positive word ID and caches its spelling for text rendering. The word table owns glosses, comments and optional immediate parent links. A formation links a parent ID to a one-based position in the append-only rule list. The table indexes spellings for search and permits equal spellings and equal edges. The application validates the rule result and rejects cycles before changing an edge. Removing the edge turns that word into the root of its existing subtree. The CLI's separate `formation pop` text edit redirects occurrences of the selected ID to its parent.

`CopyWord` clones one record and redirects one occurrence. `AssignWord` changes a single occurrence to another ID of the same spelling. `MergeWords` redirects every source occurrence and direct child to the destination. A merge into a descendant would create a cycle and is rejected.

Each gloss and comment belongs to one word ID. A merge discards the source ID and its annotations. The destination keeps its formation, gloss and comment, including empty values. Detaching and popping both retain the original word records and their annotations.

Vocabulary entries are roots. `SetGlossById` edits a specific root. A spelling-only edit requires an unambiguous root and creates one when none exists. The editor, translated count and Typst export follow parent IDs to the current root. Attaching a word preserves its own gloss. Detaching it reveals that gloss again for the word and its descendants.

`project()` provides a read-only domain view. Filtering, lookups, similarity, related words, script previews, and formation-chain queries work without a frame, window, or GUI event loop. Query results have no popup or pointer-coordinate fields. Token annotation queries share base gloss, formation descriptions, inherited display comments, and editable comment ownership across adapters. Lookup snapshots share immutable indexes rather than copying the full maps every frame. Token-text changes have a separate revision so GUI result windows can refresh without recalculating similarity on each translation/comment edit.

The editor labels the first sentence `[S1]` and the first dictionary item `[D1]`. Sentences come first, followed by one row per dictionary meaning. Both CLI modes take the ID without brackets as a positional argument. Batch, MCP and GUI control requests use the same string in `segment_id`. Only the session resolves these IDs to internal row indices.

Token and rule indices remain zero-based. Project replacement or import can change which data an ID or index identifies. MCP requests include a session ID and can require a specific revision. Successful reload rotates that ID and invalidates old indices. Version 4 preserves the order of formation rules on save and reload. Description selectors require an exact, unique match. Ambiguous descriptions return their matching indices so the caller can use a snapshot-local rule index.

## Loading and importing

`load_json` parses, migrates, validates references, and reconstructs the entire candidate before replacing the current project. A successful load starts clean. Invalid references and script failures are returned as errors rather than silently substituting token text. `prepare_load_json` and `commit_load` expose the same candidate/installation boundary for the MCP worker, which checks cancellation, deadlines, and response size before installing a reload. Failed or cancelled preparation retains the live project, revisions, save authority, and caches.

`Session::create_project` validates the tokenizer and tokenizes both inputs before replacing the current project. Each dictionary line that produces tokens needs a nonblank first token. A keyword can have an empty definition. Text errors identify the source line. JSON validation checks the resolved keyword, including any formation steps.

Dictionary text import first groups rows by keyword in first-seen order. Each additional row in a group gets a copy of the keyword, including its gloss, comment and parent link. This leaves sentence tokens and definition text on their original IDs. Loading a version 4 project preserves saved keyword IDs, so copying or merging words survives a round trip.

`Project::group_dictionary_items` keeps meanings of each vocabulary reference together in first-seen order during import, loading and occurrence reassignment. Changing a parent leaves row order intact. Copy, assignment, merge and pop can change keyword IDs and move rows. `Session::execute_with_row_moves` reports the old and new combined indices. The GUI updates draft and search targets and invalidates stale controls. The CLI reports the changed displayed IDs in `moved_segments`. Saving and reopening the edited project preserves the live order.

New projects start with empty vocabulary, word comments, and formation rules. Explicit text replacement (`--replace-text` or the New Project checkbox) retains those fields. The existing `import_text` and `import_texts` methods perform text replacement. Both modes replace the rows and tokenizer source. Blank input, no nonblank tokens, and script failures leave the current project, save binding, and GUI state intact.

Replacement reuses an unambiguous stored word for each spelling. If there are multiple candidates, a new root holds the new occurrences until the editor chooses a specific ID. The project retains words without occurrences, including parents. Only actual occurrences contribute to lookups and similarity.

Version 4 project JSON stores records in `words` with `id`, `spelling`, `gloss`, `comment` and `formation`. A root has a null formation. A derived word stores `parent_id` and `rule_id`. Sentence words, dictionary keywords and definition words reference IDs directly. `last_word_id` prevents reusing a retired ID. When the importer encounters the spelling-keyed `glosses` map from earlier development builds, it copies the old value to matching word records and preserves unbound entries as unused roots. Saving writes only per-word glosses. The optional `tokenizer` string contains the original Rhai source. Loading uses saved references without rerunning the tokenizer.

The importer runs sequential, in-memory migrations through `update_v1`, `update_v2` and `update_v3`, starting at the input version. The version 3 to 4 migration expands the indexed vocabulary. Each original and formatted entry gets its own word ID. The original entry carries its own `meaning` into `gloss`, even if another entry has the same spelling. Shorter chains are expanded first so children can share an explicit parent. Missing intermediate words are materialized. A legacy chain cannot identify which of several identical prefixes was intended, so the first matching prefix supplies the parent. Saving or exporting JSON writes version 4.

After resolving the legacy vocabulary, `update_v3` groups definitions by their original keyword reference in first-seen order. Each extra definition gets a new ID with the same spelling, gloss, comment and immediate parent link. Sentence tokens, tokens in definition text and existing children still reference the original word. Separate keyword references remain independent even if they have the same spelling.

Legacy migration evaluates each formation step to recover the missing spelling. In version 4 the stored spelling is authoritative. Loading validates the IDs, parent and rule references, and absence of cycles without running formation scripts. This keeps a time-dependent result stable across reloads. Applying a new formation still runs its rule and requires the exact selected spelling.

Importing decoded v3 or v4 records clears cached scripts so subsequent evaluation uses the supplied source. Export checks the rule reference of every word, including words with no occurrences.

Rhai tokenizers return `[0, word]` and `[1, separator]` pairs. Only words become tokens. Lookup, similarity, formation rules and gloss editing use those words. The editor, lookup windows, row text and Typst export render separators alongside them.

Each sentence or dictionary item can store a `separators` map. Each key is the zero-based index of the word the separator follows. In dictionary items, index 0 refers to the group's keyword and index 1 to the first word in the definition. Leading punctuation goes in `leading_separator`. Adjacent separators are concatenated in order. Both fields are omitted when empty.

Row text uses each explicit separator verbatim, including its whitespace. An empty string joins the words. A missing key adds one space between consecutive words and nothing after the last word.

## Saving and platform I/O

`save_snapshot()` returns JSON bytes and an opaque `SaveToken`. It does not write a file or mark the session clean. The adapter chooses a path or browser download and, only after success, calls `acknowledge_saved(token)`.

The token identifies the session, project generation, and revision. A completion from another session, an older edit, or a replaced project cannot clear current unsaved changes. Cancellation and I/O failure do not acknowledge the snapshot. Typst export likewise returns text; writing it belongs to the adapter.

The CLI requires an explicit output, in-place save, or dry run for every edit. It serializes completely before staging a file in the destination directory and commits with the platform replacement operation, without deleting the original first. Existing separate outputs require `--overwrite`. Identity checks reject separate outputs that alias the source, including existing hard links. An in-place save compares the source bytes with those originally loaded immediately before commit; observed changes reject the save. This assumes one writer and does not coordinate with a simultaneous GUI writer. A no-op in-place edit does not rewrite the file. Revisions and save tokens stay process-local.

Batch requests are parsed completely, then applied sequentially to the CLI's private session. A command or serialization failure discards that invocation's session and leaves the destination unchanged; a successful batch commits once. This is a file-level guarantee. For the long-lived MCP session, app-owned `prepare_batch` clones runtime project data into private staging state and `commit_batch` installs it only after the complete batch, serialization, response budget, and cancellation checks succeed. A preview drops staging. Preparation works directly on the staged project so it can avoid reloading JSON and running formation scripts. Changed annotation batches advance the content revision once while retaining text-analysis caches; no-op batches preserve revision and dirty state.

MCP binds one existing project at launch and defaults to read-only. `--write` enables in-memory annotations and explicit saves. `tdector-io::BoundProject` retains the canonical pathname, file identity, and exact loaded bytes, including an optional UTF-8 BOM. Save checks this baseline before staging and again before replacement; clean saves check without rewriting. Replacement refreshes the baseline, and only then does the worker acknowledge its save token. A failure in bookkeeping after replacement is reported as committed and stops further edits.

Reload reads a bounded candidate and allows an external file replacement at the same pinned pathname. It rejects detected path redirection and refuses dirty state unless the caller explicitly discards changes. Neither comparison plus rename nor path checks provide interprocess locking or a filesystem sandbox. Separate GUI/CLI/MCP processes remain single-writer workflows.

Artifact output to stdout is generated completely before writing. It cannot share stdout with a report, and `--json` is rejected for that combination. Stream errors can still leave partial artifact bytes in a pipe. Versioned JSON reports distinguish typed domain, script, I/O, and persistence failures; script diagnostics use stderr.

Custom fonts, filenames, popup drafts, filtering input, and pagination are GUI state. Browser unload handling uses a flag associated with that GUI instance; there is no thread-global project dirty flag.

Open and text-import requests capture the current session revision. If the project changes while a browser file read is pending, the adapter rejects that old result and asks the user to retry, preserving the newer project and its unsaved changes.

## Execution ownership

Rhai rules contain `Rc<OnceCell<AST>>`, so a session has a single owner and is not `Send` or `Sync`. MCP constructs and loads the session on a dedicated owner thread; a bounded channel carries owned requests, cancellation flags, and reply channels. Only owned data and error DTOs cross the thread boundary. Identity, revision, write policy, and cancellation are checked when work is dequeued. Protocol initialization and tool discovery do not wait for loading; project calls wait for the real load result rather than observing an empty default session.

The worker applies a scoped evaluator policy with expression/call depth, allocation, cancellation, and deadline bounds, including during initial load and reload. Other adapters retain their existing evaluator defaults. Cancellation is cooperative: after file replacement begins, the worker completes bookkeeping and acknowledges the save. EOF cancels uncommitted work and never autosaves edits.

Evaluator print/debug output is directed away from native stdout so scripts cannot mix diagnostics into CLI machine-readable output. Browser evaluation does not write native protocol output.

## Controlled native sessions

The existing desktop binary and CLI-controlled host use the same native runner. `gui start` spawns the GUI-enabled CLI executable with a hidden host command. Its main thread owns the native event loop, application session, typed dialog drafts, and all egui state. Startup configuration travels through a private parent/child channel; startup reports stay separate from diagnostics. Readiness follows the first frame after requested project/font loading and main-window registration. Ordinary desktop launches do not start a listener; controlled launches disable saved layout restoration.

The host binds authenticated loopback TCP to `127.0.0.1` on an allocated port. Each session has a fresh random capability token and a versioned newline-delimited JSON protocol. Requests are limited to 8 MiB; the pending queue is bounded to 64 entries. Startup and command deadlines default to 30 seconds. The listener decodes owned request data, queues it, requests repaint, and writes replies; it never accesses the non-`Send` Rhai session.

`eframe::App::logic` drains requests in order with bounded work per update, including repaint-driven logic while the native UI is hidden. Rendering records observed geometry separately. Commands execute once despite extra egui layout passes. Expired queued commands are rejected before execution. Once execution has started, a lost reply is an unknown outcome, so the client does not retry mutations automatically. State operations can reply immediately; `gui wait` supplies a render barrier.

GUI lifecycle metadata associates an opaque instance handle with its kind, target, pin state, requested geometry, and observed geometry. Drafts remain in the existing typed UI states. Mouse interactions and control operations share lifecycle and edit actions; rendering's temporary `.take()` of a draft is not a close. Close permanently invalidates a handle, pinning preserves it, and project replacement retains the main handle while invalidating project views and generation-scoped controls.

Internal movement and resizing are pending requests consumed by rendering, so subsequent dragging and resizing remain available. Explicit movement removes centered anchoring. Internal coordinates are egui points relative to the viewport; native position is outer-window desktop logical coordinates and native size is client-area size. Inspection reports actual geometry and platform capabilities. Wayland cannot set native outer position and returns `unsupported_operation`; internal movement remains available.

Control bindings preserve immediate versus draft semantics. Translation and base gloss edits call validated application commands immediately. Comment, formation, and tokenizer fields remain drafts until their UI commit action. Derived annotations and previews are read-only. The GUI command `new` accepts the same input files and tokenizer selector as the headless command. It commits directly unless `--review` requests a prefilled dialog. Both modes retain the selected inputs through unsaved-change confirmation. Successful saves acknowledge their exact snapshot token. Pending dirty-close confirmations remain associated with the actual operation; shutdown replies before exiting.

The CLI and REPL share Clap definitions. `shlex` only tokenizes REPL input; it runs no shell and performs no expansion. The session locator selects and authenticates the long-lived host. EOF and `exit` detach, while `quit` requests shutdown. See [the GUI-control reference](gui-control.md) for public behavior and reproduction scripts.

## Validation

Application tests exercise atomic failures, no-op and revision behavior, independent sessions, formation chains and comments, query freshness, persistence, and stale save completions. File tests preserve the v1 migration fixture and validate malformed references and rule failures. CLI tests cover process arguments, UTF-8 and stream handling, result envelopes, project round trips, formation/comment scope, and failed or conflicting saves. Native I/O tests cover bounded reads, exact byte and identity baselines, reload candidates, repeated saves, staging cleanup, symlink redirection, hard links, and platform replacement failures. MCP process tests exercise protocol initialization, tool discovery, schemas, revision conflicts, annotation transactions, reload/save behavior, and stdout integrity.

The headless CI job checks the default app, CLI, I/O, and MCP graphs for GUI packages. It also keeps MCP dependencies out of the CLI/GUI graphs and native persistence and MCP dependencies out of the app/WASM graphs. Native tests cover both default and GUI-control CLI builds. GUI-enabled tests and separate GUI-control artifact builds use a distinct target directory. Release builds package `tdector-gui`, headless `tdector`, `tdector-gui-control`, and `tdector-mcp` across the Windows/macOS/Linux matrix, including Alpine musl. WASM build validation remains separate and does not enable the native feature.
