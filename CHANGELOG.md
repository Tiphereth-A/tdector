# v0.5.0

## Breaking changes
- Saves and JSON exports now use project format 3. Versions 1 and 2 still open. Save to a new file if you need to keep the original usable in older releases.
- Replace `tdector import` and `tdector gui import` with `tdector new` and `tdector gui new`. Specify `--sentences FILE`, `--dictionary FILE`, or both, plus `--tokenizer` with `whitespace`, `character`, or a Rhai script path.
- Use segment IDs such as `S1` for the first sentence and `D1` for the first dictionary meaning. Replace numeric selectors and `--segment` with positional IDs in CLI and GUI-control commands, and replace `segment_index` with `segment_id` in JSON. Token indices remain zero-based.
- CLI reports, MCP results, and batch requests now use `schema_version` 2. GUI-control clients and hosts must both use protocol version 2.
- Rhai tokenizers must return an array of `[0, word]` and `[1, separator]` pairs. Plain string arrays are no longer accepted.
- Change the workspace license from MIT to MIT + NO CLAUDE (MITNC-1.0).

## Features
- Import sentences and dictionaries together or separately. Repeated headwords add meanings to the same entry. **Show Definition** lists meanings for the selected headword, while **Show References** also finds occurrences in sentences and definitions.
- When a formation edit merges dictionary headwords, use `moved_segments` in the result to find the new IDs of any meanings that changed position.
- Preview tokenization in the New Project dialog and save the tokenizer source with the project. Use `--replace-text` or the matching dialog option to retain vocabulary, word comments, and formation rules.
- Preserve punctuation and word joins in the GUI and Typst exports without giving separators their own glosses. The updated Ginger sample includes a dictionary and a custom tokenizer.

## Fixes
- Preserve text shaping when highlighting search matches and align gloss boxes for derived and plain words.
- Correct glyph order and grammatical mark placement in the Nari font and Epigraph sample.

## CI/Deps
- Update `egui` and `eframe` to 0.38.1, `rmcp` to 3.15.0, and `jsonschema` to 0.66.1.

# v0.4.1

## Fixes
- Limit each GUI-control request or reply to 262,144 JSON values in addition to the existing 8 MiB size limit. Frames over either limit report `message_too_large`.

## CI/Deps
- Use the matching changelog entry for GitHub release notes alongside the platform download table.
- Update the GUI libraries `egui` and `eframe` to 0.37, the file dialog library `rfd` to 0.18, and the MCP SDK `rmcp` to 3.11.

# v0.4.0

## Features
- Add optional native GUI control through `tdector gui`, with persistent desktop sessions, window and control inspection, editing, layout commands, screenshots, and an interactive REPL on Windows, macOS, and Linux.
- Add reproducible sample screenshot generation and document GUI-control setup, commands, and session behavior.

## Fixes
- Export derived tokens to Typst with their base-word gloss and ordered formation descriptions, matching the GUI annotations.
- Handle delayed and fragmented GUI-control requests correctly when accepted sockets inherit nonblocking mode on macOS.

## CI/Deps
- Package a separate GUI-control CLI alongside the desktop app, headless CLI, and MCP server, and add a platform download table to release notes.
- Test the optional GUI-control feature across native release platforms and automate sample screenshot checks.
- Update dependencies and sample fonts, including the Epigraph font source.

# v0.3.1

## CI/Deps
- Reduce unused dependencies.

# v0.3.0

## Features
- Add the read-only-by-default `tdector-mcp` stdio server, with project queries, paginated segment and vocabulary access, word lookup, and Typst exports.
- Add opt-in, revision-checked MCP annotation batches for glosses, translations, and comments, with atomic previews and edits, explicit saves, and reloads that protect unsaved changes. Saves check for observed external file changes before atomic replacement.
- Add configurable MCP limits for project, message, and result sizes, pagination, batches, and queued operations, with scoped Rhai resource limits and cooperative cancellation and deadlines.
- Share native persistence between the CLI and MCP server through `tdector-io`, and expose prepared batch/load operations and optional JSON schemas in the application API.

## CI/Deps
- Package `tdector-mcp` alongside the CLI and desktop executables for native release targets, including Alpine musl.
- Add MCP stdio, checked persistence, prepared transaction, and evaluator-limit tests, and extend dependency checks to keep GUI, MCP, and native persistence dependencies within their intended crate boundaries.
- Generate release notes from commits since the previous release, with commit links and a full changelog comparison.

# v0.2.0

## Breaking changes
- Rename the desktop executable from `tdector` to `tdector-gui`; `tdector` now runs the headless CLI.

## Features
- Add the headless `tdector` CLI alongside `tdector-gui`, with project queries, import, translation and vocabulary editing, comments, formation rules, similarity, and JSON/Typst exports.
- Add versioned JSON reports and batch requests, explicit save destinations, dry runs, atomic file replacement, and detection of observed source changes before in-place saves.
- Expose reusable application request/response types, rule selectors, and batch decoding for CLI and future protocol adapters.
- Split the application into reusable workspace crates for project data, evaluation, file formats, text processing, and headless operations, with separate desktop and WebAssembly entry points.

## Fixes
- Preserve the current project when loading or importing fails, and reject invalid project references and formation scripts.
- Reject non-string results from custom tokenization scripts instead of silently dropping them.
- Keep newer edits marked as unsaved when an earlier save completes.

## CI/Deps
- Bump dependencies, including egui/eframe to 0.36, pollster to 1.0, and scirs2-text to 0.6.
- Test the CLI with the shared headless crates and verify that neither the application nor CLI dependency graph includes GUI packages.
- Package both CLI and desktop executables for the native release targets, including Alpine musl.

# v0.1.8

## CI/Deps
- Bump dependencies.

# v0.1.7

## CI/Deps
- Bump dependencies.

# v0.1.6

## CI/Deps
- Bump dependencies.

# v0.1.5

## Features
- Similarity-related feature now enabled on WASM builds.

## CI/Deps
- Bump scirs2-text to 0.3.

# v0.1.4

## Features
- Add support of removing formation rule.

## CI/Deps
- Bump scirs2-text to 0.2.

# v0.1.3

## Features
- Add support of custom tokenization with Rhai scripts.
- Add similar token popup and related functionality.

## CI/Deps
- Improve CI configuration.
- Bump dependencies in the cargo group.

# v0.1.2

## Breaking changes
- Update JSON project format.

  Changes:
  - `"version": 1` -> `"version": 2`,
  - `"vocabulary"` -> `"vocabulary.original"`,
  - `"formatted_word"` -> `"vocabulary.formatted"`,
  - For `"sentences.*.words"`, only store signed integer in new version, non-negative means index of `"vocabulary.original"` (0-indexed), negative means index of `"vocabulary.formatted"` (1-indexed).

## Features
- Add formatting chain popup and related functionality.
- Add support for formatted word comments.

## Fixes
- Validate project version on load to prevent unsupported versions.
- Prevent closing when there are unsaved changes in WASM builds.
- Fix word edit box color when empty.
- Mark projects loaded from text as dirty.

## CI/Deps
- Fix CI configuration.
- Bump GitHub Actions dependencies.
- Bump bytes dependency in the cargo group.

# v0.1.1

## Changes
- Auto-loading custom fonts is disabled.

## Features
- Add WASM support.
- Add a new icon.

## Fixes
- Hide console in Windows release builds.
- Fix CI configuration.

# v0.1.0
Initial release.
