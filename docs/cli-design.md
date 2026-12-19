# CLI interface

Status: implemented by the `tdector-cli` crate. Build only the headless executable with `cargo build --locked -p tdector-cli`; run it with `cargo run --locked -p tdector-cli -- COMMAND` or `target/debug/tdector COMMAND`.

The `tdector-cli` crate provides a `tdector` binary. Each headless invocation creates one `tdector_app::Session`, optionally loads a project, performs its operation, emits its result, and exits. The existing desktop binary remains `tdector-gui`. The optional native `gui-control` feature adds a `gui` command group that launches and controls a long-lived desktop session; see [GUI control](gui-control.md) for its command reference, handle lifetimes, drafts, geometry, and REPL.

## Invocation and common options

```text
tdector [--project FILE|-] [--json] COMMAND
```

| Option | Contract |
| --- | --- |
| `-p, --project FILE` | Load an existing project. Required for project queries and edits; no directory discovery or remembered current project. |
| `-p, --project -` | Read the project JSON from stdin. |
| `--json` | Emit a versioned result envelope on stdout for query/edit reports, including failures. Default reports are human-readable text. |
| `-h, --help` | Display help; nested commands have their own help. |
| `-V, --version` | Display CLI version. |

Common options may appear before or after a subcommand. The headless interface is noninteractive: missing arguments are errors, and its commands do not open a dialog. The opt-in `gui` group includes interactive GUI operations and a REPL. Text and JSON file inputs use UTF-8. A single leading UTF-8 BOM is accepted. Arguments after `--` are positional values, allowing paths beginning with `-`.

Only one input source may consume stdin in an invocation. For example, `--project -` conflicts with `--text-file -`, a script from stdin, or a batch from stdin. Validate these conflicts before reading any input.

## Saving

Project saves and JSON exports use format version 3. Versions 1 and 2 load without rewriting the original file. Both `info` and `validate` report the current output format in `project_format_version`. The CLI report and batch `schema_version` values remain independent of the project format.

Every headless project mutation requires exactly one of the following. GUI-control edits remain in memory until an explicit `gui save` and do not take these headless write-mode flags:

| Option | Contract |
| --- | --- |
| `-o, --output FILE` | Save the resulting project to a separate file. Existing files require `--overwrite`. |
| `-o, --output -` | Emit the resulting saved-project JSON directly on stdout. |
| `--in-place` | Replace the file named by `--project`; requires a real input path. |
| `--dry-run` | Execute and serialize in memory, then report the proposed change without writing a project. |

`--overwrite` requires an explicit `--output FILE` and conflicts with `--in-place`, `--dry-run`, and `--output -`. For project mutations, an output referring to the input file must use `--in-place`. Export always requires a different destination when writing to a file; same-file export is rejected even with `--overwrite`. Input and output paths are never inferred from the project's embedded name.

A regular file write stages the fully serialized result in the destination directory and commits it using the platform's atomic file replacement mechanism. A failed command or failed staged write preserves the previous destination. There must be no delete-original-then-rename fallback. A no-op in-place edit does not rewrite the source; an explicit separate output still produces a copy. Call `acknowledge_saved` only after a successful commit.

Before an in-place commit, compare the input bytes with the bytes originally loaded and reject an observed change with `input_changed`. This detects changes observed before commit; it does not promise coordination with a simultaneous GUI writer. Version 1 assumes one writer per project. Session revisions and save tokens are process-local and must not be advertised as persistent file revisions.

Raw artifact output and reports must not share stdout. `--output -` emits only the saved project; `export` to stdout emits only its artifact. Reject `--json` when stdout carries an artifact. Generate the artifact completely before writing it; an output-stream I/O failure can still leave partial bytes in a pipe. Normal text-mode errors and script diagnostics go to stderr.

## Command surface

Every command except standalone previews, help, version, and `new` without `--replace-text` requires `--project`. The write options above apply to every command marked edit.

| Command | Principal options | Behavior |
| --- | --- | --- |
| `info` | none | Project name, sentence and dictionary item counts, combined segment count, token, vocabulary and rule counts, and supported project format. |
| `validate` | none | Parse, migrate, validate references, and reconstruct derived words. Does not rewrite the input. |
| `new` | `--sentences FILE` or `--dictionary FILE` or both, required `--tokenizer TOKENIZER`, optional `--name NAME` and `--project BASE --replace-text`, write options | Create a project or replace the text of a loaded project. Edit. |
| `segment list` | `--filter TEXT`, `--sort index|text|token-count`, `--descending`, pagination | List matching segments with their original indices and translations. |
| `segment show ID` | none | Row, translation, comment, and annotated tokens, including each token index. |
| `segment translate ID` | text options, write options | Set or clear the row's translation. Edit. |
| `vocab list` | pagination | List vocabulary entries in lexical word order. |
| `vocab get WORD` | none | Exact base vocabulary entry, including its gloss and own comment. |
| `vocab set WORD` | text options; write options | Set a gloss, creating a vocabulary entry when needed. Edit. |
| `vocab search TEXT` | `--limit N` | Case-insensitive substring search of vocabulary words, prefix matches first. |
| `comment get ID` | optional `--token N` | Read a row comment or the selected token's editable comment target. |
| `comment set ID` | optional `--token N`, text options, write options | Set or clear that comment. Edit. |
| `lookup WORD` | `--kind usage|headword`, pagination | Exact surface-word lookup; usage is the default. |
| `similar segments ID` | `--limit N` | Compare rows using TF-IDF. Dictionary keywords are excluded from scoring. |
| `similar tokens WORD` | `--limit N` | Token spelling similarity; version 1 accepts limits from 1 through 20. |
| `rule list` | pagination | Rule indices, descriptions, and types. |
| `rule show` | rule selector | Show the selected rule, including its script. |
| `rule add` | `--description TEXT`, `--type TYPE`, `--script-file FILE|-`; write options | Register a formation rule. Edit. |
| `rule preview` | rule selector or `--script-file FILE|-`; `--word WORD` | Evaluate a transformation without applying it. |
| `formation apply` | rule selector, `--word WORD`, `--base WORD`; write options | Associate existing occurrences with a derivation. Edit. |
| `formation chain ID` | required `--token N` | Show the selected token's base and transformation steps. |
| `formation pop ID` | required `--token N`, write options | Remove one final formation step from all matching occurrences. Edit. |
| `tokenize preview` | `--line TEXT`, tokenizer options | Tokenize a single line without loading or changing a project. |
| `export json|typst` | `-o, --output FILE|-`, `--overwrite` | Export an artifact; output defaults to stdout. |
| `batch FILE|-` | write options | Apply a versioned JSON command list and commit once. Edit. |

Text options mean exactly one of `--text TEXT`, `--text-file FILE|-`, or `--clear`. A text file's contents, including trailing newlines, are preserved; the CLI does not silently trim translations or comments. `--clear` means the empty string. For glosses this retains the vocabulary entry; for comments it removes the comment. There is no vocabulary-delete command in version 1.

Paginated queries default to `--offset 0 --limit 50`; `--all` conflicts with both pagination options. Similarity and vocabulary search default to `--limit 20`. Limits must be positive, and negative indices/offsets are errors. Empty list/search results succeed with an empty list. A missing object requested by an exact get/show operation produces an error.

Only the three unambiguous existing segment sort modes are exposed initially. `text` sorts the concatenated token text using the shared sorter. `token-count` counts tokens. Segment filtering matches token surfaces and translations, excluding glosses and comments.

## Indices and selectors

Every command that targets a row takes the one-based displayed ID as a positional argument. Omit the brackets. `segment show 1` selects the first sentence `[1]` and `segment show D1` selects the first dictionary item `[D1]` regardless of the sentence count. Each meaning under a keyword has a separate ID. `0` and `D0` are invalid. Token and rule indices are zero-based. In a dictionary item, `--token 0` selects the keyword.

The CLI rejects the old `--segment` flag with exit code 2. Convert zero-based sentence indices to displayed IDs by adding one. For example, the old `comment set --segment 1` targeted the second sentence, now `comment set 2`. Scripts already using displayed IDs can drop the flag and keep the ID.

Segment lists and details, lookup results, similar segments, comments, and formation chains include a `segment_id` string such as `"1"` or `"D1"`. Use it as the positional ID. The `segment_index` field remains the zero-based combined index used in batch JSON, with all sentences first and dictionary items following them.

A rule selector is exactly one of:

```text
--rule DESCRIPTION
--rule-index N
```

`--rule` uses an exact, case-sensitive description match and requires exactly one match. A duplicate description is an `ambiguous_rule` error with matching indices; `--rule-index` lets the caller disambiguate the loaded project. `rule add` uses `--description`, not an implied unique or persistent name.

The saved-project exporter sorts rules by type and description. Consequently rule indices can change when a modified project is saved and reloaded. `rule add` must not report its appended in-memory index as a persistent ID. Its receipt reports the description and type; `rule list` reports indices in the currently loaded snapshot. Segment/token indices also cease to identify the same data after replacement imports. No `--if-revision` flag is exposed.

## Creating projects and using scripts

`new` replaces the previous `import` command. Supply at least one of `--sentences FILE` and `--dictionary FILE`. Each nonblank line is tokenized separately. Lines producing no tokens are omitted. The first token of a dictionary line is its keyword. An empty or whitespace-only keyword fails the import with the source line number. A keyword without a definition is valid. Repeated keywords add meanings under the same entry in first-seen order.

The tokenizer must compile and define `tokenize(line)` even when both inputs are blank. Script failures return `script_error` (exit 4). Runtime errors identify the sentence or dictionary input and its one-based line number, counting blank and skipped lines. At least one line across the two inputs must produce a nonblank token. Otherwise `new` returns `invalid_input` (exit 3). Both failures leave the destination unchanged, including with `--replace-text --in-place`.

`new` requires `--tokenizer whitespace`, `--tokenizer character`, or `--tokenizer FILE` with a UTF-8 Rhai script. One of the three input files can be `-` to read stdin. The saved project's `tokenizer` string contains the source used for both inputs. Loading a saved project uses the recorded word references and never runs the tokenizer. A project created before this field was added can still be loaded and saved without it.

`new`, `info`, and `validate` report `sentence_count`, `dictionary_item_count`, and their sum, `segment_count`. Each meaning counts once. The destination cannot refer to either text input or the script, including with `--replace-text` and `--overwrite`.

A fresh project takes its name from the sentence filename stem, falling back to the dictionary filename stem for dictionary-only projects. The name defaults to `Untitled` for stdin. Use `--name` to override it.

`new --project BASE` requires `--replace-text`, and `--replace-text` requires a project. Replacement retains the current name unless overridden, as well as vocabulary, formation rules, and word comments. It replaces all segments, translations, segment comments, and the tokenizer. Imported tokens start plain. Derived word comments survive saving and reopening, even for words absent from the new text. To edit one again, reapply its formation rule.

The standalone `tokenize preview` command retains its optional `--tokenizer whitespace|character` (default `whitespace`) and mutually exclusive `--tokenizer-script FILE|-`.

Formation types are `derivation`, `inflection`, and `nonmorphological`. A formation script defines `fn transform(word)` and returns a string. The adapter passes data as function arguments without interpolating it into the script.

A tokenizer defines `fn tokenize(line)` and returns an array of `[category, content]` pairs. Use integer `0` for a word and `1` for a separator. Content must be a string. A plain string array fails with `script_error`. To migrate a whitespace tokenizer, return `line.split().map(|word| [0, word])`.

Consecutive words have one space between them by default. An explicit separator supplies the entire boundary. For example, `[[0, "12"], [1, ":"], [0, "30"]]` displays as `12:30`. Use `[1, ". "]` for a period followed by a space, or `[1, ""]` to join two words directly.

For example, `[[0, "sj."], [0, "lela"], [1, "."]]` displays as `sj. lela.`. Lookup uses `sj.` and `lela`. The `tokens` array in `tokenize preview` contains those two words and `separators` is `{"1": "."}`. The keys identify the preceding word by its zero-based token index. Leading punctuation appears in `leading_separator`. Separators have no token index or gloss of their own. See [the Ginger script](../sample/ginger.rhai) for a working example.

`rule preview --script-file` and `tokenize preview` can run without a project. `rule preview` with a stored-rule selector requires one. `tokenize preview` accepts exactly one line, rejecting embedded newline characters; it does not claim to preview the complete document-import pipeline.

`validate` and loading may execute stored formation scripts when reconstructing derived words. Validation does not test every unused rule against arbitrary inputs. Rule creation checks compilation and the function signature; preview tests runtime behavior for its supplied word.

## Formation and comment scope

`formation apply --word cats --base cat --rule Plural` requires `cats` to already occur and requires the rule to transform `cat` to exactly `cats`. It updates formation metadata on all occurrences of that surface word. It does not append newly generated words. The base must be in the vocabulary or resolve through an unambiguous existing derived chain.

After `--replace-text`, you can restore a chain such as `play → replay → replaying` with `formation apply --word replaying --base replay --rule Progressive --in-place` even if only `replaying` occurs in the new text. The app can recover `replay` from its own retained derivation or from the earlier steps saved with `replaying`. The intermediate word gains no references. If the saved candidates disagree on the root or rule sequence, the command reports an ambiguous base and leaves the project unchanged.

`formation pop 1 --token 1` identifies a surface/base/chain combination. It removes the last step on every matching occurrence, recomputes their surface text, and preserves preceding steps. It does not delete a stored rule. The help and operation receipt must state this scope. Do not expose `--single-occurrence` without a shared application operation supporting it.

When a formation edit merges dictionary keywords, all meanings of the keyword become adjacent immediately. The receipt includes `moved_segments` only when IDs change. For example, `{"D2":"D3","D3":"D2"}` means the old `D2` is now `D3` and vice versa. Use the new IDs or list the rows again. Saving and reloading preserves that order.

`comment get` and `comment set` target the selected sentence or dictionary item. Adding `--token N` edits a shared comment for the base word of a plain token or the derived surface of a formed token. A get result distinguishes the editable comment from any inherited comment displayed by token annotations.

Word comments survive text replacement and saving even when the word disappears from the text. A plain word with a comment keeps a vocabulary entry even if its gloss is empty. A derived word keeps its formation chain so the comment can be restored.

`lookup WORD --kind headword` matches dictionary keywords and returns one row per meaning. If the project has no dictionary, it matches the first token of each sentence. The GUI’s **Show Definition** popup always searches only the dictionary. The default `--kind usage` returns each matching sentence and dictionary item once. Both lookup modes match exact surface text.

## Structured results and errors

`--json` produces exactly one UTF-8 JSON document followed by a newline on stdout. Clients parse stdout; stderr may contain script diagnostics and is not a JSON stream. Buffer the report until the operation has succeeded or failed. JSON output never changes automatically according to whether stdout is a TTY.

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {
    "changed": true,
    "saved": true,
    "output": "project.json"
  }
}
```

A dry-run receipt sets `saved` to false and includes `dry_run: true`. `changed` records whether application commands changed state; an explicit output copy can be saved even when it is false. Paginated list results use `items`, `offset`, `limit`, and `total` fields; `total` is the number of matching items before pagination. With `--all`, `offset` is zero and `limit` is null. Index-addressed records carry explicit index fields. Do not serialize the runtime Project or its caches as a public query schema; saved-project JSON and CLI result JSON are different formats.

```json
{
  "schema_version": 1,
  "ok": false,
  "error": {
    "code": "invalid_index",
    "message": "Invalid sentence index: 99",
    "details": { "kind": "sentence", "index": 99 }
  }
}
```

| Exit code | Meaning |
| --- | --- |
| `0` | Success, including no-op edits and empty search results. |
| `1` | Unexpected internal failure. |
| `2` | CLI syntax, missing options, or conflicting option combinations. |
| `3` | Invalid project, invalid index/target, ambiguous selector, or rejected domain operation. |
| `4` | Script compilation or execution failure. |
| `5` | Input/output failure. |
| `6` | Persistence conflict: output exists without `--overwrite`, or source changed before an in-place commit. |
| `7` | GUI control-session failure, including connection, authentication, protocol mismatch, or timeout (optional `gui-control` build). |

Expected errors get stable codes such as `invalid_project`, `invalid_index`, `invalid_input`, `rule_not_found`, `ambiguous_rule`, `script_error`, `io_error`, `output_exists`, and `input_changed`. Map typed errors; never infer a code by parsing an English error message. With a recognized `--json` flag, normal argument-validation errors use the same error envelope. Help/version are text.

## Batch operations

```text
tdector -p project.json batch edits.json --in-place --json
```

```json
{
  "schema_version": 1,
  "commands": [
    { "op": "set_gloss", "word": "cat", "meaning": "animal" },
    { "op": "set_translation", "segment_index": 0, "translation": "a cat" }
  ]
}
```

Define explicit versioned request DTOs for `set_gloss`, `set_translation`, `set_comment`, `create_rule`, `apply_formation`, and `pop_formation`. Comments use segment/token coordinates; formation requests use description/index selectors. `create_rule` embeds script contents rather than a host file path. Reject unknown operation names and fields.

The version-1 command fields are:

| `op` | Required fields | Optional fields |
| --- | --- | --- |
| `set_gloss` | `word`, `meaning` | none |
| `set_translation` | `segment_index`, `translation` | none |
| `set_comment` | `segment_index`, `comment` | `token_index` for a shared word comment |
| `create_rule` | `description`, `type`, `script` | none |
| `apply_formation` | `word`, `base`, exactly one of `rule` or `rule_index` | none |
| `pop_formation` | `segment_index`, `token_index` | none |

`type` uses the same formation types as `rule add --type`. Text values are literal strings; use an empty string to clear text. Batch requests do not read additional files. Successful batch reports include `commands`, an ordered list of individual operation receipts, together with the overall save receipt. Batch errors put `stage` and optional `command_index` on the `error` object.

Parse the entire request before execution. Apply commands sequentially to the invocation's private session and persist only if every command and serialization succeeds. On failure discard that session and leave the destination unchanged. Errors identify a `stage`: `input`, `command`, `serialize`, or `commit`. Include a zero-based `command_index` when a particular command fails decoding, selector resolution, or execution; omit it for whole-document parsing, serialization, and commit failures. Indices and selectors are resolved against the evolving session at each step. There is no intermediate save.

A formation command that moves meanings invalidates the affected dictionary positions for the rest of that batch. A later command using one of those positions fails with `invalid_input` and leaves the file unchanged. You can still edit unaffected rows. Edit a moving row before the formation command, or read the `moved_segments` receipt and use the new position in a separate command.

This guarantees a single file commit for a CLI batch, not rollback of script diagnostic output. A future long-lived MCP session needs an application-owned transaction operation before it can promise the same in-memory atomicity.

## Examples

```text
tdector new --sentences source.txt --dictionary dictionary.txt --name Example --tokenizer whitespace -o project.json
tdector -p project.json info --json
tdector -p project.json segment list --filter cat --limit 10
tdector -p project.json segment show 1 --json
tdector -p project.json vocab set cat --text animal --in-place
tdector -p project.json segment translate 1 --text "a cat and a dog" --in-place
tdector -p project.json comment set 1 --token 1 --text-file note.txt --in-place
tdector -p project.json rule add --description Plural --type inflection --script-file plural.rhai --in-place
tdector -p project.json rule preview --rule Plural --word cat
tdector -p project.json formation apply --rule Plural --word cats --base cat --dry-run --json
tdector -p project.json similar segments D1 --limit 10 --json
tdector -p project.json export typst -o project.typ
tdector -p project.json vocab set cat --text feline -o -
```

The last command produces raw saved-project JSON suitable for a pipeline. Use `--in-place` when editing the input file; shell redirection back to that file can truncate it before the CLI starts.

## Implementation boundaries and acceptance checks

Keep argument parsing, path/stdin handling, file commit logic, exit codes, and text/JSON rendering in `tdector-cli`. Put reusable request/response DTOs, rule selector resolution, and any new validation in a GUI-free application API module so CLI and MCP can share them. MCP should call application operations directly. Neither adapter should call or parse the other executable.

Keep session ownership on one thread, matching the existing Rhai cache model. Headless commands do not need an async runtime or persistent current-project state. The optional GUI host owns its session and egui state on its native main thread; transport and window control belong to `tdector-gui`, outside the headless application API.

Before release, test process-level behavior for the following:

- Command and option conflicts, one-based segment IDs, zero-based token and rule indices, and every exit-code category.
- A headless dependency graph with no GUI crates.
- Import/edit/save/reload/export using the bundled project fixtures.
- File/stdin and file/stdout round trips, including Unicode, spaces, BOMs, and only one stdin consumer.
- JSON envelopes on success/failure and script output remaining off stdout.
- Existing-output refusal, atomic commit failure, observed input changes, and no-op in-place behavior.
- Batch failure after a valid earlier command leaving the destination unchanged.
- Rule selection after save-time sorting, including duplicate descriptions.
- Formation edits affecting the documented occurrences and comments surviving persistence.
- Token-similarity limits above 20 rejected rather than silently truncated.

Append/merge import, project renaming, rule editing/deletion, vocabulary deletion, single-occurrence formation edits, unrestricted token similarity, and persistent object IDs remain separate application features.
