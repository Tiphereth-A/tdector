use tdector_eval::{AppError, TokenizationRule, default_cached_ast};

#[test]
fn tokenizer_validation_checks_the_entry_point_without_executing_it() {
    let rule = |command: &str| TokenizationRule {
        description: "Custom".into(),
        command: command.into(),
        cached_ast: default_cached_ast(),
    };
    for source in [
        "fn tokenize(line) {",
        "fn tokenize() { [] }",
        "fn other(line) { [line] }",
    ] {
        assert!(matches!(
            rule(source).validate(),
            Err(AppError::ScriptExecutionError(_))
        ));
    }
    let tokenizer = rule(r#"fn tokenize(line) { throw "only when called"; }"#);
    tokenizer.validate().expect("compile without executing");
    assert!(tokenizer.tokenize("test").is_err());
}

#[test]
fn tokenization_requires_word_or_separator_pairs() {
    for invalid in [
        "line",
        "[1]",
        "[0, line, 1]",
        "[2, line]",
        "[\"0\", line]",
        "[1, 42]",
    ] {
        let rule = TokenizationRule {
            command: format!("fn tokenize(line) {{ [[0, line], {invalid}] }}"),
            ..TokenizationRule::default_whitespace()
        };
        let error = rule.tokenize("word").expect_err("invalid pair");
        assert!(matches!(error, AppError::ScriptExecutionError(_)));
        assert!(error.to_string().contains("index 1"));
    }
    let legacy = TokenizationRule {
        command: "fn tokenize(line) { line.split() }".into(),
        ..TokenizationRule::default_whitespace()
    };
    assert!(legacy.tokenize("plain strings").is_err());
}

#[test]
fn separators_surround_words_without_becoming_words() {
    let rule = TokenizationRule {
        command: r#"fn tokenize(line) { [[1, "«"], [0, line], [1, "."], [1, "»"]] }"#.into(),
        ..TokenizationRule::default_whitespace()
    };
    let line = rule.tokenize("lela").expect("pairs");
    assert_eq!(line.tokens, ["lela"]);
    assert_eq!(line.leading_separator, "«");
    assert_eq!(line.separators[&0], ".»");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn script_diagnostics_leave_stdout_available_for_protocol_output() {
    const CHILD_FLAG: &str = "TDECTOR_TEST_SCRIPT_OUTPUT_CHILD";
    const MARKER: &str = "tdector-script-diagnostic-marker";
    if std::env::var_os(CHILD_FLAG).is_some() {
        let _guard = tdector_eval::ExecutionPolicy::new(
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            std::time::Instant::now() + std::time::Duration::from_secs(30),
        )
        .enter();
        tdector_eval::with_engine(|engine| {
            engine.eval::<()>(
                "print(\"tdector-script-diagnostic-marker\"); debug(\"tdector-script-diagnostic-marker\");",
            )
        })
        .expect("diagnostic script should run");
        return;
    }

    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            "script_diagnostics_leave_stdout_available_for_protocol_output",
            "--nocapture",
        ])
        .env(CHILD_FLAG, "1")
        .output()
        .expect("diagnostic subprocess should run");
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains(MARKER));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .matches(MARKER)
            .count(),
        2
    );
}
