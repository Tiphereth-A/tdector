use serde_json::{Value, json};
use tdector_eval::AppError;
use tdector_file::project::{convert_to_saved_project, load_project_from_json};

fn project_json() -> Value {
    json!({
        "version": 3,
        "dictionary": [],
        "project_name": "Plural forms",
        "formation": [{
            "description": "Plural",
            "type": "inflection",
            "command": "fn transform(word) { word + \"s\" }"
        }],
        "vocabulary": {
            "original": [{"word": "cat", "meaning": "animal", "comment": "base note"}],
            "formatted": [{"word": [0, 0], "comment": "plural note"}]
        },
        "sentences": [{"words": [0, -1], "meaning": "translation", "comment": "sentence note"}]
    })
}

#[test]
fn unsupported_versions_are_rejected_even_with_valid_project_data() {
    for version in [0, 5] {
        let mut value = project_json();
        value["version"] = json!(version);
        let error = load_project_from_json(value).expect_err("unsupported version");
        assert!(error.to_string().contains("Unsupported project version"));
    }
}

#[test]
fn dictionary_roundtrips_signed_references_and_notes() {
    let mut value = project_json();
    value["dictionary"] = json!([{"keyword": -1, "items": [
        {"words":[0,-1],"meaning":"first","comment":"note"},
        {"words":[],"meaning":"second","comment":""}
    ]}]);
    let project = load_project_from_json(value.clone()).unwrap();
    assert_eq!(project.dictionary_start, Some(1));
    let saved = serde_json::to_value(convert_to_saved_project(&project).unwrap()).unwrap();
    assert_eq!(
        saved["dictionary"],
        json!([
            {"keyword":2,"items":[{"words":[1,2],"meaning":"first","comment":"note"}]},
            {"keyword":3,"items":[{"words":[],"meaning":"second","comment":""}]}
        ])
    );
    let copy = project.words.get(3).expect("second keyword");
    assert_eq!(copy.comment, "plural note");
    assert_eq!(
        copy.formation,
        project.words.get(2).expect("first keyword").formation
    );
    assert_eq!(project.segments[0].tokens[1].word_id, 2);
    value["dictionary"][0]["items"][1]["words"] = json!([i64::MIN]);
    let error = load_project_from_json(value.clone()).expect_err("invalid definition token");
    assert!(error.to_string().contains("Dictionary item [D2], token 1"));
    value["dictionary"][0]["keyword"] = json!(i64::MIN);
    let error = load_project_from_json(value).expect_err("invalid keyword");
    assert!(error.to_string().contains("Dictionary item [D1], keyword"));
}

#[test]
fn separator_indices_are_zero_based_and_include_the_dictionary_keyword() {
    let mut value = project_json();
    value["sentences"][0]["leading_separator"] = json!("(");
    value["sentences"][0]["separators"] = json!({"0": ", ", "1": ")"});
    value["dictionary"] = json!([{"keyword":0,"items":[
        {"words":[],"separators":{"0":"."},"meaning":"first","comment":""}
    ]}]);
    let project = load_project_from_json(value.clone()).expect("valid separator positions");
    assert_eq!(project.segments[0].display_text(), "(cat, cats)");
    assert_eq!(project.segments[1].display_text(), "cat.");
    let saved = convert_to_saved_project(&project).expect("save");
    let restored = load_project_from_json(serde_json::to_value(saved).unwrap()).unwrap();
    assert_eq!(restored.segments[0].display_text(), "(cat, cats)");
    assert_eq!(restored.segments[1].display_text(), "cat.");

    let mut invalid = value.clone();
    invalid["sentences"][0]["separators"] = json!({"2": "."});
    assert!(load_project_from_json(invalid).is_err());
    value["dictionary"][0]["items"][0]["separators"] = json!({"1": "."});
    assert!(load_project_from_json(value).is_err());
}

#[test]
fn dictionary_keywords_must_resolve_to_nonblank_words() {
    for keyword in [0, -1] {
        let mut value = project_json();
        if keyword == 0 {
            value["vocabulary"]["original"][0]["word"] = json!("");
        } else {
            value["formation"][0]["command"] = json!("fn transform(word) { \"  \" }");
        }
        value["dictionary"] = json!([{"keyword":keyword,"items":[{"words":[],"meaning":""}]}]);
        let error = load_project_from_json(value).expect_err("blank keyword");
        assert!(
            error
                .to_string()
                .contains("Dictionary item [D1], keyword must not be blank")
        );
    }
}

#[test]
fn dictionary_entries_require_keyword() {
    let mut value = project_json();
    value["dictionary"] =
        json!([{"keywork": 0, "items": [{"words": [0], "meaning": "definition"}]}]);
    let error = load_project_from_json(value).expect_err("missing keyword");
    assert!(error.to_string().contains("keyword"));
}

#[test]
fn legacy_repeated_entries_get_separate_ids_in_first_seen_order() {
    let mut value = project_json();
    value["dictionary"] = json!([
        {"keyword":0, "items":[{"words":[-1], "meaning":"first"}]},
        {"keyword":-1, "items":[{"words":[0], "meaning":"plural"}]},
        {"keyword":0, "items":[{"words":[], "meaning":"second", "comment":"note"}]}
    ]);
    let project = load_project_from_json(value).expect("load repeated keywords");
    let saved = convert_to_saved_project(&project).expect("save grouped entries");
    assert_eq!(saved.dictionary.len(), 3);
    assert!(saved.dictionary.iter().all(|entry| entry.items.len() == 1));
    let reloaded = load_project_from_json(serde_json::to_value(saved).expect("JSON"))
        .expect("reload grouped entries");
    for snapshot in [&project, &reloaded] {
        assert_eq!(snapshot.segments[1].tokens[0].word_id, 1);
        assert_eq!(snapshot.segments[2].tokens[0].word_id, 3);
        assert_eq!(snapshot.segments[3].tokens[0].word_id, 2);
        assert_eq!(snapshot.segments[1].translation, "first");
        assert_eq!(snapshot.segments[2].translation, "second");
        assert_eq!(snapshot.segments[2].comment, "note");
        assert_eq!(snapshot.segments[3].translation, "plural");
    }
}

#[test]
fn legacy_empty_entry_is_rejected_even_if_another_entry_has_the_same_keyword() {
    let mut value = project_json();
    value["dictionary"] = json!([
        {"keyword":0, "items":[{"words":[], "meaning":"valid"}]},
        {"keyword":0, "items":[]}
    ]);
    let error = load_project_from_json(value).expect_err("empty dictionary entry");
    assert!(
        error
            .to_string()
            .contains("Dictionary entry 1 has no items")
    );
}

#[test]
fn current_projects_keep_explicitly_shared_dictionary_ids() {
    let mut value = serde_json::to_value(
        convert_to_saved_project(&load_project_from_json(project_json()).expect("load"))
            .expect("export"),
    )
    .expect("v4");
    value["dictionary"] = json!([{"keyword":2, "items":[
        {"words":[1], "meaning":"first", "comment":"one"},
        {"words":[], "meaning":"second", "comment":"two"}
    ]}]);
    let project = load_project_from_json(value.clone()).expect("merged definitions");
    let saved = convert_to_saved_project(&project).expect("save");
    assert_eq!(serde_json::to_value(saved).expect("v4"), value);
}

#[test]
fn roundtrip_preserves_derived_tokens_and_annotations() {
    let project = load_project_from_json(project_json()).expect("valid project should load");
    let token = &project.segments[0].tokens[1];
    assert_eq!(token.original, "cats");
    let link = project.formation(token).unwrap();
    assert_eq!(link.rule_index(), 0);
    assert_eq!(
        project.words.get(token.word_id).unwrap().comment,
        "plural note"
    );
    let root = project.words.get(link.parent_id).unwrap();
    assert_eq!(root.spelling, "cat");
    assert_eq!(root.comment, "base note");
    assert_eq!(project.segments[0].comment, "sentence note");

    let saved = convert_to_saved_project(&project).expect("valid project should save");
    let restored = load_project_from_json(serde_json::to_value(saved).unwrap()).unwrap();
    assert!(restored.words.iter().eq(project.words.iter()));
    assert_eq!(restored.segments[0].tokens, project.segments[0].tokens);
}

#[test]
fn invalid_sentence_references_return_context_including_minimum_i64() {
    for reference in [1, -2, i64::MIN] {
        let mut value = project_json();
        value["sentences"][0]["words"] = json!([reference]);
        let error = load_project_from_json(value).expect_err("invalid reference must fail");
        assert!(matches!(error, AppError::InvalidProjectFormat(_)));
        assert!(error.to_string().contains("Sentence 0, token 0"));
    }
}

#[test]
fn malformed_derived_chains_are_rejected_even_when_not_used() {
    for chain in [json!([]), json!([0]), json!([1, 0]), json!([0, 1])] {
        let mut value = project_json();
        value["sentences"] = json!([]);
        value["vocabulary"]["formatted"][0]["word"] = chain;
        let error = load_project_from_json(value).expect_err("invalid chain must fail");
        assert!(matches!(error, AppError::InvalidProjectFormat(_)));
        assert!(error.to_string().contains("Formatted word 0"));
    }
}

#[test]
fn failed_formation_scripts_do_not_fall_back_to_the_base_word() {
    for script in [
        "fn transform(word) { let = }",
        "fn transform(word) { throw \"cannot transform\"; }",
    ] {
        let mut value = project_json();
        value["formation"][0]["command"] = json!(script);
        let error = load_project_from_json(value).expect_err("invalid script must fail");
        assert!(matches!(error, AppError::ScriptExecutionError(_)));
        assert!(error.to_string().contains("formation rule 0"));
    }
}

#[test]
fn version_one_reference_cannot_wrap_into_a_derived_reference() {
    let value = json!({
        "version": 1,
        "vocabulary": [],
        "sentences": [{"words": [u64::MAX], "meaning": ""}]
    });
    let error = load_project_from_json(value).expect_err("unsigned overflow must fail");
    assert!(matches!(error, AppError::InvalidProjectFormat(_)));
    assert!(error.to_string().contains("Invalid word index"));
}

#[test]
fn both_sample_projects_reconstruct_with_default_scoped_limits() {
    use std::sync::{Arc, atomic::AtomicBool};
    use std::time::{Duration, Instant};
    use tdector_eval::ExecutionPolicy;

    for (name, source) in [
        ("ginger", include_str!("../../../../sample/ginger.json")),
        ("epigraph", include_str!("../../../../sample/epigraph.json")),
    ] {
        let _guard = ExecutionPolicy::new(
            Arc::new(AtomicBool::new(false)),
            Instant::now() + Duration::from_secs(30),
        )
        .enter();
        let value = serde_json::from_str(source).expect("sample JSON");
        let project =
            load_project_from_json(value).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!project.segments.is_empty(), "{name}");
        assert!(
            project.words.iter().any(|word| !word.gloss.is_empty()),
            "{name}"
        );
        convert_to_saved_project(&project).expect("sample serialization candidate");
    }
}

#[test]
fn reconstruction_preserves_cancellation_deadline_and_resource_error_types() {
    use std::sync::{Arc, atomic::AtomicBool};
    use std::time::{Duration, Instant};
    use tdector_eval::ExecutionPolicy;

    {
        let _guard = ExecutionPolicy::new(
            Arc::new(AtomicBool::new(true)),
            Instant::now() + Duration::from_secs(30),
        )
        .enter();
        assert!(matches!(
            load_project_from_json(project_json()),
            Err(AppError::OperationCancelled)
        ));
    }
    {
        let _guard = ExecutionPolicy::new(Arc::new(AtomicBool::new(false)), Instant::now()).enter();
        assert!(matches!(
            load_project_from_json(project_json()),
            Err(AppError::DeadlineExceeded)
        ));
    }
    {
        let mut policy = ExecutionPolicy::new(
            Arc::new(AtomicBool::new(false)),
            Instant::now() + Duration::from_secs(30),
        );
        policy.limits.max_operations = 32;
        let _guard = policy.enter();
        let mut value = project_json();
        value["formation"][0]["command"] = json!("fn transform(word) { loop {} word }");
        assert!(matches!(
            load_project_from_json(value),
            Err(AppError::LimitExceeded(_))
        ));
    }
    load_project_from_json(project_json()).expect("previous failure restored ordinary execution");
}
