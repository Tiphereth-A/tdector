//! Process-level checks for the public, noninteractive CLI contract.

use std::fs::{self, File, FileTimes};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use tempfile::TempDir;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tdector"))
}

fn path(path: &Path) -> &str {
    path.to_str().expect("test paths are UTF-8")
}

fn run(args: &[&str], input: Option<&[u8]>) -> Output {
    let mut command = binary();
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(input) = input {
        let mut child = command.stdin(Stdio::piped()).spawn().expect("start CLI");
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(input)
            .expect("write stdin");
        child.wait_with_output().expect("wait for CLI")
    } else {
        command.stdin(Stdio::null()).output().expect("run CLI")
    }
}

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn envelope(output: &Output, exit: i32) -> Value {
    assert_exit(output, exit);
    assert!(
        output.stdout.ends_with(b"\n"),
        "JSON reports end with a newline"
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "expected exactly one JSON report: {error}; stdout={}",
            String::from_utf8_lossy(&output.stdout)
        )
    });
    assert_eq!(value["schema_version"], 2);
    assert_eq!(value["ok"], exit == 0);
    if exit == 0 {
        assert!(value.get("data").is_some());
        assert!(value.get("error").is_none());
    } else {
        assert!(value["error"]["code"].is_string());
        assert!(value["error"]["message"].is_string());
        assert!(value.get("data").is_none());
    }
    value
}

struct Project {
    directory: TempDir,
    file: PathBuf,
}

fn legacy_project_with_rule(script: &str) -> String {
    json!({
        "version": 3,
        "formation": [{"description":"Example","type":"inflection","command":script}],
        "vocabulary": {
            "original": [{"word":"cat","meaning":"animal"}],
            "formatted": [{"word":[0,0],"comment":"keep"}]
        },
        "sentences": [{"words":[0,-1,-1],"meaning":""}],
        "dictionary": [{"keyword":-1,"items":[{"words":[0],"meaning":"cats"}]}]
    })
    .to_string()
}

impl Project {
    fn from_json(contents: &str) -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let file = directory.path().join("project with spaces.json");
        fs::write(&file, contents).expect("write project");
        Self { directory, file }
    }

    fn new(text: &str) -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let file = directory.path().join("project with spaces.json");
        let imported = run(
            &[
                "new",
                "--sentences",
                "-",
                "--tokenizer",
                "whitespace",
                "--name",
                "試験 project",
                "--output",
                path(&file),
                "--json",
            ],
            Some(text.as_bytes()),
        );
        envelope(&imported, 0);
        Self { directory, file }
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let file = self.directory.path().join(name);
        fs::write(&file, contents).expect("write test input");
        file
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut full_args = vec!["--project", path(&self.file)];
        full_args.extend_from_slice(args);
        run(&full_args, None)
    }

    fn query(&self, args: &[&str]) -> Value {
        let mut full_args = args.to_vec();
        full_args.push("--json");
        envelope(&self.run(&full_args), 0)["data"].clone()
    }

    fn batch(&self, commands: Value) -> Output {
        let file = self.write(
            "commands.json",
            json!({"schema_version": 2, "commands": commands}).to_string(),
        );
        self.run(&["batch", path(&file), "--in-place", "--json"])
    }
}

#[test]
fn advertised_commands_have_nested_help_and_version_is_text() {
    for args in [
        vec![],
        vec!["info"],
        vec!["validate"],
        vec!["new"],
        vec!["segment", "list"],
        vec!["segment", "show"],
        vec!["segment", "translate"],
        vec!["vocab", "list"],
        vec!["vocab", "get"],
        vec!["vocab", "set"],
        vec!["vocab", "search"],
        vec!["comment", "get"],
        vec!["comment", "set"],
        vec!["lookup"],
        vec!["similar", "segments"],
        vec!["similar", "tokens"],
        vec!["rule", "list"],
        vec!["rule", "show"],
        vec!["rule", "add"],
        vec!["rule", "preview"],
        vec!["formation", "apply"],
        vec!["formation", "chain"],
        vec!["formation", "pop"],
        vec!["tokenize", "preview"],
        vec!["export", "json"],
        vec!["export", "typst"],
        vec!["batch"],
    ] {
        let mut help_args = args;
        help_args.push("--help");
        let output = run(&help_args, None);
        assert_exit(&output, 0);
        assert!(!output.stdout.is_empty(), "help for {help_args:?}");
    }
    let output = run(&["--json", "--version"], None);
    assert_exit(&output, 0);
    assert!(String::from_utf8_lossy(&output.stdout).contains(env!("CARGO_PKG_VERSION")));
    assert!(serde_json::from_slice::<Value>(&output.stdout).is_err());
    let help = run(&["--help"], None);
    let help = String::from_utf8_lossy(&help.stdout).to_lowercase();
    assert!(help.contains("zero-based") || help.contains("0-based"));
}

#[test]
fn argument_errors_use_json_even_when_json_follows_the_subcommand() {
    for args in [
        vec!["info", "--json"],
        vec!["info", "--project", "--json"],
        vec!["segment", "show", "-1", "--json"],
        vec!["segment", "list", "--limit", "0", "--json"],
        vec!["segment", "list", "--offset", "-1", "--json"],
        vec!["segment", "list", "--all", "--limit", "1", "--json"],
        vec!["segment", "list", "--all", "--offset", "0", "--json"],
        vec!["similar", "tokens", "cat", "--limit", "21", "--json"],
        vec!["unknown-command", "--json"],
        vec!["import", "old.txt", "--dry-run", "--json"],
        vec!["new", "--tokenizer", "whitespace", "--dry-run", "--json"],
        vec!["new", "--sentences", "source.txt", "--dry-run", "--json"],
        vec![
            "new",
            "--dictionary",
            "dict.txt",
            "--tokerizer",
            "character",
            "--dry-run",
            "--json",
        ],
    ] {
        envelope(&run(&args, None), 2);
    }
}

#[test]
fn option_conflicts_are_rejected_before_reading_stdin() {
    for args in [
        vec![
            "-p",
            "-",
            "segment",
            "translate",
            "S1",
            "--text-file",
            "-",
            "--dry-run",
            "--json",
        ],
        vec!["-p", "-", "batch", "-", "--dry-run", "--json"],
        vec![
            "-p",
            "-",
            "rule",
            "add",
            "--description",
            "Plural",
            "--type",
            "inflection",
            "--script-file",
            "-",
            "--dry-run",
            "--json",
        ],
        vec![
            "new",
            "--sentences",
            "-",
            "--dictionary",
            "-",
            "--tokenizer",
            "character",
            "--dry-run",
            "--json",
        ],
        vec![
            "new",
            "--dictionary",
            "-",
            "--tokenizer",
            "-",
            "--dry-run",
            "--json",
        ],
        vec![
            "-p",
            "-",
            "vocab",
            "set",
            "cat",
            "--text",
            "feline",
            "--in-place",
            "--json",
        ],
        vec![
            "-p",
            "-",
            "vocab",
            "set",
            "cat",
            "--text",
            "feline",
            "--dry-run",
            "--output",
            "copy.json",
            "--json",
        ],
    ] {
        let mut child = binary()
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start CLI");
        // Keep stdin open and empty: a command that tries to read it cannot exit.
        let held_stdin = child.stdin.take().expect("piped stdin");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if child.try_wait().expect("poll CLI").is_some() {
                break;
            }
            if Instant::now() >= deadline {
                child.kill().expect("kill blocked CLI");
                let _ = child.wait();
                panic!("CLI read stdin before rejecting conflicting options: {args:?}");
            }
            thread::sleep(Duration::from_millis(10));
        }
        drop(held_stdin);
        envelope(&child.wait_with_output().expect("collect CLI output"), 2);
    }
}

#[test]
fn unicode_boms_and_text_file_newlines_survive_save_reload_and_stdin() {
    let project = Project::new("\u{feff}猫 café\n\n犬\n");
    let info = project.query(&["info"]);
    assert_eq!(info["project_name"], "試験 project");
    assert_eq!(info["project_format_version"], 4);
    assert_eq!(info["segment_count"], 2);
    assert_eq!(info["token_count"], 3);
    let text = project.write(
        "translation with spaces.txt",
        "\u{feff}一匹の猫\nsecond line\n",
    );
    envelope(
        &project.run(&[
            "segment",
            "translate",
            "S1",
            "--text-file",
            path(&text),
            "--in-place",
            "--json",
        ]),
        0,
    );
    assert_eq!(
        project.query(&["segment", "show", "S1"])["translation"],
        "一匹の猫\nsecond line\n"
    );
    let bytes = fs::read(&project.file).expect("saved project");
    let mut bom_bytes = b"\xef\xbb\xbf".to_vec();
    bom_bytes.extend_from_slice(&bytes);
    let from_stdin = envelope(
        &run(
            &["segment", "show", "S1", "--project", "-", "--json"],
            Some(&bom_bytes),
        ),
        0,
    );
    assert_eq!(from_stdin["data"]["translation"], "一匹の猫\nsecond line\n");
    assert_eq!(from_stdin["data"]["segment_id"], "S1");
    assert_eq!(from_stdin["data"]["tokens"][0]["token_index"], 0);
    let exported = project.run(&["export", "json"]);
    assert_exit(&exported, 0);
    let artifact: Value = serde_json::from_slice(&exported.stdout).expect("raw saved project");
    assert_eq!(artifact["version"], 4);
    assert!(artifact.get("schema_version").is_none());
    envelope(
        &run(
            &["--project", "-", "validate", "--json"],
            Some(&exported.stdout),
        ),
        0,
    );
}

#[test]
fn new_accepts_a_leading_hyphen_in_an_attached_input_path() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::write(directory.path().join("-source.txt"), "cat").expect("source");
    let output = binary()
        .current_dir(directory.path())
        .args([
            "new",
            "--sentences=-source.txt",
            "--tokenizer",
            "whitespace",
            "--dry-run",
            "--json",
        ])
        .output()
        .expect("run CLI");
    let report = envelope(&output, 0);
    assert_eq!(report["data"]["saved"], false);
    assert_eq!(report["data"]["dry_run"], true);
}

#[test]
fn dictionary_only_project_uses_the_dictionary_name_and_selected_tokenizer() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let dictionary = directory.path().join("meanings.txt");
    fs::write(&dictionary, "\u{feff}猫犬\n猫鳥").expect("dictionary");
    let output = run(
        &[
            "new",
            "--dictionary",
            path(&dictionary),
            "--tokenizer",
            "character",
            "-o",
            "-",
        ],
        None,
    );
    assert_exit(&output, 0);
    let saved: Value = serde_json::from_slice(&output.stdout).expect("project");
    assert_eq!(saved["project_name"], "meanings");
    assert_eq!(
        saved["tokenizer"],
        tdector_eval::TokenizationRule::default_character().command
    );
    assert_eq!(saved["sentences"], json!([]));
    let entries = saved["dictionary"].as_array().expect("dictionary");
    assert_eq!(entries.len(), 2);
    assert_ne!(entries[0]["keyword"], entries[1]["keyword"]);
    for entry in entries {
        let items = entry["items"].as_array().expect("meanings");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["words"].as_array().expect("definition").len(), 1);
    }
}

#[test]
fn new_project_names_and_empty_tokenizer_lines_follow_the_contract() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source = directory.path().join("named source.txt");
    let tokenizer = directory.path().join("skip.rhai");
    fs::write(&source, "\ncat\nskip\n犬\n").expect("source");
    fs::write(
        &tokenizer,
        "fn tokenize(line) { if line == \"skip\" { [] } else { [[0, line]] } }",
    )
    .expect("tokenizer");
    let output = run(
        &[
            "new",
            "--sentences",
            path(&source),
            "--tokenizer",
            path(&tokenizer),
            "--output",
            "-",
        ],
        None,
    );
    assert_exit(&output, 0);
    let saved: Value = serde_json::from_slice(&output.stdout).expect("saved project");
    assert_eq!(saved["project_name"], "named source");
    assert_eq!(
        saved["tokenizer"],
        fs::read_to_string(&tokenizer).expect("tokenizer source")
    );
    assert_eq!(saved["sentences"].as_array().expect("segments").len(), 2);
    let output = run(
        &[
            "new",
            "--sentences",
            "-",
            "--tokenizer",
            "whitespace",
            "--output",
            "-",
        ],
        Some("猫".as_bytes()),
    );
    assert_exit(&output, 0);
    let saved: Value = serde_json::from_slice(&output.stdout).expect("saved project");
    assert_eq!(saved["project_name"], "Untitled");
}

#[test]
fn pagination_sorting_and_empty_results_have_stable_list_envelopes() {
    let project = Project::new("zebra cat\nCat\na dog fish\n");
    let page = project.query(&[
        "segment",
        "list",
        "--sort",
        "token-count",
        "--offset",
        "1",
        "--limit",
        "1",
    ]);
    assert_eq!(page["total"], 3);
    assert_eq!(page["offset"], 1);
    assert_eq!(page["limit"], 1);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    assert_eq!(page["items"][0]["segment_id"], "S1");
    let all = project.query(&["vocab", "list", "--all"]);
    assert_eq!(all["offset"], 0);
    assert!(all["limit"].is_null());
    assert_eq!(all["total"], 6);
    let words: Vec<_> = all["items"]
        .as_array()
        .expect("vocabulary")
        .iter()
        .map(|entry| entry["word"].as_str().expect("word"))
        .collect();
    let mut sorted = words.clone();
    sorted.sort_unstable();
    assert_eq!(words, sorted);
    let empty = project.query(&["segment", "list", "--filter", "not-present"]);
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["items"], json!([]));
}

#[test]
fn numeric_positional_ids_cannot_overwrite_a_v2_translation() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let file = directory.path().join("two-sentences.json");
    let original = json!({
        "version": 2,
        "formation": [],
        "vocabulary": {"original":[{"word":"first","meaning":""},{"word":"second","meaning":""}]},
        "sentences":[{"words":[0],"meaning":"one"},{"words":[1],"meaning":"two"}]
    })
    .to_string();
    fs::write(&file, &original).expect("v2 project");
    let project = Project { directory, file };
    for args in [
        &[
            "segment",
            "translate",
            "1",
            "--text",
            "replacement",
            "--in-place",
        ][..],
        &["segment", "show", "1"],
        &["similar", "segments", "1"],
    ] {
        let output = project.run(args);
        assert_exit(&output, 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains("S1"));
        assert_eq!(
            fs::read_to_string(&project.file).expect("unchanged"),
            original
        );
    }
    project.query(&[
        "segment",
        "translate",
        "S1",
        "--text",
        "replacement",
        "--in-place",
    ]);
    assert_eq!(
        project.query(&["segment", "show", "S1"])["translation"],
        "replacement"
    );
    assert_eq!(
        project.query(&["segment", "show", "S2"])["translation"],
        "two"
    );
}

#[test]
fn legacy_segment_flags_cannot_silently_edit_a_different_row() {
    let project = Project::new("first\nsecond");
    let original = fs::read(&project.file).expect("original project");
    for args in [
        [
            "comment",
            "set",
            "--segment",
            "1",
            "--text",
            "Reviewed",
            "--in-place",
            "--json",
        ],
        [
            "formation",
            "pop",
            "--segment",
            "1",
            "--token",
            "0",
            "--in-place",
            "--json",
        ],
    ] {
        envelope(&project.run(&args), 2);
        assert_eq!(
            fs::read(&project.file).expect("unchanged project"),
            original
        );
    }
    project.query(&["comment", "set", "S1", "--text", "Reviewed", "--in-place"]);
    assert_eq!(
        project.query(&["comment", "get", "S1"])["editable_comment"],
        "Reviewed"
    );
    assert_eq!(
        project.query(&["comment", "get", "S2"])["editable_comment"],
        ""
    );
}

#[test]
fn segment_ids_address_sentences_and_individual_dictionary_meanings() {
    let project = Project::new("cat runs");
    let sentences = project.write("sentences.txt", "cat runs");
    let dictionary = project.write("dictionary.txt", "cat animal\ndog animal\ncat pet");
    let receipt = project.query(&[
        "new",
        "--tokenizer",
        "whitespace",
        "--sentences",
        path(&sentences),
        "--dictionary",
        path(&dictionary),
        "--replace-text",
        "--in-place",
    ]);
    for result in [
        receipt,
        project.query(&["info"]),
        project.query(&["validate"]),
    ] {
        assert_eq!(result["sentence_count"], 1);
        assert_eq!(result["dictionary_item_count"], 3);
        assert_eq!(result["segment_count"], 4);
    }
    let rows = project.query(&["lookup", "cat", "--all"]);
    assert_eq!(rows["total"], 3);
    assert_eq!(rows["items"][0]["segment_id"], "S1");
    assert_eq!(rows["items"][1]["segment_id"], "D1");
    assert_eq!(rows["items"][2]["segment_id"], "D2");
    project.query(&[
        "segment",
        "translate",
        "D2",
        "--text",
        "second meaning",
        "--in-place",
    ]);
    project.query(&[
        "comment",
        "set",
        "D1",
        "--text",
        "first meaning",
        "--in-place",
    ]);
    let shown = project.query(&["segment", "show", "D2"]);
    assert_eq!(shown["segment_id"], "D2");
    assert_eq!(shown["text"], "cat pet");
    assert_eq!(shown["translation"], "second meaning");
    assert_eq!(shown["comment"], "");
    let original = project.query(&["segment", "show", "S1"]);
    assert_eq!(original["text"], "cat runs");
    assert_eq!(original["translation"], "");
    assert_eq!(original["comment"], "");
    let comment = project.query(&["comment", "get", "D1"]);
    assert_eq!(comment["segment_id"], "D1");
    assert_eq!(comment["editable_comment"], "first meaning");
    let chain = project.query(&["formation", "chain", "D2", "--token", "0"]);
    assert_eq!(chain["segment_id"], "D2");
    assert_eq!(chain["base_word"], "cat");
    let similar = project.query(&["similar", "segments", "D1"]);
    assert_eq!(similar["items"][0]["segment_id"], "D3");
    for (id, kind) in [("S2", "sentence"), ("D4", "dictionary")] {
        let error = envelope(&project.run(&["segment", "show", id, "--json"]), 3);
        assert_eq!(error["error"]["code"], "invalid_index");
        assert_eq!(error["error"]["details"]["kind"], kind);
    }
}

#[test]
fn regrouping_reports_new_ids_and_prevents_stale_batch_edits() {
    let project = Project::new("cats");
    let words = project.write("dictionary.txt", "cat first\ndog second\ncats third");
    project.query(&[
        "new",
        "--dictionary",
        path(&words),
        "--tokenizer",
        "whitespace",
        "--replace-text",
        "--in-place",
    ]);
    envelope(&project.batch(json!([
        {"op":"create_rule","description":"Plural","type":"inflection","script":r#"fn transform(word) { word + "s" }"#},
        {"op":"apply_formation","word":"cats","base":"cat","rule":"Plural"}
    ])), 0);
    let original = fs::read(&project.file).expect("original project");
    let pop = json!({"op":"pop_formation","segment_id":"D3","token_index":0});
    let error = envelope(
        &project.batch(json!([
            pop,
            {"op":"set_comment","segment_id":"D3","comment":"wrong target"}
        ])),
        3,
    );
    assert_eq!(error["error"]["command_index"], 1);
    assert!(
        error["error"]["message"]
            .as_str()
            .expect("error message")
            .contains("D3")
    );
    assert_eq!(fs::read(&project.file).expect("unchanged"), original);

    let moved = json!({"D2":"D3","D3":"D2"});
    let preview = project.query(&["formation", "pop", "D3", "--token", "0", "--dry-run"]);
    assert_eq!(preview["moved_segments"], moved);
    assert_eq!(fs::read(&project.file).expect("unchanged"), original);
    let saved = envelope(
        &project.batch(json!([
            pop,
            {"op":"set_translation","segment_id":"D1","translation":"unaffected"}
        ])),
        0,
    );
    assert_eq!(saved["data"]["commands"][0]["moved_segments"], moved);
    assert_eq!(
        project.query(&["segment", "show", "D1"])["translation"],
        "unaffected"
    );
    assert_eq!(
        project.query(&["segment", "show", "D2"])["text"],
        "cat third"
    );
    assert_eq!(
        project.query(&["segment", "show", "D3"])["text"],
        "dog second"
    );
}

#[test]
fn invalid_targets_io_and_invalid_project_have_distinct_exit_codes() {
    let project = Project::new("cat");
    let error = envelope(&project.run(&["segment", "show", "S99", "--json"]), 3);
    assert_eq!(error["error"]["code"], "invalid_index");
    assert_eq!(error["error"]["details"]["kind"], "sentence");
    assert_eq!(error["error"]["details"]["index"], 99);
    envelope(&project.run(&["vocab", "get", "not-present", "--json"]), 3);
    let missing = project.directory.path().join("does not exist.json");
    let error = envelope(
        &run(&["--project", path(&missing), "info", "--json"], None),
        5,
    );
    assert_eq!(error["error"]["code"], "io_error");
    let corrupt = project.write("broken.json", "{not JSON}");
    let error = envelope(
        &run(&["--project", path(&corrupt), "validate", "--json"], None),
        3,
    );
    assert_eq!(error["error"]["code"], "invalid_project");
    let text_error = project.run(&["segment", "show", "S99"]);
    assert_exit(&text_error, 3);
    assert!(text_error.stdout.is_empty());
    assert!(!text_error.stderr.is_empty());
}

#[test]
fn every_mutation_requires_one_save_choice_and_text_choice() {
    let project = Project::new("cat");
    for args in [
        vec!["vocab", "set", "cat", "--text", "animal", "--json"],
        vec!["vocab", "set", "cat", "--in-place", "--json"],
        vec![
            "vocab",
            "set",
            "cat",
            "--text",
            "animal",
            "--clear",
            "--dry-run",
            "--json",
        ],
        vec![
            "vocab",
            "set",
            "cat",
            "--clear",
            "--dry-run",
            "--in-place",
            "--json",
        ],
        vec![
            "vocab",
            "set",
            "cat",
            "--clear",
            "--dry-run",
            "--overwrite",
            "--json",
        ],
        vec![
            "vocab",
            "set",
            "cat",
            "--clear",
            "--in-place",
            "--overwrite",
            "--json",
        ],
        vec![
            "vocab",
            "set",
            "cat",
            "--clear",
            "--output",
            "-",
            "--overwrite",
            "--json",
        ],
        vec!["vocab", "set", "cat", "--clear", "--output", "-", "--json"],
        vec!["export", "json", "--json"],
        vec!["export", "typst", "--json"],
        vec![
            "rule",
            "show",
            "--rule",
            "Plural",
            "--rule-index",
            "0",
            "--json",
        ],
    ] {
        envelope(&project.run(&args), 2);
    }
}

#[test]
fn new_preserves_all_input_files_even_with_overwrite() {
    let project = Project::new("old text");
    let sentences = project.write("sentences.txt", "cat runs");
    let dictionary = project.write("dictionary.txt", "cat animal");
    let source = "fn tokenize(line) { line.split().map(|w| [0, w]) }";
    let script = project.write("script.rhai", source);
    for destination in [&sentences, &dictionary, &script] {
        let output = project.run(&[
            "new",
            "--tokenizer",
            path(&script),
            "--sentences",
            path(&sentences),
            "--dictionary",
            path(&dictionary),
            "--replace-text",
            "--output",
            path(destination),
            "--overwrite",
            "--json",
        ]);
        envelope(&output, 2);
        assert_eq!(
            fs::read_to_string(&sentences).expect("sentences"),
            "cat runs"
        );
        assert_eq!(
            fs::read_to_string(&dictionary).expect("dictionary"),
            "cat animal"
        );
        assert_eq!(fs::read_to_string(&script).expect("script"), source);
    }
}

#[test]
fn existing_output_and_same_file_writes_preserve_the_destination() {
    let project = Project::new("cat");
    let destination = project.write("existing.json", b"preserve this destination");
    let output = project.run(&[
        "vocab",
        "set",
        "cat",
        "--text",
        "animal",
        "--output",
        path(&destination),
        "--json",
    ]);
    let error = envelope(&output, 6);
    assert_eq!(error["error"]["code"], "output_exists");
    assert_eq!(
        fs::read(&destination).expect("destination"),
        b"preserve this destination"
    );
    let original = fs::read(&project.file).expect("original");
    for args in [
        vec![
            "vocab",
            "set",
            "cat",
            "--text",
            "animal",
            "--output",
            path(&project.file),
            "--overwrite",
            "--json",
        ],
        vec![
            "export",
            "json",
            "--output",
            path(&project.file),
            "--overwrite",
            "--json",
        ],
    ] {
        envelope(&project.run(&args), 2);
        assert_eq!(fs::read(&project.file).expect("input"), original);
    }
    envelope(
        &project.run(&[
            "vocab",
            "set",
            "cat",
            "--text",
            "animal",
            "--output",
            path(&destination),
            "--overwrite",
            "--json",
        ]),
        0,
    );
    envelope(
        &run(
            &["--project", path(&destination), "validate", "--json"],
            None,
        ),
        0,
    );
}

#[test]
fn no_op_in_place_preserves_timestamp_and_explicit_output_still_copies() {
    let project = Project::new("cat");
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(86_400);
    File::options()
        .write(true)
        .open(&project.file)
        .expect("open project")
        .set_times(FileTimes::new().set_modified(modified))
        .expect("set timestamp");
    let before_time = fs::metadata(&project.file)
        .expect("metadata")
        .modified()
        .expect("mtime");
    let before = fs::read(&project.file).expect("project");
    let receipt = project.query(&["segment", "translate", "S1", "--clear", "--in-place"]);
    assert_eq!(receipt["changed"], false);
    assert_eq!(fs::read(&project.file).expect("project"), before);
    assert_eq!(
        fs::metadata(&project.file)
            .expect("metadata")
            .modified()
            .expect("mtime"),
        before_time
    );
    let copy = project.directory.path().join("copy.json");
    let receipt = project.query(&[
        "segment",
        "translate",
        "S1",
        "--clear",
        "--output",
        path(&copy),
    ]);
    assert_eq!(receipt["changed"], false);
    assert_eq!(receipt["saved"], true);
    assert!(copy.exists());
    envelope(
        &run(&["--project", path(&copy), "validate", "--json"], None),
        0,
    );
}

#[test]
fn an_observed_external_edit_prevents_an_in_place_commit() {
    // Legacy migration runs the script after reading the source bytes. Version
    // 4 reads stored spellings and would never emit this synchronization signal.
    let project = Project::from_json(&legacy_project_with_rule(
        r#"fn transform(word) { print("project loaded signal"); word + "s" }"#,
    ));
    let original = fs::read(&project.file).expect("original project");
    let mut child = binary()
        .args([
            "--project",
            path(&project.file),
            "vocab",
            "set",
            "cat",
            "--text-file",
            "-",
            "--in-place",
            "--json",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start CLI");
    let mut input = child.stdin.take().expect("piped stdin");
    let stderr = child.stderr.take().expect("piped stderr");
    let (loaded_tx, loaded_rx) = mpsc::channel();
    let stderr_reader = thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut collected = String::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).expect("read stderr") == 0 {
                return collected;
            }
            if line.contains("project loaded signal") {
                let _ = loaded_tx.send(());
            }
            collected.push_str(&line);
        }
    });
    // The edit blocks on stdin, allowing a deterministic external write.
    if loaded_rx.recv_timeout(Duration::from_secs(10)).is_err() {
        let _ = child.kill();
        let output = child.wait_with_output().expect("collect blocked CLI");
        drop(input);
        let stderr = stderr_reader.join().expect("stderr reader");
        panic!(
            "CLI did not announce project load; stdout={}, stderr={stderr}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    let mut external = original;
    external.extend_from_slice(b"\n \n");
    fs::write(&project.file, &external).expect("external edit");
    input.write_all(b"changed gloss").expect("finish stdin");
    drop(input);
    let output = child.wait_with_output().expect("wait for conflict");
    let error = envelope(&output, 6);
    assert_eq!(error["error"]["code"], "input_changed");
    assert_eq!(
        fs::read(&project.file).expect("external edit survives"),
        external
    );
    stderr_reader.join().expect("stderr reader");
}

#[cfg(windows)]
#[test]
fn failed_atomic_batch_replacement_preserves_destination_and_reports_commit_stage() {
    use std::os::windows::fs::OpenOptionsExt;

    let project = Project::new("cat");
    let original = fs::read(&project.file).expect("original project");
    let held_open = File::options()
        .read(true)
        .share_mode(0x0000_0001 | 0x0000_0002)
        .open(&project.file)
        .expect("hold destination without delete sharing");
    let output = project.batch(json!([
        {"op": "set_gloss", "word": "cat", "meaning": "must not commit"}
    ]));
    let error = envelope(&output, 5);
    assert_eq!(error["error"]["code"], "io_error");
    assert_eq!(error["error"]["stage"], "commit");
    assert!(error["error"].get("command_index").is_none());
    assert_eq!(
        fs::read(&project.file).expect("preserved project"),
        original
    );
    drop(held_open);
    let mut files: Vec<_> = fs::read_dir(project.directory.path())
        .expect("directory")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    files.sort();
    assert_eq!(
        files,
        ["commands.json", "project with spaces.json"],
        "no staging file survives"
    );
}

#[test]
fn dry_run_and_raw_project_output_do_not_modify_input() {
    let project = Project::new("cat");
    let before = fs::read(&project.file).expect("project");
    let receipt = project.query(&["vocab", "set", "cat", "--text", "animal", "--dry-run"]);
    assert_eq!(receipt["changed"], true);
    assert_eq!(receipt["saved"], false);
    assert_eq!(receipt["dry_run"], true);
    assert_eq!(fs::read(&project.file).expect("project"), before);
    let output = project.run(&["vocab", "set", "cat", "--text", "animal", "--output", "-"]);
    assert_exit(&output, 0);
    let artifact: Value = serde_json::from_slice(&output.stdout).expect("raw project only");
    assert_eq!(artifact["version"], 4);
    assert!(artifact.get("ok").is_none());
    let reloaded = envelope(
        &run(
            &["-p", "-", "vocab", "get", "cat", "--json"],
            Some(&output.stdout),
        ),
        0,
    );
    assert_eq!(reloaded["data"]["meaning"], "animal");
    assert_eq!(fs::read(&project.file).expect("project"), before);
}

#[test]
fn migrated_spelling_survives_in_place_save_without_replaying_the_rule() {
    let project = Project::from_json(&legacy_project_with_rule(
        r#"fn transform(word) { print("running clock"); word + timestamp().elapsed.to_string() }"#,
    ));
    let edit = project.run(&[
        "segment",
        "translate",
        "S1",
        "--text",
        "edited",
        "--in-place",
        "--json",
    ]);
    envelope(&edit, 0);
    assert_eq!(
        String::from_utf8_lossy(&edit.stderr)
            .matches("running clock")
            .count(),
        1
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(&project.file).expect("read v4")).expect("v4");
    assert_eq!(saved["version"], 4);
    let spelling = saved["words"][1]["spelling"]
        .as_str()
        .expect("generated spelling");
    assert!(spelling.starts_with("cat"));
    let reopened = project.run(&["segment", "show", "S1", "--json"]);
    let result = &envelope(&reopened, 0)["data"];
    assert!(!String::from_utf8_lossy(&reopened.stderr).contains("running clock"));
    assert_eq!(result["text"], format!("cat {spelling} {spelling}"));
    assert_eq!(result["translation"], "edited");
    assert_eq!(result["tokens"][1]["word_id"], 2);
    assert_eq!(result["tokens"][2]["word_id"], 2);
    assert_eq!(result["tokens"][1]["editable_comment"], "keep");
    assert_eq!(
        project.query(&["segment", "show", "D1"])["tokens"][0]["text"],
        spelling
    );
}

#[test]
fn gloss_edits_require_a_matching_root_id_for_duplicate_spellings() {
    let project = Project::from_json(&json!({
        "version":4, "words":[
            {"id":7,"spelling":"bank","gloss":"savings"},
            {"id":1209,"spelling":"bank","gloss":"river"},
            {"id":1210,"spelling":"banks","formation":{"parent_id":1209,"rule_id":1}}
        ],
        "formation":[{"type":"inflection","description":"Plural","command":"fn transform(word) { word + \"s\" }"}],
        "sentences":[{"words":[7,1209,1210,7],"meaning":""}]
    }).to_string());
    let before = fs::read(&project.file).expect("original project");
    for args in [
        vec!["vocab", "set", "bank", "--clear", "--in-place", "--json"],
        vec![
            "vocab",
            "set",
            "other",
            "--word-id",
            "7",
            "--clear",
            "--in-place",
            "--json",
        ],
        vec![
            "vocab",
            "set",
            "banks",
            "--word-id",
            "1210",
            "--clear",
            "--in-place",
            "--json",
        ],
        vec!["vocab", "get", "bank", "--json"],
    ] {
        envelope(&project.run(&args), 3);
        assert_eq!(fs::read(&project.file).expect("unchanged project"), before);
    }
    let edit = [
        "vocab",
        "set",
        "bank",
        "--word-id",
        "1209",
        "--text",
        "river edge",
        "--in-place",
    ];
    assert_eq!(project.query(&edit)["changed"], true);
    assert_eq!(project.query(&edit)["changed"], false);
    assert_eq!(
        project.query(&["vocab", "get", "bank", "--word-id", "7"])["meaning"],
        "savings"
    );
    let details = project.query(&["segment", "show", "S1"]);
    assert_eq!(details["tokens"][2]["base_word_id"], 1209);
    assert_eq!(details["tokens"][2]["base_gloss"], "river edge");
    envelope(
        &project.batch(json!([{"op":"set_gloss","word":"bank","word_id":7,"meaning":"finance"}])),
        0,
    );
    let roots = project.query(&["vocab", "search", "bank"]);
    assert_eq!(roots["items"][0]["meaning"], "finance");
    assert_eq!(roots["items"][1]["meaning"], "river edge");
    let saved: Value =
        serde_json::from_slice(&fs::read(&project.file).expect("edited project")).expect("v4 JSON");
    assert_eq!(saved["version"], 4);
    assert!(saved.get("glosses").is_none());
    assert_eq!(saved["words"][0]["gloss"], "finance");
    assert_eq!(saved["words"][1]["gloss"], "river edge");
}

#[test]
fn gloss_on_a_derived_only_spelling_is_queryable_after_save() {
    let project = Project::from_json(include_str!(
        "../../tdector-app/tests/fixtures/word-identities.json"
    ));
    let set = ["vocab", "set", "catsa", "--text", "test", "--in-place"];
    assert_eq!(project.query(&set)["changed"], true);
    let entry = project.query(&["vocab", "get", "catsa"]);
    assert_eq!(entry["meaning"], "test");
    assert_eq!(entry["comment"], "");
    assert_eq!(
        project.query(&["vocab", "search", "catsa"])["items"],
        json!([entry])
    );
    assert!(
        project.query(&["vocab", "list", "--all"])["items"]
            .as_array()
            .expect("entries")
            .contains(&entry)
    );
    assert_eq!(project.query(&set)["changed"], false);
    let saved: Value =
        serde_json::from_slice(&fs::read(&project.file).expect("read v4")).expect("v4");
    assert_eq!(saved["words"][3]["formation"]["parent_id"], 2);
    assert_eq!(saved["words"][3]["comment"], "a");
    assert_eq!(saved["sentences"][0]["words"][3], 4);
}

#[test]
fn clearing_a_fresh_empty_gloss_does_not_rewrite_the_file() {
    let project = Project::new("cat");
    let before = fs::read(&project.file).expect("original bytes");
    let receipt = project.query(&["vocab", "set", "cat", "--clear", "--in-place"]);
    assert_eq!(receipt["changed"], false);
    assert_eq!(receipt["saved"], false);
    assert_eq!(fs::read(&project.file).expect("unchanged"), before);
}

#[test]
fn legacy_migration_evaluates_each_generated_word_once() {
    let input = legacy_project_with_rule(
        r#"fn transform(word) { print("generating plural"); word + "s" }"#,
    );
    let output = run(
        &["--project", "-", "validate", "--json"],
        Some(input.as_bytes()),
    );
    envelope(&output, 0);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .matches("generating plural")
            .count(),
        1
    );
}

#[test]
fn script_diagnostics_stay_on_stderr_and_script_errors_are_typed() {
    let project = Project::new("cat");
    let script = project.write(
        "plural.rhai",
        "fn transform(word) { print(\"script diagnostic\"); word + \"s\" }",
    );
    let output = run(
        &[
            "rule",
            "preview",
            "--script-file",
            path(&script),
            "--word",
            "cat",
            "--json",
        ],
        None,
    );
    let result = envelope(&output, 0);
    assert_eq!(result["data"]["result"], "cats");
    assert!(String::from_utf8_lossy(&output.stderr).contains("script diagnostic"));
    let broken = project.write("broken.rhai", "fn transform(word) { let = ; }");
    let error = envelope(
        &run(
            &[
                "rule",
                "preview",
                "--script-file",
                path(&broken),
                "--word",
                "cat",
                "--json",
            ],
            None,
        ),
        4,
    );
    assert_eq!(error["error"]["code"], "script_error");
    let runtime = project.write(
        "runtime.rhai",
        "fn transform(word) { throw \"cannot transform\"; }",
    );
    let error = envelope(
        &run(
            &[
                "rule",
                "preview",
                "--script-file",
                path(&runtime),
                "--word",
                "cat",
                "--json",
            ],
            None,
        ),
        4,
    );
    assert_eq!(error["error"]["code"], "script_error");
}

#[test]
fn tokenizer_scripts_receive_literal_arguments_and_require_category_pairs() {
    let project = Project::new("cat");
    envelope(
        &run(&["tokenize", "preview", "--line", "a\nb", "--json"], None),
        3,
    );
    let literal = "quote\" and \\ path 雪";
    let script = project.write(
        "tokenizer.rhai",
        "fn tokenize(line) { [[0, line], [1, \".\"]] }",
    );
    let output = run(
        &[
            "tokenize",
            "preview",
            "--line",
            literal,
            "--tokenizer-script",
            path(&script),
            "--json",
        ],
        None,
    );
    let preview = envelope(&output, 0);
    assert_eq!(preview["data"]["tokens"], json!([literal]));
    assert_eq!(preview["data"]["separators"], json!({"0":"."}));
    let invalid = project.write("invalid-tokenizer.rhai", "fn tokenize(line) { [line] }");
    let error = envelope(
        &run(
            &[
                "tokenize",
                "preview",
                "--line",
                "cat",
                "--tokenizer-script",
                path(&invalid),
                "--json",
            ],
            None,
        ),
        4,
    );
    assert_eq!(error["error"]["code"], "script_error");
    let character = envelope(
        &run(
            &[
                "tokenize",
                "preview",
                "--line",
                "猫犬",
                "--tokenizer",
                "character",
                "--json",
            ],
            None,
        ),
        0,
    );
    assert_eq!(character["data"]["tokens"], json!(["猫", "犬"]));
}

#[test]
fn batch_failure_does_not_commit_earlier_successful_commands() {
    let project = Project::new("cat");
    let before = fs::read(&project.file).expect("project");
    let output = project.batch(json!([
        {"op": "set_gloss", "word": "cat", "meaning": "would change"},
        {"op": "set_translation", "segment_id": "S99", "translation": "invalid"}
    ]));
    let error = envelope(&output, 3);
    assert_eq!(error["error"]["code"], "invalid_index");
    assert_eq!(error["error"]["stage"], "command");
    assert_eq!(error["error"]["command_index"], 1);
    assert_eq!(fs::read(&project.file).expect("project"), before);
}

#[test]
fn version_one_batches_fail_before_decoding_or_writing_any_command() {
    let project = Project::new("cat\ndog");
    let before = fs::read(&project.file).expect("original project");
    for command in [
        json!({"op":"set_translation","segment_index":1,"translation":"legacy"}),
        json!({"op":"set_translation","segment_id":"S1","translation":"new selector"}),
    ] {
        let batch = json!({"schema_version":1,"commands":[command]});
        let file = project.write("v1.json", batch.to_string());
        let result = envelope(
            &project.run(&["batch", path(&file), "--in-place", "--json"]),
            3,
        );
        let error = &result["error"];
        assert_eq!(error["stage"], "input");
        assert!(error.get("command_index").is_none());
        assert!(
            error["message"]
                .as_str()
                .expect("message")
                .contains("Unsupported batch schema version: 1")
        );
        assert_eq!(fs::read(&project.file).expect("unchanged project"), before);
    }
}

#[test]
fn batch_decode_errors_are_indexed_and_unknown_fields_are_rejected() {
    let project = Project::new("cat");
    let before = fs::read(&project.file).expect("project");
    for bad_command in [
        json!({"op": "not_an_operation"}),
        json!({"op": "set_gloss", "word": "cat", "meaning": "animal", "unknown": true}),
        json!({"op": "set_translation", "segment_index": 0, "translation": "legacy"}),
        json!({"op": "set_translation", "segment_index": 1, "segment_id": "S1", "translation": "mixed"}),
        json!({"op": "set_translation", "segment_id": 1, "translation": "numeric"}),
        json!({"op": "set_translation", "segment_id": "1", "translation": "ambiguous"}),
        json!({"op": "set_translation", "segment_index": -1, "translation": "invalid"}),
    ] {
        let output = project.batch(json!([
            {"op": "set_gloss", "word": "cat", "meaning": "would change"}, bad_command
        ]));
        let error = envelope(&output, 3);
        assert_eq!(error["error"]["stage"], "input");
        assert_eq!(error["error"]["command_index"], 1);
        assert_eq!(fs::read(&project.file).expect("project"), before);
    }
    for contents in [
        "{",
        "{\"schema_version\":99,\"commands\":[]}",
        "{\"schema_version\":2,\"commands\":[],\"unknown\":true}",
        "\u{feff}\u{feff}{\"schema_version\":2,\"commands\":[]}",
    ] {
        let file = project.write("bad-batch.json", contents);
        let error = envelope(
            &project.run(&["batch", path(&file), "--in-place", "--json"]),
            3,
        );
        assert_eq!(error["error"]["stage"], "input");
        assert!(error["error"].get("command_index").is_none());
        assert_eq!(fs::read(&project.file).expect("project"), before);
    }
}

#[test]
fn batch_success_resolves_new_rules_in_the_evolving_session() {
    let project = Project::new("cat cats\ncats");
    let output = project.batch(json!([
        {"op": "set_gloss", "word": "cat", "meaning": "animal"},
        {"op": "create_rule", "description": "Plural", "type": "inflection", "script": "fn transform(word) { word + \"s\" }"},
        {"op": "apply_formation", "word": "cats", "base": "cat", "rule": "Plural"},
        {"op": "set_comment", "segment_id": "S1", "token_index": 1, "comment": "shared cats"},
        {"op": "set_translation", "segment_id": "S1", "translation": "one and many"}
    ]));
    let result = envelope(&output, 0);
    assert_eq!(result["data"]["changed"], true);
    assert_eq!(result["data"]["saved"], true);
    assert_eq!(
        project.query(&["segment", "show", "S1"])["translation"],
        "one and many"
    );
    assert_eq!(project.query(&["vocab", "get", "cat"])["meaning"], "animal");
    let comment = project.query(&["comment", "get", "S2", "--token", "0"]);
    assert_eq!(comment["editable_comment"], "shared cats");
}

#[test]
fn batch_and_edit_text_accept_stdin_when_project_comes_from_a_file() {
    let project = Project::new("cat");
    let batch = json!({"schema_version": 2, "commands": [
        {"op": "set_gloss", "word": "cat", "meaning": "動物"},
        {"op": "set_comment", "segment_id": "S1", "comment": "共有"}
    ]});
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend_from_slice(batch.to_string().as_bytes());
    let output = run(
        &[
            "--project",
            path(&project.file),
            "batch",
            "-",
            "--in-place",
            "--json",
        ],
        Some(&bytes),
    );
    envelope(&output, 0);
    assert_eq!(project.query(&["vocab", "get", "cat"])["meaning"], "動物");
    assert_eq!(
        project.query(&["comment", "get", "S1"])["editable_comment"],
        "共有"
    );
    let output = run(
        &[
            "--project",
            path(&project.file),
            "segment",
            "translate",
            "S1",
            "--text-file",
            "-",
            "--in-place",
            "--json",
        ],
        Some("一匹\n".as_bytes()),
    );
    envelope(&output, 0);
    assert_eq!(
        project.query(&["segment", "show", "S1"])["translation"],
        "一匹\n"
    );
}

#[test]
fn rule_indices_follow_save_order_and_duplicate_descriptions_require_disambiguation() {
    let project = Project::new("cat cats");
    let script = project.write("plural.rhai", "fn transform(word) { word + \"s\" }");
    for description in ["Zebra", "Alpha"] {
        let result = project.query(&[
            "rule",
            "add",
            "--description",
            description,
            "--type",
            "inflection",
            "--script-file",
            path(&script),
            "--in-place",
        ]);
        assert_eq!(result["description"], description);
        assert_eq!(result["type"], "inflection");
        assert!(
            result.get("rule_index").is_none(),
            "an appended index is not a persistent ID"
        );
    }
    let list = project.query(&["rule", "list", "--all"]);
    assert_eq!(list["items"][0]["description"], "Zebra");
    assert_eq!(list["items"][0]["rule_index"], 0);
    assert_eq!(list["items"][1]["description"], "Alpha");
    assert_eq!(
        project.query(&["rule", "show", "--rule-index", "0"])["description"],
        "Zebra"
    );
    let duplicate = project.write("duplicate.rhai", "fn transform(word) { word + \"es\" }");
    project.query(&[
        "rule",
        "add",
        "--description",
        "Alpha",
        "--type",
        "inflection",
        "--script-file",
        path(&duplicate),
        "--in-place",
    ]);
    let error = envelope(
        &project.run(&["rule", "show", "--rule", "Alpha", "--json"]),
        3,
    );
    assert_eq!(error["error"]["code"], "ambiguous_rule");
    assert_eq!(error["error"]["details"]["rule_indices"], json!([1, 2]));
    project.query(&["rule", "show", "--rule-index", "1"]);
    let missing = envelope(
        &project.run(&["rule", "show", "--rule", "alpha", "--json"]),
        3,
    );
    assert_eq!(missing["error"]["code"], "rule_not_found");
}

#[test]
fn token_similarity_rejects_limits_over_twenty_with_a_loaded_project() {
    let project = Project::new("cat cats bat dog");
    envelope(
        &project.run(&["similar", "tokens", "cat", "--limit", "21", "--json"]),
        2,
    );
    envelope(
        &project.run(&["similar", "tokens", "cat", "--limit", "0", "--json"]),
        2,
    );
    project.query(&["similar", "tokens", "cat", "--limit", "20"]);
}

#[test]
fn formation_and_comment_operations_share_targets_and_survive_reloading() {
    let project = Project::new("cat cats catss\ncats catss");
    envelope(&project.batch(json!([
        {"op": "create_rule", "description": "Plural", "type": "inflection", "script": "fn transform(word) { word + \"s\" }"},
        {"op": "set_comment", "segment_id": "S1", "token_index": 0, "comment": "base comment"},
        {"op": "apply_formation", "word": "cats", "base": "cat", "rule": "Plural"},
        {"op": "apply_formation", "word": "catss", "base": "cats", "rule": "Plural"}
    ])), 0);
    let inherited = project.query(&["comment", "get", "S2", "--token", "0"]);
    assert_eq!(inherited["target"]["kind"], "formatted_word");
    assert_eq!(inherited["target"]["word"], "cats");
    assert_eq!(inherited["editable_comment"], "");
    assert_eq!(inherited["display_comment"], "base comment");
    let set = project.query(&[
        "comment",
        "set",
        "S1",
        "--token",
        "1",
        "--text",
        "derived comment",
        "--in-place",
    ]);
    assert!(set["scope"].as_str().expect("scope").contains("shared"));
    let shared = project.query(&["comment", "get", "S2", "--token", "0"]);
    assert_eq!(shared["editable_comment"], "derived comment");
    assert_eq!(shared["display_comment"], "derived comment");
    assert_eq!(
        project.query(&["vocab", "get", "cat"])["comment"],
        "base comment"
    );
    let chain = project.query(&["formation", "chain", "S2", "--token", "1"]);
    assert_eq!(chain["base_word"], "cat");
    assert_eq!(chain["word"], "catss");
    assert_eq!(chain["steps"].as_array().expect("steps").len(), 2);
    let popped = project.query(&["formation", "pop", "S1", "--token", "2", "--in-place"]);
    let scope = popped["scope"].as_str().expect("documented pop scope");
    assert!(scope.contains("all") && scope.contains("matching"));
    for (segment, token) in [("S1", "2"), ("S2", "1")] {
        let chain = project.query(&["formation", "chain", segment, "--token", token]);
        assert_eq!(chain["word"], "cats");
        assert_eq!(chain["base_word"], "cat");
        assert_eq!(
            chain["steps"]
                .as_array()
                .expect("preceding step preserved")
                .len(),
            1
        );
    }
    assert_eq!(project.query(&["rule", "list"])["total"], 1);
    project.query(&[
        "comment",
        "set",
        "S2",
        "--token",
        "0",
        "--clear",
        "--in-place",
    ]);
    let cleared = project.query(&["comment", "get", "S1", "--token", "1"]);
    assert_eq!(cleared["editable_comment"], "");
    assert_eq!(cleared["display_comment"], "base comment");
}

#[test]
fn formation_apply_requires_existing_surface_and_exact_rule_result() {
    let project = Project::new("cat cats");
    envelope(&project.batch(json!([
        {"op": "create_rule", "description": "Plural", "type": "inflection", "script": "fn transform(word) { word + \"s\" }"},
        {"op": "set_gloss", "word": "dog", "meaning": "animal"}
    ])), 0);
    let before = fs::read(&project.file).expect("project");
    for (word, base) in [("dogs", "dog"), ("cats", "dog"), ("cats", "missing")] {
        envelope(
            &project.run(&[
                "formation",
                "apply",
                "--rule",
                "Plural",
                "--word",
                word,
                "--base",
                base,
                "--in-place",
                "--json",
            ]),
            3,
        );
        assert_eq!(fs::read(&project.file).expect("unchanged project"), before);
    }
}

#[test]
fn tokenizer_runtime_errors_report_the_input_and_physical_line() {
    let project = Project::new("original");
    let before = fs::read(&project.file).expect("original project");
    let valid = project.write("valid.txt", "cat animal\ndog pet");
    let failing = project.write("failing.txt", "first\r\n \r\nskip\r\nbad");
    let tokenizer = project.write(
        "tokenize.rhai",
        r#"fn tokenize(line) {
            if line == "skip" { return []; }
            if line == "bad" { throw "bad token"; }
            line.split().map(|word| [0, word])
        }"#,
    );
    for (sentences, dictionary, location) in [
        (&failing, &valid, "Sentence line 4"),
        (&valid, &failing, "Dictionary line 4"),
    ] {
        let output = project.run(&[
            "new",
            "--sentences",
            path(sentences),
            "--dictionary",
            path(dictionary),
            "--tokenizer",
            path(&tokenizer),
            "--replace-text",
            "--in-place",
            "--json",
        ]);
        let report = envelope(&output, 4);
        assert_eq!(report["error"]["code"], "script_error");
        let message = report["error"]["message"].as_str().expect("diagnostic");
        assert!(message.contains(location), "{message}");
        assert!(message.contains("bad token"), "{message}");
        assert_eq!(fs::read(&project.file).expect("unchanged project"), before);
    }
}

#[test]
fn blank_or_fully_filtered_inputs_cannot_erase_a_project() {
    let project = Project::new("cat runs");
    let dictionary = project.write("dictionary.txt", "cat animal");
    let sentences = project.write("sentences.txt", "cat runs");
    project.query(&[
        "new",
        "--sentences",
        path(&sentences),
        "--dictionary",
        path(&dictionary),
        "--tokenizer",
        "whitespace",
        "--replace-text",
        "--in-place",
    ]);
    let original = fs::read(&project.file).expect("original with both kinds of rows");
    let blank = project.write("blank.txt", "\u{feff} \r\n\t\u{3000}\n");
    let empty = project.write("empty.txt", "");
    let broken = project.write("broken.rhai", "fn tokenize(line) {");
    let skip = project.write("skip.rhai", "fn tokenize(line) { [] }");
    let missing_keyword = project.write(
        "missing.rhai",
        r#"fn tokenize(line) { [[0, ""], [0, line]] }"#,
    );
    let blank_token = project.write("blank.rhai", r#"fn tokenize(line) { [[0, ""]] }"#);
    for (inputs, tokenizer, exit, code) in [
        (
            vec![
                "--sentences",
                path(&sentences),
                "--dictionary",
                path(&dictionary),
            ],
            path(&missing_keyword),
            3,
            "invalid_input",
        ),
        (
            vec!["--dictionary", path(&dictionary)],
            path(&blank_token),
            3,
            "invalid_input",
        ),
        (
            vec!["--sentences", path(&blank)],
            path(&broken),
            4,
            "script_error",
        ),
        (
            vec!["--sentences", path(&blank)],
            "whitespace",
            3,
            "invalid_input",
        ),
        (
            vec!["--dictionary", path(&empty)],
            "character",
            3,
            "invalid_input",
        ),
        (
            vec!["--sentences", path(&blank), "--dictionary", path(&empty)],
            "whitespace",
            3,
            "invalid_input",
        ),
        (
            vec!["--sentences", path(&sentences)],
            path(&skip),
            3,
            "invalid_input",
        ),
    ] {
        let mut args = vec![
            "new",
            "--tokenizer",
            tokenizer,
            "--replace-text",
            "--in-place",
            "--json",
        ];
        args.extend(inputs);
        let error = envelope(&project.run(&args), exit);
        assert_eq!(error["error"]["code"], code);
        assert_eq!(
            fs::read(&project.file).expect("unchanged project"),
            original
        );
    }
    let receipt = project.query(&[
        "new",
        "--sentences",
        path(&blank),
        "--dictionary",
        path(&dictionary),
        "--tokenizer",
        "whitespace",
        "--replace-text",
        "--in-place",
    ]);
    assert_eq!(receipt["sentence_count"], 0);
    assert_eq!(receipt["dictionary_item_count"], 1);
}

#[test]
fn replacement_reuses_an_unambiguous_derived_word_and_its_comment() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let file = directory.path().join("project.json");
    fs::write(
        &file,
        include_bytes!("../../tdector-file/tests/libs/project/sample/migrate_v2_to_v3.json"),
    )
    .expect("v2 project");
    let project = Project { directory, file };
    for text in ["unrelated", "I eat"] {
        let input = project.write("replacement.txt", text);
        project.query(&[
            "new",
            "--sentences",
            path(&input),
            "--tokenizer",
            "whitespace",
            "--replace-text",
            "--in-place",
        ]);
        let saved: Value =
            serde_json::from_slice(&fs::read(&project.file).expect("saved project")).expect("JSON");
        let formatted = saved["words"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["spelling"] == "I")
            .unwrap();
        assert_eq!(formatted["comment"], "uppercase of i");
        let shown = project.query(&["segment", "show", "S1"]);
        assert_eq!(shown["tokens"][0]["is_derived"], text == "I eat");
    }
    let plain = project.query(&["comment", "get", "S1", "--token", "0"]);
    assert_eq!(plain["target"]["kind"], "formatted_word");
    assert_eq!(plain["editable_comment"], "uppercase of i");
    project.query(&[
        "formation",
        "apply",
        "--word",
        "I",
        "--base",
        "i",
        "--rule",
        "To upper",
        "--in-place",
    ]);
    let derived = project.query(&["comment", "get", "S1", "--token", "0"]);
    assert_eq!(derived["target"]["kind"], "formatted_word");
    assert_eq!(derived["editable_comment"], "uppercase of i");
}

#[test]
fn replacement_import_preserves_project_metadata_but_replaces_segments() {
    let project = Project::new("cat cats");
    envelope(&project.batch(json!([
        {"op": "set_gloss", "word": "cat", "meaning": "animal"},
        {"op": "set_translation", "segment_id": "S1", "translation": "old translation"},
        {"op": "set_comment", "segment_id": "S1", "comment": "old segment comment"},
        {"op": "set_comment", "segment_id": "S1", "token_index": 0, "comment": "word comment"},
        {"op": "create_rule", "description": "Plural", "type": "inflection", "script": "fn transform(word) { word + \"s\" }"},
        {"op": "apply_formation", "word": "cats", "base": "cat", "rule": "Plural"}
    ])), 0);
    let source = project.write("replacement.txt", "cats cat\nnew");
    envelope(
        &project.run(&[
            "new",
            "--sentences",
            path(&source),
            "--tokenizer",
            "whitespace",
            "--in-place",
            "--json",
        ]),
        2,
    );
    envelope(
        &run(
            &[
                "new",
                "--tokenizer",
                "whitespace",
                "--sentences",
                path(&source),
                "--replace-text",
                "--dry-run",
                "--json",
            ],
            None,
        ),
        2,
    );
    project.query(&[
        "new",
        "--sentences",
        path(&source),
        "--tokenizer",
        "whitespace",
        "--replace-text",
        "--in-place",
    ]);
    let info = project.query(&["info"]);
    assert_eq!(info["project_name"], "試験 project");
    assert_eq!(info["segment_count"], 2);
    assert_eq!(info["rule_count"], 1);
    assert_eq!(project.query(&["vocab", "get", "cat"])["meaning"], "animal");
    assert_eq!(
        project.query(&["vocab", "get", "cat"])["comment"],
        "word comment"
    );
    let shown = project.query(&["segment", "show", "S1"]);
    assert_eq!(shown["translation"], "");
    assert_eq!(shown["comment"], "");
    assert_eq!(shown["tokens"][0]["is_derived"], true);
    assert_eq!(shown["tokens"][0]["text"], "cats");
}

#[test]
fn segment_filters_ignore_glosses_comments_and_lookup_uses_surface_headwords() {
    let project = Project::new("cat cat\ndog cat\ndog");
    envelope(
        &project.batch(json!([
            {"op": "set_gloss", "word": "cat", "meaning": "gloss-only"},
            {"op": "set_comment", "segment_id": "S1", "comment": "comment-only"},
            {"op": "set_translation", "segment_id": "S3", "translation": "translation-only"}
        ])),
        0,
    );
    for excluded in ["gloss-only", "comment-only"] {
        assert_eq!(
            project.query(&["segment", "list", "--filter", excluded])["total"],
            0
        );
    }
    let translated = project.query(&["segment", "list", "--filter", "translation-only"]);
    assert_eq!(translated["total"], 1);
    assert_eq!(translated["items"][0]["segment_id"], "S3");
    let usage = project.query(&["lookup", "cat", "--all"]);
    assert_eq!(
        usage["total"], 2,
        "repeated occurrences count once per segment"
    );
    let headwords = project.query(&["lookup", "cat", "--kind", "headword", "--all"]);
    assert_eq!(headwords["total"], 1);
    assert_eq!(headwords["items"][0]["segment_id"], "S1");
    assert_eq!(
        project.query(&["lookup", "Cat"])["total"],
        0,
        "lookup is case sensitive"
    );
    project.query(&["vocab", "set", "cat", "--clear", "--in-place"]);
    assert_eq!(project.query(&["vocab", "get", "cat"])["meaning"], "");
}

#[test]
fn bundled_projects_validate_edit_reload_and_export_without_gui() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repository");
    for relative in [
        "sample/ginger.json",
        "sample/epigraph.json",
        "tdector-file/tests/libs/project/sample/migrate_v1_to_v2.json",
        "tdector-file/tests/libs/project/sample/migrate_v2_to_v3.json",
    ] {
        let directory = tempfile::tempdir().expect("temporary directory");
        let source = repository.join(relative);
        let edited = directory.path().join("edited.json");
        let validated = envelope(&run(&["-p", path(&source), "validate", "--json"], None), 0);
        assert_eq!(validated["data"]["project_format_version"], 4);
        envelope(
            &run(
                &[
                    "-p",
                    path(&source),
                    "segment",
                    "translate",
                    "S1",
                    "--text",
                    "CLI round trip 雪",
                    "--output",
                    path(&edited),
                    "--json",
                ],
                None,
            ),
            0,
        );
        let saved: Value = serde_json::from_slice(&fs::read(&edited).expect("edited project"))
            .expect("project JSON");
        assert_eq!(saved["version"], 4);
        let shown = envelope(
            &run(
                &["-p", path(&edited), "segment", "show", "S1", "--json"],
                None,
            ),
            0,
        );
        assert_eq!(shown["data"]["translation"], "CLI round trip 雪");
        let exported = run(&["-p", path(&edited), "export", "json"], None);
        assert_exit(&exported, 0);
        let json: Value = serde_json::from_slice(&exported.stdout).expect("export JSON");
        assert_eq!(json["version"], 4);
        envelope(
            &run(&["-p", "-", "validate", "--json"], Some(&exported.stdout)),
            0,
        );
        let typst = run(&["-p", path(&edited), "export", "typst"], None);
        assert_exit(&typst, 0);
        assert!(!typst.stdout.is_empty());
    }
}
