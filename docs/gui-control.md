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

`gui start` reports `protocol_version` 3. Upgrade the CLI and GUI host together. Version 3 changes `remove` to detach a word while keeping its spelling and children. A version mismatch returns `protocol_mismatch` before the host dispatches a command. The session locator format is unchanged.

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
| `windows` | Discover open windows, dialogs, and context menus. |
| `open KIND [ID] [--word WORD] [--token N] [--pinned]` | Open a view or return its existing matching handle. |
| `inspect HANDLE` | Read target, geometry, controls, current values, and actions. |
| `move HANDLE --x X --y Y` | Move the main window or an internal view. |
| `resize HANDLE --width W --height H` | Resize a resizable window; inspect the resulting constraints. |
| `focus HANDLE [--control CONTROL]` | Raise a window and optionally focus a control. |
| `scroll HANDLE --area AREA --x X --y Y` | Request a named scroll area's offset. |
| `get HANDLE CONTROL` | Read the current immediate value or draft. |
| `set HANDLE CONTROL --value VALUE` | Set a typed control; text also accepts `--value-file FILE|-` or `--clear`. |
| `invoke HANDLE ACTION` | Run an advertised action. |
| `close HANDLE` | Close a popup or request shutdown of the main window. |
| `load FILE` | Replace the live project from an explicit path. |
| `new [--sentences FILE] [--dictionary FILE] --tokenizer TOKENIZER [--replace-text] [--review]` | Create a project from one or both files. Add `--replace-text` to retain vocabulary, word comments and formation rules. Add `--review` to open the prefilled New Project dialog. |
| `font FILE` | Load a sentence font and repaint. |
| `save [--output FILE] [--overwrite]` | Explicitly save the live project. |
| `export typst --output FILE [--overwrite]` | Export the current project. |
| `wait` | Wait for earlier changes to reach a rendered frame. |
| `screenshot --output FILE [--overwrite]` | Save the rendered GUI framebuffer as PNG for visual checks. |
| `quit [--discard]` | Request shutdown; `--discard` explicitly abandons unsaved edits. |

The `new` command replaces the previous GUI `import` command. Use `--tokenizer whitespace`, `--tokenizer character`, or `--tokenizer PATH` for a UTF-8 Rhai script. Paths resolve in the client. The saved JSON contains the tokenizer source, including for built-in tokenizers.

By default, the new project starts without vocabulary, word comments or formation rules from the current project. `--replace-text` keeps those fields and preselects the corresponding checkbox during review. Both modes use the selected text file's name and clear the previous save path. At least one sentence or dictionary line must produce a nonblank token. A dictionary line can contain just a keyword. Empty or whitespace-only keywords are rejected. Repeated keywords get a separate word copy for each definition. Sentence tokens and words inside definitions continue to reference the first copy.

```bash
tdector gui new --sentences sample/ginger.txt --dictionary sample/ginger-dict.txt --tokenizer sample/ginger.rhai --review
```

Without `--review`, the command applies the inputs immediately and reports the row counts. With `--review`, it returns the `import-options` handle. If the current project has unsaved changes, either mode returns a confirmation handle first. Invoke `confirm` to continue with the selected mode or `cancel` to keep the current project. Use `gui save --output FILE` to write the new project.

The directly openable kinds are `definition`, `references`, `similar-segments`, `similar-tokens`, `word-menu`, `segment-menu`, `copy-word`, `assign-word`, `merge-words`, `word-formation`, `formation-chain`, `remove-formation-rule`, `new-formation-rule`, `word-comment`, and `segment-comment`. New Project, Error, and Confirmation dialogs arise from their corresponding actions and can be found with `windows`.

For a popup that targets a row, pass the displayed ID without brackets after the popup kind. For example, `open segment-comment S1` opens the first sentence and `open word-menu D1 --token 0` opens the menu for the first dictionary keyword. Each dictionary meaning has its own ID. Token indices stay zero-based. Both the GUI command and its REPL reject the old `--segment` flag.

For `word-formation`, supply `ID` and `--token N` to initialize a new draft from that token's base word and formation rule. The supplied `--word` must match the token. Mouse-opened formation editors use the clicked token's coordinates. A word-only request requires an unambiguous spelling and also works for a retained word without a gloss or occurrence. If several words have the proposed parent spelling, choose one with `parent-id`. The `parents` scroll area keeps the rule and Apply controls visible.

The `apply` action requires a parent outside the selected word's subtree and a rule that produces the selected spelling. For an identity rule, choose a different word ID with the same spelling. Use **Copy Word** in the editor to create one if needed. When Apply is disabled, `inspect` reports the reason on the action.

If the selected parent is merged into another word while the editor is open, the draft follows the surviving ID. The selected rule and search text stay intact.

Invoking `remove` on `remove-formation-rule` clears the selected word's parent link. Its spelling, comment, children and occurrences stay intact. For example, removing the plural rule from `cats` leaves `cats` as a standalone word. The headless `formation pop` command would change it to `cat`.

The removal confirmation identifies the word in `target.word_id`. If a copy, assignment or merge changes the ID at that occurrence, the confirmation closes and its handle becomes stale. Open a new confirmation to remove the current word's rule.

Use the `segment_id` string from list and lookup results as the positional ID. For windows that target a specific row, `windows` and `inspect` also return that string in `target.segment_id`. The main window lists these IDs in `displayed_segments`. The JSON protocol requires `segment_id` for row targets and rejects numeric IDs, `segment` and `segment_index`.

### Copy, assign and merge words

The GUI numbers copies of each spelling in ascending word ID order. These labels appear only for spellings with multiple word records and can change after a merge. For `parent-id` and `other-id`, use the persistent ID in the choice's `value` field. For example, in the bundled Ginger project, `akudep #2` has `value` 1210.

Invoke a word menu action or open its dialog directly, for example `tdector gui open merge-words S1 --token 2`. Both return a dialog handle. Only one of these dialogs can be open at a time. Use `inspect HANDLE` to check `target.word_id`, then `invoke HANDLE confirm` to commit or `invoke HANDLE cancel` to discard the draft. A change of word ID at the selected occurrence invalidates both the old menu handle and any pending confirmation for that word.

| Action or dialog | Effect of confirming |
| --- | --- |
| `copy-word` | Create an independent ID with a copy of the gloss, comment and parent link, and assign this occurrence to it. |
| `assign-word` | Move only this occurrence to the chosen ID. Both words keep their glosses, comments and children. |
| `merge-words` | Move all source occurrences and direct children to the destination. Discard the source ID and its annotations. The destination keeps its own formation, gloss and comment, even if empty. |

Assign and merge require another ID with the same spelling. Choose it with `set HANDLE other-id --value ID`. The `candidates` area scrolls through the choices. In a merge, the clicked word starts as the source. Use `invoke HANDLE swap` to reverse the direction. Inspect `results.source_id`, `destination_id`, `occurrences`, `children`, `gloss`, `discards_gloss`, `comment` and `discards_comment` before confirming. The `comment` area shows the surviving comment. A merge into a descendant disables confirmation and reports the reason.

## Handles, controls, and edits

Handles are opaque application identifiers. Moving, resizing, focusing, or pinning preserves a handle. Closing invalidates it permanently. Reopening gets a new handle. The main handle survives project replacement; project-specific views and control identifiers do not. Controls that address project data include the project generation, so stale identifiers fail instead of silently editing replacement data. Discover current controls using `inspect` after loading or importing.

When a formation edit brings previously separated meanings of a keyword together, dictionary positions change immediately. The `invoke` result includes `moved_segments` mapping each affected old ID to its new ID, just like the headless formation command. Open comment drafts and similarity views follow the same meanings. The GUI advances the control generation and invalidates handles for moved targets. Use `windows` and `inspect` to get current handles, row IDs and controls before editing again.

Ordinary dialogs are singletons. Opening the same kind and target returns the existing handle without resetting the draft. A different target in an occupied singleton returns `already_open` and the existing handle. Close that view or pin it where supported before opening another target. Pinned definition, reference, and segment-similarity views can coexist. Mouse-opened views participate in the same discovery and lifecycle.

Word-comment inspection exposes the owner in `target.comment_target.word_id` alongside the word and kind. Different IDs retain independent comments even when the spelling and formation match. After a formation change switches the same ID between `formatted_word` and `base_word`, reopen the comment to get its updated handle and continue the existing draft. Transient word and segment context menus retarget on mouse right-click. Changing the target invalidates the previous menu handle. Direct control `open` requests retain the singleton behavior above.

An untouched word-comment editor follows the token that opened it. After a merge it shows the surviving word's comment. A change of owner gives the editor a new handle. If the stored comment or owner changes while you have unsaved edits, the editor keeps your draft and disables Save. The `save` action in `inspect` includes a `reason`, and invoking it returns `action_disabled`. Copy the draft before closing and reopening the editor to review the current comment.

`inspect` supplies control types, enum choices, read-only/disabled state, and commit behavior. Use those returned identifiers and choices rather than treating displayed labels or egui widget IDs as an API. Project fields use generation-qualified identifiers, for example `gN:segment:S1:translation`; obtain `N` and the full identifier from the current inspection. The main `page` control is zero-based; the `jump` draft uses one-based page numbers and takes effect when the `jump` action is invoked.

| Surface | Behavior |
| --- | --- |
| Main filter, all 12 sort modes, page size/current page, jump navigation, theme | Presentation changes apply immediately and do not dirty the project. Translated count includes each token whose current root has a nonblank gloss. |
| Segment translation and editable base-token gloss | Changes apply immediately and stay unsaved. Gloss edits affect all occurrences of the selected word ID. Derived glosses display the current root by ID and are read-only. |
| Definition, reference, and similarity results | Displayed results and annotations are read-only; supported views expose pinning and scrolling. |
| Word/segment comment | Edits change a draft; Save commits and Cancel/close discards it. |
| Apply formation rule | Base word, search, and selected rule update the preview; Apply commits. |
| New formation rule | Description, type, script, and test word update a draft and preview; Create commits. |
| Formation chain/removal | Chain inspection is read-only; removal requires the advertised confirmation action. |
| New Project | Set `replace-text` to `true` or `false` to control whether to keep vocabulary, word comments and formation rules. Set `tokenizer` to `word-based` (default), `character-based`, or `custom-script`. Only the custom script is editable. The `preview` updates as `script` or `test-text` changes. Invoke `apply` to import both inputs or `cancel` to discard them. |
| Context menus, Error, Confirmation | Invoke the same available operations as the visible UI. |

The `import-options` handle stays open across tokenizer changes. Its inspection results include nonblank sentence and dictionary line counts, `preview_separators`, `preview_leading_separator` and any preview error. The `test` action returns words in `preview` with separate `separators` and `leading_separator` fields. Keys in `separators` are zero-based word indices. Row text uses each separator verbatim, including spaces. A missing separator between words defaults to one space. The `word-based` and `character-based` actions still import immediately. The `custom-script` action selects that mode and returns the same handle.

Unavailable actions return `action_disabled`; writes to derived or otherwise read-only values return `read_only_control`. Closing a dirty main window returns `closed: false` with a confirmation handle. Invoke the advertised confirmation/cancellation action on that handle; it is associated with the pending operation. A successful shutdown replies before terminating the host.

Direct file paths remove the need to automate OS file pickers. Controlled project saves use native atomic replacement and conflict checks and acknowledge the exact saved snapshot only after success. As with headless CLI and MCP saves, use one writer per project; these checks are not interprocess locking. Project edits never autosave. GUI handles, layout, and session locators stay outside project JSON.

## Geometry and rendering

| Item | Units and origin |
| --- | --- |
| Main position | Outer-window top-left in desktop logical coordinates. |
| Main size | Client-area width and height. |
| Internal position | Top-left in egui points relative to the main viewport. |
| Internal size | Content width and height; inspect also returns observed outer bounds. |

Requested and observed geometry can differ because of display limits and content minimum sizes. Open/move/resize changes may need a rendered frame; call `wait`, then `inspect` to compare the actual result. Value changes can be acknowledged before their frame is drawn. Focus and scrolling are one-time requests, allowing normal mouse interaction afterward. Opening or focusing restores a minimized main window.

Capabilities are reported by `status`. Native outer-window movement is unsupported on Wayland and returns `unsupported_operation`; internal views remain movable. Windows, macOS, and Linux/X11 use the native backend's supported positioning. Window decorations, font rasterization, DPI, and minimum sizes vary by platform; do not compare exact screenshot pixels across those environments.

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
