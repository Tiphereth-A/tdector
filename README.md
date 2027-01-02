# tdector

[Try online](https://tdector.tifa-233.com/)

A tool for assisted text decryption and translation, with desktop, browser, headless command-line and MCP interfaces.

[![Epigraph](sample/epigraph.png)](https://store.steampowered.com/app/2789770/Epigraph/)

> From [Epigraph](https://store.steampowered.com/app/2789770/Epigraph/)

[![Ginger](sample/ginger.png)](https://store.steampowered.com/app/3418910/Ginger/)

> From [Ginger](https://store.steampowered.com/app/3418910/Ginger/)

## Features

### Core Functionality
- **Import & Segmentation**: Import text files and segment them into tokens (character-based or word-based) for detailed linguistic analysis.
- **Glossing & Annotation**: Add glosses (meanings/definitions) to individual tokens with persistent vocabulary tracking across the entire project.
- **Translation**: Translate complete text segments with context-aware annotations and comments.
- **Vocabulary Management**: Maintains a project-wide vocabulary map with automatic deduplication, reducing file size while preserving definitions across segments.

### Advanced Analysis
- **TF-IDF Similarity Search**: Find similar tokens and text segments using TF-IDF analysis with incremental caching for performance.
- **Full-Text Filtering**: Filter and search segments with real-time updates and multiple sort modes (by index or frequency).
- **Word Formation Rules**: Create and apply custom word formation rules (derivation, inflection, nonmorphological) using Rhai scripting:
  - Transform words based on pattern rules
  - Preview transformations before applying
  - Build vocabulary connections between related forms
- **Context Menus**: Right-click on words or segments to access quick actions:
  - Add/edit definitions and references
  - View similar segments (desktop only)
  - Apply word formation rules
  - Copy words, assign individual occurrences and merge duplicate words
  - Add comments and annotations

### UI Features
- **Multiple Popup Types**:
  - **Show Definition** lists only matching dictionary headwords. **Show References** lists every matching sentence and dictionary item, including matches inside definitions.
  - Similarity popups showing related segments
  - Pinned popups for persistent reference
  - Comment annotations for both words and segments
- **Custom Font Support**: Load custom fonts for special scripts and writing systems.
- **Pagination**: Navigate through large projects with customizable page size.
- **Real-Time Updates**: All changes update caches incrementally for responsive performance.

### Export & Storage
- **Typst Export**: Export annotated projects to Typst format for professional typesetting and interlinear glossing suitable for academic publications.
- **JSON Project Files**: Projects store word IDs, comments and immediate parent relationships.
- **Shared Application API**: Validated editing commands, project sessions, and queries independent of the GUI.
- **Command-Line Interface**: Query, edit, validate, batch, and export projects from scripts, with versioned JSON reports and atomic file saves.
- **MCP Server**: Connect an MCP host to one project for bounded queries, revision-checked annotation batches, previews, and explicit saves; read-only by default.

## Usage

### Building and Using the CLI

Build only the headless `tdector` binary, or run its help directly through Cargo:

```bash
cargo build --locked --release -p tdector-cli
cargo run --locked --release -p tdector-cli -- --help
```

The executable is `target/release/tdector` (`tdector.exe` on Windows). The following examples assume it is on your `PATH`.

When several roots share a spelling, use the persistent `word_id` from `vocab list` or `vocab search`. For example, `tdector -p project.json vocab set bank --word-id 42 --text "financial institution" --in-place` edits only word 42. The editor's `#2` is a display number that can change after a merge.

Choose **File → New Project...** to select a TXT file of sentences, a TXT file of dictionary items, or both in either order. Each preview counts nonblank lines. Click a line or type test text to see the highlighted tokens separated by `␣` (U+2423). The word-based tokenizer is selected by default. The two built-in scripts are read-only. Choose **Custom Script** to edit the Rhai code. Click **Create project** to apply the tokenizer to both files, or **Cancel** to discard the draft.

Each dictionary line needs a nonblank first token as its keyword. A keyword alone is valid. When you import several definitions of the same keyword, the first keeps the original word and each later definition gets a separate copy. For example, importing `bank river` and `bank money` creates `bank #1` and `bank #2`. Occurrences in sentences and definition text keep using the first copy until you reassign them. Each copy can have its own gloss, comment and formation rule. Editing the gloss on `bank #2` updates every occurrence assigned to that copy and leaves `bank #1` unchanged.

Version 4 stores each meaning in `words[].gloss` alongside the word ID. The two entries for `bank` can look like this.

```json
[
  {"id": 7, "spelling": "bank", "gloss": "river edge", "comment": "", "formation": null},
  {"id": 42, "spelling": "bank", "gloss": "financial institution", "comment": "", "formation": null}
]
```

JSON stores the keyword ID in `dictionary[].keyword` and the definition tokens in `items[].words`. Merging keeps the destination word's gloss and comment, including empty values. A derived word displays the gloss of its root. Removing its formation rule restores its own gloss.

Use `tdector new` or `tdector gui new` with `--sentences FILE`, `--dictionary FILE`, or both. Both commands require `--tokenizer`. Pass `whitespace`, `character`, or the path to a Rhai script. Project JSON stores the exact script in the top-level `tokenizer` string.

New projects start fresh. To reuse vocabulary, word comments and formation rules, select **Keep vocabulary, word comments and formation rules from the current project** or pass `--replace-text` to `tdector gui new`. For headless replacement, use `tdector --project BASE.json new --replace-text` with your inputs and save options. Replacement text reuses an existing word and its formation when its spelling identifies exactly one ID. Ambiguous spellings get a fresh root for the new occurrences. Use **Assign to Existing Word** to choose an older ID. At least one line must produce a nonblank token across both files.

**Project compatibility.** Saves and JSON exports use version 4. You can still open versions 1, 2 and 3. Migration runs their formation rules to recover derived spellings. When several definitions share a keyword, the first keeps the original word and each additional definition gets a copy with the same gloss, comment and parent link. Version 4 reopens those spellings exactly as saved, even if a rule would produce a different result today. To keep a copy that opens in an older app, save the upgraded project to a new file.

**Word copies.** The editor shows a number only when a spelling has multiple copies. In the Ginger sample, `ginger` and `kevin` each have two dictionary definitions. Their first occurrences show `ginger #1` and `kevin #1`. Copying either creates a third copy of that spelling. The word `du` has one definition and shows no number until you copy it. Merging copies closes gaps in the numbers. When only one copy remains, its number disappears.

The GUI lists dictionary items after normal sentences, numbered `[D1]`, `[D2]`, and so on. Sentence similarity ignores the dictionary keyword. References still include it, as well as occurrences in definitions and ordinary sentences. Merging two keyword IDs groups their meanings together immediately. Check the edit's `moved_segments` result for any changed IDs.

The [Ginger tokenizer](sample/ginger.rhai) reproduces the token boundaries and lookups in [ginger.json](sample/ginger.json). Open the JSON to see the translations, comments and formation rules. For example, dictionary rows D42 and D43 show the two definitions of `akudep` as `akudep #1` and `akudep #2`.

```bash
tdector new --sentences sample/ginger.txt --dictionary sample/ginger-dict.txt --tokenizer sample/ginger.rhai --name Example -o project.json
tdector -p project.json info --json
tdector -p project.json segment list --limit 10
tdector -p project.json segment show D1 --json
tdector -p project.json segment translate S1 --text "A translated segment" --in-place
tdector -p project.json comment set S1 --text "Review this passage" --dry-run --json
tdector -p project.json export typst -o project.typ
tdector -p project.json batch edits.json --in-place --json
```

For the batch example, `edits.json` contains a versioned list of commands:

```json
{
  "schema_version": 2,
  "commands": [
    { "op": "set_gloss", "word": "cat", "meaning": "animal" },
    { "op": "set_translation", "segment_id": "S1", "translation": "A revised segment" }
  ]
}
```

Project queries require an explicit `--project` path. Every edit requires exactly one of `--output FILE`, `--in-place`, or `--dry-run`. Existing separate output files require `--overwrite`; editing the input file requires `--in-place`. Saves stage a complete result beside the destination before atomic replacement, and a failed batch leaves the destination unchanged. An in-place save rejects changes observed in the source since it was loaded; it assumes one writer per project.

Use the displayed row ID without brackets. For example, `S1` selects the first sentence and `D1` selects the first dictionary meaning. The CLI, GUI control, batch JSON and MCP all require these IDs. Use `segment_id` in JSON. Bare numbers, `--segment` and `segment_index` are rejected. Token and rule indices stay zero-based.

Use `--project -` for project JSON on stdin, or `--output -` for a saved project on stdout. Only one input can consume stdin. `--json` produces a versioned report and cannot be combined with a project or export artifact on stdout. Text inputs use UTF-8 and accept one leading BOM.

See [the CLI reference](docs/cli-design.md) for all commands, batch request schemas, script behavior, exit codes, and persistence guarantees.

### Controlling a Desktop Session from the CLI

In a running GUI session, `tdector gui new --dictionary sample/ginger-dict.txt --tokenizer sample/ginger.rhai` creates a dictionary-only project. Add `--review` to inspect the files and tokenizer in the New Project dialog before committing.

Build the optional native GUI-control executable in its own output directory on Windows, macOS, or Linux.

```text
cargo build --locked --release -p tdector-cli --features gui-control --target-dir target/gui-control
```

On macOS or Linux, use a Bash-compatible shell. These examples use Python 3 to read the CLI's JSON replies:

```bash
tdector=./target/gui-control/release/tdector
started=$("$tdector" gui start --project sample/ginger.json --json)
export TDECTOR_GUI_SESSION=$(printf '%s' "$started" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"]["session"])')
main=$(printf '%s' "$started" | python3 -c 'import json,sys; print(json.load(sys.stdin)["data"]["main_handle"])')
"$tdector" gui set "$main" filter --value 'k.'
"$tdector" gui set "$main" sort --value length-asc
"$tdector" gui open references --word subteta --pinned --json
"$tdector" gui windows --json
"$tdector" gui repl
```

On Windows, the equivalent PowerShell example is:

```powershell
$tdector = './target/gui-control/release/tdector.exe'
$started = & $tdector gui start --project sample/ginger.json --json | ConvertFrom-Json
$env:TDECTOR_GUI_SESSION = $started.data.session
$main = $started.data.main_handle
& $tdector gui set $main filter --value 'k.'
& $tdector gui set $main sort --value length-asc
$opened = & $tdector gui open references --word subteta --pinned --json | ConvertFrom-Json
& $tdector gui move $opened.data.handle --x 850 --y 120
& $tdector gui inspect $opened.data.handle --json
& $tdector gui repl
```

Each launched session keeps running across shell commands. The REPL accepts the same commands without the `tdector gui` prefix; `exit` detaches and `quit` requests GUI shutdown. Inspect a window to discover its controls, values, actions, and scroll areas. Project edits stay in memory until `gui save`; comment and rule drafts first require their advertised commit action. See the [GUI-control reference](docs/gui-control.md) for session and handle lifetimes, geometry, quoting, and platform capabilities.

To regenerate both screenshots above, run [sample/generate_screenshots.py](sample/generate_screenshots.py). It requires Python 3.9 or later, uses only the standard library, and closes each GUI session after capture.

On macOS or Linux:

```bash
python3 sample/generate_screenshots.py --tdector ./target/gui-control/release/tdector
```

On Windows with the Python launcher:

```powershell
py -3 sample/generate_screenshots.py --tdector ./target/gui-control/release/tdector.exe
```

Use `python` instead of `py -3` if that is how Python is installed. Omit `--tdector` when the GUI-enabled executable is on `PATH`. The generator locates the sample files relative to its own location and replaces both PNGs after both captures succeed. It leaves the sample projects unchanged; Ginger's new-rule editor remains an uncommitted draft.

A working graphical desktop is required. Font rendering, DPI, and exact pixel positions can differ across platforms. See the [sample instructions](sample/README.md#regenerate-screenshots) for build and regeneration commands and the [GUI-control guide](docs/gui-control.md#readme-reproduction) for display constraints and composition details.

### Connecting an MCP Host

Build the native stdio server and select one existing project:

```bash
cargo build --locked --release -p tdector-mcp
tdector-mcp --project /absolute/path/project.json
```

Configure your MCP host to launch `target/release/tdector-mcp` (`tdector-mcp.exe` on Windows) with those arguments. Add `--write` to enable in-memory gloss, translation, and comment batches plus explicit saves. Edits remain unsaved until `project_save`; closing the process discards them. The process owns an independent session and does not synchronize a project open in the GUI.

Read [the MCP reference](docs/mcp.md) for a host configuration example, tool semantics, revision handling, configured limits, and error recovery.

### Building the Desktop Application

```bash
cargo build --locked --release -p tdector-gui
```

The desktop executable remains `tdector-gui` (`tdector-gui.exe` on Windows). Native releases contain `tdector-gui-<target>`, the default headless `tdector-<target>`, the optional `tdector-gui-control-<target>`, and `tdector-mcp-<target>` (with `.exe` on Windows). The GUI-control artifact is the CLI with `gui-control` enabled and can run both headless commands and controlled desktop sessions. Ordinary desktop launches do not start a control listener.

### Building for Web

Build the WASM binary and run a development server:

```bash
trunk serve
```

This starts a local development server at `http://localhost:8080` with hot-reload support.

### Building Web Release

```bash
trunk build --release
```

The optimized WASM application will be in the `dist/` directory, ready for deployment to any static hosting service.
