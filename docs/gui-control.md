# Native GUI control

`gui-control` is an opt-in Cargo feature of `tdector-cli`. The default `tdector` executable stays headless. A GUI-enabled executable retains all ordinary CLI commands and adds `tdector gui`; it starts its own GUI host and does not need an installed `tdector-gui` executable.

```text
cargo build --locked --release -p tdector-cli --features gui-control --target-dir target/gui-control
```

The executable is `target/gui-control/release/tdector` (`tdector.exe` on Windows). Separate output directories prevent a GUI-enabled build from overwriting a headless build. Release assets preserve the existing `tdector-<target>` names and add `tdector-gui-control-<target>` with the platform executable suffix.

## Start and connect

On macOS or Linux, using a Bash-compatible shell with the GUI-enabled `tdector` on `PATH`:

```bash
started=$(tdector gui start --project sample/ginger.json --width 1400 --height 1000 --json)
export TDECTOR_GUI_SESSION=$(printf '%s' "$started" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"]["session"])')
main=$(printf '%s' "$started" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"]["main_handle"])')
tdector gui windows --json
tdector gui inspect "$main" --json
```

On Windows, using PowerShell:

```powershell
$started = tdector gui start --project sample/ginger.json --width 1400 --height 1000 --json |
    ConvertFrom-Json
if (-not $started.ok) { throw ($started.error | ConvertTo-Json -Compress) }
$env:TDECTOR_GUI_SESSION = $started.data.session
$main = $started.data.main_handle
tdector gui windows --json
tdector gui inspect $main --json
```

`start` returns only after loading the requested project and font and rendering the initial frame. A controlled session starts with fresh presentation state rather than restoring previous desktop layout. The host survives subsequent commands and REPL disconnection. Only CLI-launched sessions expose this control API; an ordinary desktop or browser session does not listen for requests.

Pass `--session SESSION` to address a specific session; `TDECTOR_GUI_SESSION` is the alternative. Treat the session locator as a capability: it contains the authentication material for that host. Session connection failures, authentication failures, protocol mismatches, and timeouts use exit code `7`. Default startup and command timeouts are 30 seconds; `--timeout SECONDS` accepts a positive number. Both options can appear anywhere after `gui`. Do not automatically retry an edit after a timeout: execution may have begun even if its response was lost.

Each GUI control request or reply can contain up to 8 MiB including its final newline and up to 262,144 JSON values. The count includes the root, each array element, and each object member's value. Text counts as one value regardless of its length. The transport rejects an over-limit frame with `message_too_large`. If the client receives such a frame after sending a command, it reports `outcome_unknown` with `message_too_large` as the cause.

`gui start` reports `protocol_version` 2. Clients and hosts must use the same protocol version. A mismatch returns `protocol_mismatch` before the host dispatches a command. The session locator format is unchanged.

With `--json`, GUI commands use the standard CLI report envelope shown below.

```json
{
  "schema_version": 2,
  "ok": true,
  "data": { "handle": "w-opaque-id", "kind": "word-comment", "reused": false }
}
```

Default output remains human-readable text. GUI commands operate on the host's current project; they do not use the ordinary headless CLI's per-invocation project session or write-mode flags.

## Commands

Use `tdector gui COMMAND --help` for argument details.

| Command | Effect |
| --- | --- |
| `start [--project FILE] [--font FILE] [--width W --height H]` | Launch a host and return its session and main-window handle. |
| `repl` | Attach an interactive prompt. |
| `status` | Inspect the project name, sentence and dictionary item counts, combined segment count, dirty state, generation, and capabilities. |
| `windows` | List the main window, tool tabs, dialogs, and context menus. |
| `open KIND [ID] [--word WORD] [--token N] [--pinned]` | Open a view or select its existing tab and return its handle. |
| `inspect HANDLE` | Read target, geometry, controls, current values, and actions. |
| `move HANDLE --x X --y Y` | Position the main window on a supported desktop. |
| `resize HANDLE --width W --height H` | Resize the main window, a tool pane, or a resizable dialog. |
| `focus HANDLE [--control CONTROL]` | Show the target tab or dialog and optionally focus a control. |
| `scroll HANDLE --area AREA --x X --y Y` | Request a named scroll area's offset. |
| `get HANDLE CONTROL` | Read the current immediate value or draft. |
| `set HANDLE CONTROL --value VALUE` | Set a typed control; text also accepts `--value-file FILE|-` or `--clear`. |
| `invoke HANDLE ACTION` | Run an advertised action. |
| `close HANDLE` | Close a tab, menu, or dialog, or request shutdown of the main window. |
| `load FILE` | Replace the live project from an explicit path. |
| `new [--sentences FILE] [--dictionary FILE] --tokenizer TOKENIZER [--replace-text] [--review]` | Create a project from one or both files. Add `--replace-text` to retain vocabulary, word comments and formation rules. Add `--review` to open the prefilled New Project dialog. |
| `font FILE` | Load a sentence font and repaint. |
| `save [--output FILE] [--overwrite]` | Explicitly save the live project. |
| `export typst --output FILE [--overwrite]` | Export the current project. |
| `wait` | Wait for earlier changes to reach a rendered frame. |
| `screenshot --output FILE [--overwrite]` | Save the rendered GUI framebuffer as PNG. |
| `quit [--discard]` | Request shutdown; `--discard` explicitly abandons unsaved edits. |

The `new` command replaces the previous GUI `import` command. Use `--tokenizer whitespace`, `--tokenizer character`, or `--tokenizer PATH` for a UTF-8 Rhai script. Paths resolve in the client. The saved JSON contains the tokenizer source, including for built-in tokenizers.

By default, the new project starts without vocabulary, word comments or formation rules from the current project. `--replace-text` keeps those fields and preselects the corresponding checkbox during review. Both modes use the selected text file's name and clear the previous save path. At least one sentence or dictionary line must produce a nonblank token. A dictionary line can contain just a keyword. Empty or whitespace-only keywords are rejected.

```bash
tdector gui new --sentences sample/ginger.txt --dictionary sample/ginger-dict.txt --tokenizer sample/ginger.rhai --review
```

Without `--review`, the command applies the inputs immediately and reports the row counts. With `--review`, it returns the `import-options` handle. If the current project has unsaved changes, either mode returns a confirmation handle first. Invoke `confirm` to continue with the selected mode or `cancel` to keep the current project. Use `gui save --output FILE` to write the new project.

The directly openable kinds are `definition`, `references`, `similar-segments`, `similar-tokens`, `word-menu`, `segment-menu`, `word-formation`, `formation-chain`, `remove-formation-rule`, `new-formation-rule`, `word-comment`, and `segment-comment`. New Project, Error, and Confirmation dialogs arise from their corresponding actions and can be found with `windows`.

For a view that targets a row, pass the displayed ID without brackets after its kind. For example, `open segment-comment S1` opens the first sentence and `open word-menu D1 --token 0` opens the menu for the first dictionary keyword. Each dictionary meaning has its own ID. Token indices stay zero-based. Both the GUI command and its REPL reject the old `--segment` flag.

For `word-formation`, supply `ID` and `--token N` to initialize a new draft from that token's base word and formation rule. The supplied `--word` must match the token. Mouse-opened formation editors use the clicked token's coordinates. A word-only request uses the first matching occurrence.

Use the `segment_id` string from list and lookup results as the positional ID. For windows that target a specific row, `windows` and `inspect` also return that string in `target.segment_id`. The main window lists these IDs in `displayed_segments`. The JSON protocol requires `segment_id` for row targets and rejects numeric IDs, `segment` and `segment_index`.

## Handles, controls, and edits

Handles are opaque application identifiers. Moving, resizing, focusing, or pinning preserves a handle. Closing invalidates it permanently. Reopening gets a new handle. The main handle survives project replacement; project-specific views and control identifiers do not. Controls that address project data include the project generation, so stale identifiers fail instead of silently editing replacement data. Discover current controls using `inspect` after loading or importing.

When a formation edit brings previously separated meanings of a keyword together, dictionary positions change immediately. The `invoke` result includes `moved_segments` mapping each affected old ID to its new ID, just like the headless formation command. Open comment drafts and similarity views follow the same meanings. The GUI advances the control generation and invalidates handles for moved targets. Use `windows` and `inspect` to get current handles, row IDs and controls before editing again.

Tabs opened from **View** while waiting for a word or segment appear in `windows` with an empty target (`{}`). You can focus, resize or close them. Selecting a target in the editor or using `open` with a target replaces the waiting handle. This also applies to `open --pinned`. The result takes the waiting tab's place in its current pane. Use `windows` again to discover the populated tab and its controls.

Ordinary dialogs are singletons. Opening the same kind and target returns the existing handle without resetting the draft. A different target in an occupied singleton returns `already_open` and the existing handle. Close that view or pin it where supported before opening another target. Pinned definition, reference, and segment-similarity views can coexist. Mouse-opened views participate in the same discovery and lifecycle.

Word-comment identity includes the full comment target: base-word and derived-word comments remain separate even when their spelling is identical. Inspection exposes this as `target.comment_target` with `kind` (`base_word` or `formatted_word`) and `word`. Transient word and segment context menus retarget on mouse right-click; changing the target invalidates the previous menu handle. Direct control `open` requests retain the singleton behavior above.

`inspect` supplies control types, enum choices, read-only/disabled state, and commit behavior. Use those returned identifiers and choices rather than treating displayed labels or egui widget IDs as an API. Project fields use generation-qualified identifiers, for example `gN:segment:S1:translation`; obtain `N` and the full identifier from the current inspection. The main `page` control is zero-based; the `jump` draft uses one-based page numbers and takes effect when the `jump` action is invoked.

| Surface | Behavior |
| --- | --- |
| Main filter, all 12 sort modes, page size/current page, jump navigation, theme | Presentation changes apply immediately and do not dirty the project. |
| Segment translation and editable base-token gloss | Project changes apply immediately and stay unsaved. Derived glosses are read-only. |
| Definition, reference, and similarity results | Displayed results and annotations are read-only; supported views expose pinning and scrolling. |
| Word/segment comment | Edits change a draft. Save commits it unless there is a conflict. Cancel or close discards the draft. |
| Apply formation rule | Base word, search, and selected rule update the preview; Apply commits. |
| New formation rule | Description, type, script, and test word update a draft and preview; Create commits. |
| Formation chain/removal | Chain inspection is read-only; removal requires the advertised confirmation action. |
| New Project | Set `replace-text` to `true` or `false` to control whether to keep vocabulary, word comments and formation rules. Set `tokenizer` to `word-based` (default), `character-based`, or `custom-script`. Only the custom script is editable. The `preview` updates as `script` or `test-text` changes. Invoke `apply` to import both inputs or `cancel` to discard them. |
| Context menus, Error, Confirmation | Invoke the same available operations as the visible UI. |

If a formation edit brings a word comment draft into conflict with a saved comment, `inspect` exposes the draft as `comment` and the saved text as read-only `saved-comment`. Ordinary `save` is disabled. Invoke `keep-both` to append a nonempty draft after a blank line, `replace` to overwrite the saved text with the draft, or `cancel` to keep the saved text unchanged.

The `import-options` handle stays open across tokenizer changes. Its inspection results include nonblank sentence and dictionary line counts, `preview_separators`, `preview_leading_separator` and any preview error. The `test` action returns words in `preview` with separate `separators` and `leading_separator` fields. Keys in `separators` are zero-based word indices. Row text uses each separator verbatim, including spaces. A missing separator between words defaults to one space. The `word-based` and `character-based` actions still import immediately. The `custom-script` action selects that mode and returns the same handle.

Unavailable actions return `action_disabled`; writes to derived or otherwise read-only values return `read_only_control`. Closing a dirty main window returns `closed: false` with a confirmation handle. Invoke the advertised confirmation/cancellation action on that handle; it is associated with the pending operation. A successful shutdown replies before terminating the host.

Direct file paths remove the need to automate OS file pickers. Controlled project saves use native atomic replacement and conflict checks and acknowledge the exact saved snapshot only after success. As with headless CLI and MCP saves, use one writer per project; these checks are not interprocess locking. Project edits never autosave. GUI handles, layout, and session locators stay outside project JSON.

## Geometry and rendering

All sessions use the same docked workspace. Definitions and similar tokens open on the left, references and similar segments at the bottom, and comments and formation tools on the right. **Remove Formation Rule** opens a separate confirmation dialog. Pinned results keep their own tabs. Use `focus` to reveal a tab in a collapsed pane. Inactive and hidden tabs retain their handles and report `null` geometry after rendering.

For a tool handle, `resize` adjusts the shared divider. Supply both dimensions in egui points. Side panes use the requested outer width and the bottom pane uses the requested outer height. Drag the tab to another edge or use its context menu to change sides. Only the main window accepts `move`. Other handles return `unsupported_operation`.

Populated tool tabs expose the `content` scroll area. Focusing an editor field brings it into view once. Use `scroll HANDLE --area content --x 0 --y 0` to return to the top without changing focus.

| Item | Units and origin |
| --- | --- |
| Main position | Outer-window top-left in desktop logical coordinates. |
| Main size | Client-area width and height. |
| Internal position | Top-left in egui points relative to the main viewport. |
| Internal size | Content width and height. For a tool, the outer bounds include the tab strip. |

Requested and observed geometry can differ because of display limits and content minimum sizes. Open/move/resize changes may need a rendered frame; call `wait`, then `inspect` to compare the actual result. Value changes can be acknowledged before their frame is drawn. Focus and scrolling are one-time requests, allowing normal mouse interaction afterward. Opening or focusing restores a minimized main window.

Capabilities are reported by `status`. On Wayland the main window also returns `unsupported_operation` for `move`. Windows, macOS, and Linux/X11 use the native backend's supported positioning. Window decorations, font rasterization, DPI, and minimum sizes vary by platform; do not compare exact screenshot pixels across those environments.

## Interactive prompt and quoting

```text
tdector gui repl --session SESSION
```

Inside the prompt:

```text
windows
open segment-comment S1
set w-opaque-id comment --value "Check this translation"
get w-opaque-id comment
invoke w-opaque-id save
font 'sample/epigraph.otf'
exit
```

The prompt uses the same Clap commands with `shlex` tokenization on every platform. Single and double quotes group arguments. Use absolute POSIX paths such as `'/home/me/Fonts/epigraph.otf'` or single-quoted Windows paths such as `'C:\Fonts\epigraph.otf'`; the latter preserve backslashes. There is no shell expansion, environment-variable substitution, pipeline, or command execution. Empty quoted text is an empty value. Use a UTF-8 file for multiline text, such as `set HANDLE CONTROL --value-file 'notes/comment.txt'`. Relative paths resolve from the CLI's current working directory.

The REPL reserves stdin for commands and rejects `--value-file -`. Ordinary shell commands can read that value from stdin. `exit` or EOF detaches; `quit` requests GUI shutdown. A session can be reattached from a later prompt or controlled by separate shell commands.

`set --value` parses valid JSON values and otherwise treats its argument as text. For a text field that should contain a number or another JSON literal, encode it as a JSON string (for example `--value '"123"'`) or use `--value-file` to preserve literal text. The screenshot generator encodes values with Python's `json.dumps` and passes argument arrays without a shell.
