use std::sync::Arc;
use tdector_app::{Command, Error, Session};
use tdector_core::enums::{CommentTarget, SortDirection, SortField, SortMode};
use tdector_eval::{FormationType, TokenizationRule};

#[test]
fn sentences_without_a_dictionary_provide_usages_but_no_definitions() {
    let mut session = imported("cat runs\ndog sees cat");
    let (definitions, usages) = session.lookup_maps();
    assert!(definitions.expect("definition map").is_empty());
    assert_eq!(usages.expect("usage map")["cat"], [0, 1]);
}

#[test]
fn tokenizer_source_round_trips_without_retokenizing_saved_rows() {
    let mut session = imported("cat dog");
    let snapshot = session.save_snapshot().expect("whitespace snapshot");
    let mut saved: serde_json::Value = serde_json::from_slice(&snapshot.bytes).expect("JSON");
    assert_eq!(
        saved["tokenizer"],
        TokenizationRule::default_whitespace().command
    );

    let custom = TokenizationRule {
        command: "// separators\r\nfn tokenize(line) { line.split(\"|\").map(|w| [0, w]) }\r\n"
            .into(),
        ..TokenizationRule::default_whitespace()
    };
    session
        .import_texts("猫|runs", "猫|cat", "Custom", &custom)
        .expect("custom import");
    let snapshot = session.save_snapshot().expect("custom snapshot");
    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("JSON"))
        .expect("load");
    assert_eq!(
        restored.project().tokenizer.as_deref(),
        Some(custom.command.as_str())
    );
    assert_eq!(
        restored.save_snapshot().expect("round trip").bytes,
        snapshot.bytes
    );

    // Saved tokens are authoritative, even if the source is unavailable or invalid.
    saved["tokenizer"] = "not executable".into();
    restored
        .load_json(&saved.to_string())
        .expect("stored script is metadata");
    assert_eq!(restored.project().segments[0].tokens.len(), 2);
    let saved = serde_json::json!({
        "version":2,"vocabulary":{"original":[{"word":"cat","meaning":""},{"word":"dog","meaning":""}]},
        "sentences":[{"words":[0,1],"meaning":""}]
    });
    restored
        .load_json(&saved.to_string())
        .expect("older project");
    assert!(restored.project().tokenizer.is_none());
    let legacy: serde_json::Value =
        serde_json::from_slice(&restored.save_snapshot().expect("save").bytes).expect("JSON");
    assert_eq!(legacy["version"], 4);
    assert_eq!(legacy["dictionary"], serde_json::json!([]));
    assert!(legacy.get("tokenizer").is_none());
}

#[test]
fn repeated_dictionary_keywords_get_separate_copies_in_first_seen_order() {
    let mut session = Session::default();
    session
        .import_texts(
            "cat runs\ndog walks",
            "cat animal\ncat pet\ndog animal\ncat feline",
            "Example",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import sentences and repeated dictionary keywords");
    assert_eq!(
        session.lookup_maps().0.expect("definitions")["cat"],
        [2, 3, 4]
    );
    session
        .execute(Command::SetTranslation {
            segment: 3,
            translation: "a companion".into(),
        })
        .expect("translate the second meaning");
    let snapshot = session.save_snapshot().expect("save project");
    let saved: serde_json::Value = serde_json::from_slice(&snapshot.bytes).expect("project JSON");
    assert_eq!(saved["sentences"].as_array().expect("sentences").len(), 2);
    let entries = saved["dictionary"].as_array().expect("dictionary");
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0]["keyword"], saved["sentences"][0]["words"][0]);
    assert_eq!(entries[3]["keyword"], saved["sentences"][1]["words"][0]);
    for (entry, word) in entries.iter().zip(["animal", "pet", "feline", "animal"]) {
        let items = entry["items"].as_array().expect("items");
        assert_eq!(items.len(), 1);
        let id = items[0]["words"][0].as_i64().expect("word ID");
        assert_eq!(session.word(id).expect("definition").spelling, word);
    }
    assert_eq!(
        entries[0]["items"][0]["words"],
        entries[3]["items"][0]["words"]
    );
    let mut reloaded = Session::default();
    reloaded
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8 JSON"))
        .expect("reload project");
    let project = reloaded.project();
    let labels: Vec<_> = (0..project.segments.len())
        .map(|index| project.segment_label(index))
        .collect();
    assert_eq!(labels, ["[S1]", "[S2]", "[D1]", "[D2]", "[D3]", "[D4]"]);
    assert_eq!(project.segments[3].translation, "a companion");
    for (index, row) in project.segments[2..5].iter().enumerate() {
        assert_eq!(
            project.words.copy_number("cat", row.tokens[0].word_id),
            Some(index + 1)
        );
    }
    assert!(!project.words.has_duplicates("dog"));
    assert!(!project.words.has_duplicates("animal"));
    assert_eq!(
        reloaded.lookup_maps().0.expect("definitions")["cat"],
        [2, 3, 4]
    );
}

#[test]
fn replacing_text_copies_only_the_keyword_and_keeps_its_comment_and_formation() {
    let mut session = imported("cat cats");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    let (target, _) = session.token_comment(0, 1).expect("original");
    let original = target.word_id;
    session
        .execute(Command::SetWordComment {
            target,
            comment: "original".into(),
        })
        .expect("comment");
    session
        .import_texts(
            "cats",
            "cats cats\ncats cats",
            "Replaced",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace text");
    let rows = &session.project().segments;
    let copy = rows[2].tokens[0].word_id;
    assert_ne!(copy, original);
    for token in [
        &rows[0].tokens[0],
        &rows[1].tokens[0],
        &rows[1].tokens[1],
        &rows[2].tokens[1],
    ] {
        assert_eq!(token.word_id, original);
    }
    let copied = session.word(copy).expect("second keyword");
    assert_eq!(copied.comment, "original");
    assert_eq!(
        copied.formation,
        session.word(original).expect("first keyword").formation
    );
    let (target, _) = session.token_comment(2, 0).expect("second keyword");
    session
        .execute(Command::SetWordComment {
            target,
            comment: "second".into(),
        })
        .expect("edit copy");
    assert_eq!(
        session.token_comment(1, 0).expect("first keyword").1,
        "original"
    );
    assert_eq!(
        session.token_comment(2, 0).expect("second keyword").1,
        "second"
    );

    // A saved merge is an explicit choice to share the keyword again.
    session
        .execute(Command::MergeWords {
            source: copy,
            destination: original,
        })
        .expect("merge");
    let saved = session.save_snapshot().expect("save merged dictionary");
    session
        .load_json(std::str::from_utf8(&saved.bytes).expect("JSON"))
        .expect("reload");
    assert_eq!(session.resolve_word("cats").expect("one word"), original);
    assert_eq!(
        session.token_comment(2, 0).expect("merged keyword").1,
        "original"
    );
    assert_eq!(session.project().dictionary_item_count(), 2);
}

#[test]
fn failed_keyword_copy_leaves_the_original_project_intact() {
    let mut session = imported("cat");
    gloss(&mut session, "cat", "feline");
    let mut source: serde_json::Value =
        serde_json::from_slice(&session.save_snapshot().expect("save").bytes).expect("project");
    source["last_word_id"] = i64::MAX.into();
    session.load_json(&source.to_string()).expect("load");
    let before = session.save_snapshot().expect("original");
    let error = session
        .import_texts(
            "",
            "cat\ncat",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect_err("no ID for the copy");
    assert!(error.to_string().contains("exhausted"));
    let after = session.save_snapshot().expect("unchanged");
    assert_eq!(after.token, before.token);
    assert_eq!(after.bytes, before.bytes);
}

#[test]
fn ginger_import_matches_all_annotated_tokens_definitions_and_references() {
    let tokenizer = TokenizationRule {
        description: "Ginger".into(),
        command: include_str!("../../sample/ginger.rhai").into(),
        cached_ast: tdector_eval::default_cached_ast(),
    };
    let sentence = tokenizer.tokenize("lela. lela").expect("ordinary sentence");
    assert_eq!(sentence.tokens, ["lela", "lela"]);
    assert_eq!(sentence.separators, [(0, ". ".into())].into());
    let dictionary = include_str!("../../sample/ginger-dict.txt");
    let mut imported = Session::default();
    imported
        .import_texts(
            include_str!("../../sample/ginger.txt"),
            dictionary,
            "Ginger",
            &tokenizer,
        )
        .expect("import both Ginger text files");
    let items = &imported.project().segments[imported.project().sentence_count()..];
    assert_eq!(items.len(), dictionary.lines().count());
    for (item, line) in items.iter().zip(dictionary.lines()) {
        assert_eq!(item.tokens.len(), line.split_whitespace().count(), "{line}");
        assert_eq!(item.display_text(), line.replace('\t', " "));
    }
    let mut annotated = Session::default();
    annotated
        .load_json(include_str!("../../sample/ginger.json"))
        .expect("load annotated Ginger");
    assert_eq!(
        annotated
            .project()
            .tokenizer
            .as_deref()
            .expect("Ginger tokenizer")
            .replace("\r\n", "\n"),
        tokenizer.command.replace("\r\n", "\n")
    );
    assert_eq!(
        imported.project().dictionary_start,
        annotated.project().dictionary_start
    );
    let actual = &imported.project().segments;
    let expected = &annotated.project().segments;
    assert_eq!(actual.len(), expected.len());
    let aappaa = &expected[annotated.project().sentence_count() + 2];
    assert_eq!(
        aappaa.display_text(),
        "aappaa sj. yra lela. yra ja asj. kat yra o gta z ja ahk je hji."
    );
    assert_eq!(aappaa.tokens[1].original, "sj.");
    for (index, word, boundary) in [(3, "lela", ". "), (6, "asj", ". "), (15, "hji", ".")] {
        assert_eq!(aappaa.tokens[index].original, word);
        assert_eq!(aappaa.separators[&index], boundary);
    }
    for (index, (left, right)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(left.separators, right.separators, "row {index}");
        assert_eq!(
            left.tokens.iter().map(|t| &t.original).collect::<Vec<_>>(),
            right.tokens.iter().map(|t| &t.original).collect::<Vec<_>>(),
            "{}",
            annotated.project().segment_label(index),
        );
        // Text import and saved annotations can use different persistent IDs.
        for (a, b) in left.tokens.iter().zip(&right.tokens) {
            assert_eq!(
                imported.project().words.copy_number(&a.original, a.word_id),
                annotated
                    .project()
                    .words
                    .copy_number(&b.original, b.word_id),
                "row {index}, word {}",
                a.original
            );
        }
    }
    assert_eq!(imported.lookup_maps(), annotated.lookup_maps());
}

#[test]
fn explicit_separators_supply_the_entire_boundary_between_words() {
    let rule = TokenizationRule {
        command: r#"fn tokenize(line) {
            [
                [0, "12"], [1, ":"], [0, "30"],
                [0, "a"], [1, "/"], [0, "b"],
                [0, "well"], [1, "-"], [0, "being"],
                [0, "end"], [1, "."], [1, " "], [0, "Next"],
                [0, "東"], [1, ""], [0, "京"]
            ]
        }"#
        .into(),
        ..TokenizationRule::default_whitespace()
    };
    let line = "12:30 a/b well-being end. Next 東京";
    let mut session = Session::default();
    session
        .import_texts(line, line, "Boundaries", &rule)
        .expect("import");
    let snapshot = session.save_snapshot().expect("save");
    session
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");
    for row in &session.project().segments {
        assert_eq!(row.display_text(), line);
        assert_eq!(row.separators[&6], ". ");
        assert_eq!(row.separators[&8], "");
        assert_eq!(row.tokens.len(), 10);
    }
}

#[test]
fn separators_round_trip_on_rows_without_changing_word_identity() {
    let rule = TokenizationRule {
        command: r#"fn tokenize(line) {
            let items = [];
            let words = line.split();
            for (word, index) in words {
                if word == "lela." {
                    items.push([0, "lela"]);
                    items.push([1, if index + 1 < words.len() { ". " } else { "." }]);
                } else {
                    items.push([0, word]);
                }
            }
            items
        }"#
        .into(),
        ..TokenizationRule::default_whitespace()
    };
    let mut session = Session::default();
    session
        .import_texts(
            "lela. lela\nlela lela",
            "key lela.\nkey lela",
            "Pairs",
            &rule,
        )
        .expect("import");
    gloss(&mut session, "lela", "shared");
    let snapshot = session.save_snapshot().expect("save");
    let json: serde_json::Value = serde_json::from_slice(&snapshot.bytes).expect("project");
    assert_eq!(json["version"], 4);
    assert_eq!(
        json["sentences"][0]["separators"],
        serde_json::json!({"0": ". "})
    );
    assert_eq!(json["sentences"][0]["words"], json["sentences"][1]["words"]);
    assert!(json["sentences"][1].get("separators").is_none());
    let entries = &json["dictionary"];
    assert_ne!(entries[0]["keyword"], entries[1]["keyword"]);
    let first = &entries[0]["items"][0];
    let second = &entries[1]["items"][0];
    assert_eq!(first["separators"], serde_json::json!({"1": "."}));
    assert_eq!(first["words"], second["words"]);
    assert!(second.get("separators").is_none());

    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");
    let project = restored.project();
    assert_eq!(project.words.iter().count(), 3);
    assert_eq!(project.base_gloss(&project.segments[0].tokens[0]), "shared");
    assert_eq!(project.segments[0].display_text(), "lela. lela");
    assert_eq!(project.segments[1].display_text(), "lela lela");
    assert_eq!(project.segments[2].display_text(), "key lela.");
    assert_eq!(project.segments[3].display_text(), "key lela");
    let usages = restored.lookup_maps().1.expect("usages");
    assert_eq!(usages["lela"], [0, 1, 2, 3]);
    assert!(!usages.contains_key("lela."));
    assert!(!usages.contains_key("."));
    assert!(
        restored
            .export_typst()
            .contains(r#"align(center, "lela.")"#)
    );
    assert_eq!(
        restored.save_snapshot().expect("save again").bytes,
        snapshot.bytes
    );
}

#[test]
fn ginger_keyword_pop_regroups_live_rows_before_save_and_preserves_ids_on_reload() {
    let mut session = Session::default();
    session
        .load_json(include_str!("../../sample/ginger.json"))
        .expect("Ginger");
    let row = session
        .resolve_segment("D1087".parse().expect("ID"))
        .expect("dictionary row");
    assert_eq!(session.project().segments[row].tokens[0].original, "uxin");
    session
        .execute(Command::SetSegmentComment {
            segment: row,
            comment: "edited meaning".into(),
        })
        .expect("mark row");
    let before = session.lookup_maps();
    let outcome = session
        .execute_with_row_moves(Command::PopFormationRule {
            segment: row,
            token: 0,
        })
        .expect("pop keyword formation");
    assert_eq!(outcome.moved_segments.len(), 3);
    assert_eq!(outcome.moved_segments[&row], row - 2);
    assert_ne!(session.lookup_maps(), before);
    // The two meanings of uxaux must already be adjacent before saving.
    for (id, keyword) in [
        ("D1084", "uxaux"),
        ("D1085", "uxaux"),
        ("D1086", "uxauxf"),
        ("D1087", "uxi"),
    ] {
        let index = session
            .resolve_segment(id.parse().expect("ID"))
            .expect("row");
        let item = &session.project().segments[index];
        assert_eq!(item.tokens[0].original, keyword, "{id}");
        assert_eq!(item.comment == "edited meaning", id == "D1085", "{id}");
    }
    let saved = session.save_snapshot().expect("save");
    let mut reloaded = Session::default();
    reloaded
        .load_json(std::str::from_utf8(&saved.bytes).expect("UTF-8"))
        .expect("reload");
    let actual = &reloaded.project().segments;
    let expected = &session.project().segments;
    assert_eq!(actual.len(), expected.len());
    for (index, (after, before)) in actual.iter().zip(expected).enumerate() {
        let id = session.project().segment_label(index);
        assert_eq!(after.comment, before.comment, "{id}");
        assert_eq!(after.translation, before.translation, "{id}");
        assert!(
            after
                .tokens
                .iter()
                .map(|t| &t.original)
                .eq(before.tokens.iter().map(|t| &t.original)),
            "{id}"
        );
    }
    assert_eq!(reloaded.lookup_maps(), session.lookup_maps());
    assert_eq!(
        reloaded.save_snapshot().expect("save again").bytes,
        saved.bytes
    );
}

#[test]
fn identical_formations_keep_distinct_keywords_until_explicit_merge() {
    let mut session = Session::default();
    let project = serde_json::json!({
        "version":3,
        "formation":[{"description":"Plural","type":"inflection","command":r#"fn transform(word) { word + "s" }"#}],
        "vocabulary":{
            "original":[{"word":"cat","meaning":""},{"word":"cats","meaning":""}],
            "formatted":[{"word":[0,0]}]
        },
        "sentences":[],
        "dictionary":[
            {"keyword":1,"items":[{"words":[],"meaning":"plain"}]},
            {"keyword":0,"items":[{"words":[],"meaning":"singular"}]},
            {"keyword":-1,"items":[{"words":[],"meaning":"derived"}]}
        ]
    });
    session
        .load_json(&project.to_string())
        .expect("distinct references");
    let before = session.lookup_maps().0.expect("headwords");
    assert_eq!(before["cats"], [0, 2]);
    let revision = session.text_revision();
    session
        .execute(Command::ApplyFormationById {
            word_id: 2,
            parent_id: 1,
            rule: 0,
        })
        .unwrap();
    assert_eq!(session.text_revision(), revision);
    assert_eq!(session.lookup_maps().0.unwrap()["cats"], [0, 2]);
    session
        .execute(Command::MergeWords {
            source: 3,
            destination: 2,
        })
        .unwrap();
    assert_ne!(session.text_revision(), revision);
    let after = session.lookup_maps().0.expect("updated headwords");
    assert_eq!(after["cats"], [0, 1]);
    assert_eq!(after["cat"], [2]);
    assert_eq!(session.project().segments[0].translation, "plain");
    assert_eq!(session.project().segments[1].translation, "derived");
}

#[test]
fn dictionary_similarity_uses_only_the_body_on_both_sides() {
    let mut session = Session::default();
    session
        .import_texts(
            "cat\nfurry pet",
            "cat furry pet\ncat tool\ndog furry pet\nempty",
            "Example",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import");
    for index in [0, 3, 5] {
        assert!(
            session
                .similar_segments(index, 10)
                .expect("query")
                .is_empty()
        );
    }
    for index in [1, 2, 4] {
        let matches = session.similar_segments(index, 10).expect("query");
        assert_eq!(matches.len(), 2);
        assert!(matches.iter().all(|(other, score)| {
            *other != index && [1, 2, 4].contains(other) && *score > 0.999
        }));
    }
    assert_eq!(
        session.lookup_maps().1.expect("references")["cat"],
        [0, 2, 3]
    );
}

#[test]
fn invalid_dictionary_keywords_report_the_physical_line_and_keep_the_session() {
    let mut session = imported("original");
    let before = session.save_snapshot().expect("original project");
    let rule = TokenizationRule {
        description: "Skip one line and emit invalid keywords".into(),
        command: r#"
            fn tokenize(line) {
                if line == "skip" { return []; }
                if line == "empty" { return [[0, ""]]; }
                if line == "spaces" { return [[0, "  "], [0, line]]; }
                if line == "missing" { return [[0, ""], [0, line]]; }
                [[0, line]]
            }
        "#
        .into(),
        cached_ast: tdector_eval::default_cached_ast(),
    };
    for keyword in ["empty", "spaces", "missing"] {
        let dictionary = format!("keyword-only\r\n\r\nskip\r\n{keyword}");
        let error = session
            .import_texts("new", &dictionary, "Replacement", &rule)
            .expect_err("a blank keyword cannot be annotated");
        assert!(matches!(error, Error::InvalidInput(_)));
        assert!(error.to_string().contains("Dictionary line 4"), "{error}");
    }
    assert!(session.import_text("empty", "Empty", &rule).is_err());
    let after = session.save_snapshot().expect("unchanged project");
    assert_eq!(after.bytes, before.bytes);
    assert_eq!(after.token, before.token);
}

#[test]
fn popping_a_matching_sentence_token_cannot_blank_a_dictionary_keyword() {
    let mut session = Session::default();
    let project = serde_json::json!({
        "version": 3,
        "formation": [
            {"description":"Empty","type":"inflection","command":"fn transform(word) { \"\" }"},
            {"description":"Add","type":"inflection","command":"fn transform(word) { word + \"a\" }"}
        ],
        "vocabulary": {
            "original":[{"word":"base","meaning":""}],
            "formatted":[{"word":[0,0,1]}]
        },
        "sentences":[{"words":[-1],"meaning":""}],
        "dictionary":[{"keyword":-1,"items":[{"words":[],"meaning":""}]}]
    });
    session
        .load_json(&project.to_string())
        .expect("nonblank final form");
    let before = session.save_snapshot().expect("snapshot");
    let error = session
        .execute(Command::PopFormationRule {
            segment: 0,
            token: 0,
        })
        .expect_err("the edit affects all matching occurrences");
    assert!(error.to_string().contains("dictionary keyword"));
    let after = session.save_snapshot().expect("snapshot");
    assert_eq!(after.bytes, before.bytes);
    assert_eq!(after.token, before.token);
}

#[test]
fn dictionary_only_projects_start_at_d1_and_allow_empty_bodies() {
    let mut session = Session::default();
    session
        .import_texts(
            "",
            "cat\ncat",
            "Example",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import dictionary");
    let rows = &session.project().segments;
    assert_ne!(rows[0].tokens[0].word_id, rows[1].tokens[0].word_id);
    assert_eq!(session.project().segment_label(0), "[D1]");
    assert_eq!(session.project().segment_label(1), "[D2]");
    assert_eq!(
        session
            .resolve_segment("D1".parse().expect("ID"))
            .expect("first item"),
        0
    );
    assert!(session.resolve_segment("S1".parse().expect("ID")).is_err());
    let largest = format!("D{}", usize::MAX).parse().expect("largest ID");
    assert!(session.resolve_segment(largest).is_err());
    assert!(session.similar_segments(0, 10).expect("query").is_empty());
}

fn imported(content: &str) -> Session {
    let mut session = Session::default();
    session
        .import_text(content, "Example", &TokenizationRule::default_whitespace())
        .expect("import text");
    session
}

#[test]
fn translated_count_follows_the_current_root_for_each_occurrence() {
    let mut s = imported("cats cats\ndog\ncat");
    gloss(&mut s, "cats", "old gloss");
    gloss(&mut s, "dog", "canine");
    let sort = SortMode {
        field: SortField::TranslatedCount,
        direction: SortDirection::Ascending,
    };
    assert_eq!(s.filtered_indices("", sort), [2, 1, 0]);
    rule(&mut s, "Plural", r#"fn transform(word) { word + "s" }"#);
    apply(&mut s, "cats", "cat", 0);
    assert_eq!(s.filtered_indices("", sort), [0, 2, 1]);

    // The new standalone cats and the derived cats now have different roots.
    s.execute(Command::CopyWord {
        segment: 0,
        token: 0,
    })
    .expect("copy one occurrence");
    s.execute(Command::RemoveFormationRule {
        segment: 0,
        token: 0,
    })
    .expect("detach the copy");
    assert_eq!(s.filtered_indices("", sort), [2, 0, 1]);
    gloss(&mut s, "cat", "feline");
    assert_eq!(s.filtered_indices("", sort), [1, 2, 0]);
}

fn comment_target(session: &Session, spelling: &str) -> CommentTarget {
    let word_id = session.resolve_word(spelling).unwrap();
    CommentTarget {
        word_id,
        word: spelling.into(),
        derived: session.word(word_id).unwrap().formation.is_some(),
    }
}

fn gloss(session: &mut Session, word: &str, meaning: &str) {
    session
        .execute(Command::SetGloss {
            word: word.into(),
            meaning: meaning.into(),
        })
        .expect("set gloss");
}

fn rule(session: &mut Session, description: &str, command: &str) {
    session
        .execute(Command::CreateFormationRule {
            description: description.into(),
            rule_type: FormationType::Inflection,
            command: command.into(),
        })
        .expect("create rule");
}

fn apply(session: &mut Session, word: &str, base: &str, index: usize) {
    session
        .execute(Command::ApplyFormationRule {
            word: word.into(),
            base_word: base.into(),
            rule: index,
        })
        .expect("apply rule");
}

#[test]
fn mutation_revision_noops_and_sessions_are_independent() {
    let mut first = imported("cat");
    let second = Session::default();
    assert!(first.is_dirty());
    assert!(!second.is_dirty());
    let revision = first.revision();
    assert!(
        !first
            .execute(Command::SetTranslation {
                segment: 0,
                translation: String::new()
            })
            .expect("no-op")
    );
    assert_eq!(first.revision(), revision);
    assert!(
        first
            .execute(Command::SetTranslation {
                segment: 0,
                translation: "a cat".into()
            })
            .expect("edit")
    );
    assert_eq!(first.revision(), revision + 1);
    let saved = first.save_snapshot().expect("snapshot");
    assert!(first.acknowledge_saved(saved.token));
    assert!(!first.is_dirty());
    assert!(
        !first
            .execute(Command::SetTranslation {
                segment: 0,
                translation: "a cat".into()
            })
            .expect("no-op")
    );
    assert!(!first.is_dirty());
    assert_eq!(second.revision(), 0);
}

#[test]
fn failed_import_and_load_preserve_project_revision_dirty_and_lookups() {
    let mut session = imported("cat cat\ndog");
    let before = session.save_snapshot().expect("snapshot");
    session.acknowledge_saved(before.token);
    let maps = session.lookup_maps();
    let revision = session.revision();
    let failing = TokenizationRule {
        description: "Fails on second line".into(),
        command: r#"fn tokenize(line) { if line == "bad" { throw "bad input"; } [[0, line]] }"#
            .into(),
        cached_ast: tdector_eval::default_cached_ast(),
    };
    assert!(
        session
            .import_text("good\nbad", "Replacement", &failing)
            .is_err()
    );
    for json in [
        "not json",
        r#"{"version":999}"#,
        r#"{"version":2,"vocabulary":{"original":[]},"sentences":[{"words":[2],"meaning":""}]}"#,
        r#"{"version":2,"formation":[{"description":"throw","type":"inflection","command":"fn transform(word) { throw \"failure\"; }"}],"vocabulary":{"original":[{"word":"cat","meaning":"animal"}],"formatted":[{"word":[0,0],"comment":""}]},"sentences":[{"words":[-1],"meaning":""}]}"#,
    ] {
        assert!(session.load_json(json).is_err());
    }
    assert_eq!(
        session.save_snapshot().expect("snapshot").bytes,
        before.bytes
    );
    assert_eq!(session.lookup_maps(), maps);
    assert_eq!(session.revision(), revision);
    assert!(!session.is_dirty());
}

#[test]
fn failed_formation_and_invalid_indices_do_not_mutate() {
    let mut session = imported("cat cats");
    gloss(&mut session, "cat", "animal");
    rule(
        &mut session,
        "Throw",
        "fn transform(word) { throw \"failure\"; }",
    );
    let before = session.save_snapshot().expect("snapshot");
    let revision = session.revision();
    assert!(
        session
            .execute(Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0
            })
            .is_err()
    );
    for command in [
        Command::ApplyFormationRule {
            word: "cats".into(),
            base_word: "cat".into(),
            rule: 99,
        },
        Command::SetTranslation {
            segment: 99,
            translation: "wrong".into(),
        },
        Command::SetSegmentComment {
            segment: 99,
            comment: "wrong".into(),
        },
        Command::RemoveFormationRule {
            segment: 0,
            token: 99,
        },
    ] {
        assert!(matches!(
            session.execute(command),
            Err(Error::InvalidIndex { .. })
        ));
    }
    assert!(session.similar_segments(99, 10).is_err());
    assert!(session.formation_chain(99, 0).is_err());
    assert_eq!(
        session.save_snapshot().expect("snapshot").bytes,
        before.bytes
    );
    assert_eq!(session.revision(), revision);
}

#[test]
fn removing_formation_keeps_the_spelling_and_comment_after_reload() {
    let mut session = Session::default();
    session
        .import_texts(
            "cats catsx catsx",
            "cat root\ncatsx marked",
            "Example",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import");
    gloss(&mut session, "cat", "animal");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    rule(
        &mut session,
        "Marker",
        r#"fn transform(word) { word + "x" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    apply(&mut session, "catsx", "cats", 1);
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "catsx"),
            comment: "keep note".into(),
        })
        .expect("comment");
    let before = session.save_snapshot().expect("save");
    assert!(session.acknowledge_saved(before.token));
    let text_revision = session.text_revision();
    let remove = Command::RemoveFormationRule {
        segment: 0,
        token: 1,
    };
    let outcome = session
        .execute_with_row_moves(remove.clone())
        .expect("remove");
    assert!(outcome.changed && outcome.moved_segments.is_empty());
    assert_eq!(
        session.project().segments[0].display_text(),
        "cats catsx catsx"
    );
    assert!(session.is_dirty());
    assert_eq!(session.text_revision(), text_revision);
    assert!(!session.execute(remove).expect("already plain"));

    let snapshot = session.save_snapshot().expect("save");
    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");
    for session in [&mut session, &mut restored] {
        let project = session.project();
        assert_eq!(project.segments[0].display_text(), "cats catsx catsx");
        assert_eq!(project.segments[2].dictionary_keyword(), Some("catsx"));
        assert_eq!(
            project.words.matching("cat").next().expect("cat").gloss,
            "animal"
        );
        assert!(
            project
                .words
                .matching("catsx")
                .all(|w| w.formation.is_none())
        );
        assert_eq!(
            session.formation_chain(0, 0).expect("plural")[0].result,
            "cats"
        );
        for (segment, token) in [(0, 1), (0, 2), (2, 0)] {
            assert!(
                session
                    .formation_chain(segment, token)
                    .expect("plain")
                    .is_empty()
            );
            let (target, comment) = session.token_comment(segment, token).expect("comment");
            assert!(!target.derived && target.word == "catsx");
            assert_eq!(comment, "keep note");
        }
        let (definitions, usages) = session.lookup_maps();
        assert_eq!(definitions.expect("definitions")["catsx"], [2]);
        assert_eq!(usages.expect("usages")["catsx"], [0, 2]);
    }
}

fn cats_with_two_derivations(plain: &str, shared: &str) -> Session {
    let project = serde_json::json!({
        "version": 3,
        "formation": [
            {"description":"Plural","type":"inflection","command":r#"fn transform(word) { word + "s" }"#},
            {"description":"Suffix","type":"inflection","command":r#"fn transform(word) { word + "ts" }"#}
        ],
        "vocabulary": {
            "original": [
                {"word":"cats","meaning":"group","comment":plain},
                {"word":"cat","meaning":"animal"}, {"word":"ca","meaning":""}
            ],
            "formatted": [{"word":[1,0],"comment":shared},{"word":[2,1],"comment":shared}]
        },
        "sentences": [{"words":[0,-1,-2],"meaning":""}],
        "dictionary": []
    });
    let mut session = Session::default();
    session.load_json(&project.to_string()).expect("load");
    session
}

#[test]
fn reapplying_a_detached_formation_keeps_the_original_owners_after_reload() {
    let mut session = cats_with_two_derivations("plain", "shared");
    for _ in 0..2 {
        session
            .execute(Command::RemoveFormationRule {
                segment: 0,
                token: 1,
            })
            .unwrap();
        assert_eq!(session.token_comment(0, 0).unwrap().1, "plain");
        assert_eq!(session.token_comment(0, 1).unwrap().1, "shared");
        session
            .execute(Command::ApplyFormationById {
                word_id: 4,
                parent_id: 2,
                rule: 0,
            })
            .unwrap();
        let saved = session.save_snapshot().unwrap();
        session
            .load_json(std::str::from_utf8(&saved.bytes).unwrap())
            .unwrap();
        assert_eq!(session.token_comment(0, 1).unwrap().1, "shared");
    }
}

#[test]
fn detaching_equal_notes_keeps_them_independent_until_merge() {
    let mut session = cats_with_two_derivations("plain", "shared");
    for token in [1, 2] {
        session
            .execute(Command::RemoveFormationRule { segment: 0, token })
            .unwrap();
        assert_eq!(session.token_comment(0, token).unwrap().1, "shared");
        assert_eq!(session.token_comment(0, 0).unwrap().1, "plain");
    }
    session
        .execute(Command::MergeWords {
            source: 5,
            destination: 4,
        })
        .unwrap();
    assert_eq!(session.token_comment(0, 1).unwrap().1, "shared");
    session
        .execute(Command::MergeWords {
            source: 4,
            destination: 1,
        })
        .unwrap();
    for token in 0..3 {
        assert_eq!(session.token_comment(0, token).unwrap().1, "plain");
    }
}

#[test]
fn popping_two_step_formation_removes_only_last_step_and_updates_matching_occurrences() {
    let mut session = imported("cats catsx catsx\ncat");
    gloss(&mut session, "cat", "animal");
    gloss(&mut session, "cats", "animals");
    gloss(&mut session, "catsx", "marked animals");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    rule(
        &mut session,
        "Marker",
        r#"fn transform(word) { word + "x" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    apply(&mut session, "catsx", "cats", 1);
    let catsx = session.resolve_word("catsx").unwrap();
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "catsx"),
            comment: "keep note".into(),
        })
        .expect("comment");
    let chain = session.formation_chain(0, 1).expect("chain");
    assert_eq!(
        chain
            .iter()
            .map(|step| step.result.as_str())
            .collect::<Vec<_>>(),
        ["cats", "catsx"]
    );
    let maps = session.lookup_maps().1.expect("usage map");
    assert_eq!(maps.get("catsx"), Some(&vec![0]));
    session
        .execute(Command::PopFormationRule {
            segment: 0,
            token: 1,
        })
        .expect("remove last step");
    for token in &session.project().segments[0].tokens {
        assert_eq!(token.original, "cats");
        let annotation = tdector_app::annotate_token(session.project(), token);
        assert_eq!(annotation.base_word, "cat");
        assert_eq!(annotation.formation_rule_indices, [0]);
    }
    assert_eq!(session.token_comment(0, 0).unwrap().1, "");
    assert_eq!(session.word(catsx).unwrap().comment, "keep note");
    let maps = session.lookup_maps().1.expect("usage map");
    assert!(!maps.contains_key("catsx"));
    assert_eq!(maps.get("cats"), Some(&vec![0]));
    assert!(
        session
            .filtered_indices("catsx", SortMode::DEFAULT)
            .is_empty()
    );
    session
        .execute(Command::PopFormationRule {
            segment: 0,
            token: 0,
        })
        .expect("remove final step");
    assert!(
        session.project().segments[0]
            .tokens
            .iter()
            .all(|token| token.original == "cat" && session.project().formation(token).is_none())
    );
    assert_eq!(session.token_comment(0, 0).unwrap().1, "");
    assert_eq!(session.word(catsx).unwrap().comment, "keep note");
    assert_eq!(
        session
            .project()
            .base_gloss(&session.project().segments[0].tokens[0]),
        "animal"
    );
    assert!(session.save_snapshot().is_ok());
}

#[test]
fn replacement_keeps_an_unglossed_word_comment_after_save_and_reload() {
    let mut session = Session::default();
    let rule = TokenizationRule::default_whitespace();
    session
        .import_texts("", "cat animal", "Dictionary", &rule)
        .expect("import dictionary");
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "cat"),
            comment: "feline note".into(),
        })
        .expect("annotate without a gloss");
    let original = session.save_snapshot().expect("original");
    assert!(session.acknowledge_saved(original.token));
    assert!(
        session
            .project()
            .base_gloss(&session.project().segments[0].tokens[0])
            .is_empty()
    );

    session
        .import_text("dog", "Replacement", &rule)
        .expect("replace without reloading");
    let snapshot = session.save_snapshot().expect("replacement");
    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");
    assert_eq!(
        restored
            .word(restored.resolve_word("cat").unwrap())
            .unwrap()
            .comment,
        "feline note"
    );
    assert!(
        restored
            .word(restored.resolve_word("cat").expect("cat ID"))
            .expect("cat")
            .gloss
            .is_empty()
    );
    assert!(
        restored
            .word(restored.resolve_word("animal").expect("animal ID"))
            .expect("animal")
            .gloss
            .is_empty()
    );
    assert!(
        !restored
            .lookup_maps()
            .1
            .expect("usages")
            .contains_key("cat")
    );
    assert_eq!(
        restored.save_snapshot().expect("save again").bytes,
        snapshot.bytes
    );
}

#[test]
fn replacement_keeps_derived_words_and_their_rule_ids() {
    let mut session = imported("cat cats catsx");
    gloss(&mut session, "cat", "animal");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    rule(
        &mut session,
        "Marker",
        r#"fn transform(word) { word + "x" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    apply(&mut session, "catsx", "cats", 1);
    let target = comment_target(&session, "catsx");
    session
        .execute(Command::SetWordComment {
            target: target.clone(),
            comment: "marked plural".into(),
        })
        .expect("annotate before the first save");
    session
        .import_texts(
            "",
            "dog",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace with dictionary");
    let snapshot = session.save_snapshot().expect("save");
    let json: serde_json::Value = serde_json::from_slice(&snapshot.bytes).expect("JSON");
    assert_eq!(
        json["words"][2]["formation"],
        serde_json::json!({"parent_id":2,"rule_id":2})
    );
    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");
    assert_eq!(restored.word(3).unwrap().comment, "marked plural");
    assert!(
        !restored
            .lookup_maps()
            .1
            .expect("usage")
            .contains_key("catsx")
    );
    assert_eq!(
        restored.save_snapshot().expect("save again").bytes,
        snapshot.bytes
    );
    restored
        .execute(Command::SetWordComment {
            target,
            comment: String::new(),
        })
        .expect("clear comment");
    let cleared: serde_json::Value =
        serde_json::from_slice(&restored.save_snapshot().expect("save").bytes).expect("JSON");
    assert_eq!(cleared["words"][2]["comment"], "");
    assert_eq!(
        cleared["words"][2]["formation"],
        json["words"][2]["formation"]
    );

    // Reusing the final word also keeps its implicit parents.
    session
        .import_text(
            "catsx",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace with just the final form");
    let snapshot = session.save_snapshot().expect("save final form");
    session
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload with stable rules");
    apply(&mut session, "catsx", "cats", 1);
    let token = &session.project().segments[0].tokens[0];
    let annotation = tdector_app::annotate_token(session.project(), token);
    assert_eq!(annotation.base_word, "cat");
    assert_eq!(annotation.formation_rule_indices, [0, 1]);
    assert_eq!(
        session.token_comment(0, 0).expect("comment").1,
        "marked plural"
    );
    assert!(
        !session
            .lookup_maps()
            .1
            .expect("usages")
            .contains_key("cats")
    );
    let revision = session.revision();
    apply(&mut session, "catsx", "cats", 1);
    assert_eq!(session.revision(), revision);
}

#[test]
fn replacement_can_use_a_retained_base_without_creating_an_occurrence() {
    let mut session = imported("play replay replaying");
    gloss(&mut session, "play", "perform");
    rule(
        &mut session,
        "Repeat",
        r#"fn transform(word) { "re" + word }"#,
    );
    rule(
        &mut session,
        "Progressive",
        r#"fn transform(word) { word + "ing" }"#,
    );
    apply(&mut session, "replay", "play", 0);
    apply(&mut session, "replaying", "replay", 1);
    for (word, comment) in [("replay", "intermediate"), ("replaying", "final")] {
        session
            .execute(Command::SetWordComment {
                target: comment_target(&session, word),
                comment: comment.into(),
            })
            .expect("annotate derivation");
    }
    session
        .import_texts(
            "",
            "replaying",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace with dictionary");
    let snapshot = session.save_snapshot().expect("save");
    session
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload");

    // Both identities and rule ordering survive text replacement.
    assert!(
        session
            .execute(Command::ApplyFormationRule {
                word: "replay".into(),
                base_word: "play".into(),
                rule: 0
            })
            .unwrap_err()
            .to_string()
            .contains("no token occurrences")
    );
    apply(&mut session, "replaying", "replay", 1);
    assert!(!session.is_dirty());
    let snapshot = session.save_snapshot().expect("save restored chain");
    session
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
        .expect("reload restored chain");
    let token = &session.project().segments[0].tokens[0];
    let annotation = tdector_app::annotate_token(session.project(), token);
    assert_eq!(annotation.base_word, "play");
    assert_eq!(annotation.formation_descriptions, ["Repeat", "Progressive"]);
    assert_eq!(annotation.editable_comment, "final");
    assert_eq!(
        session
            .word(session.resolve_word("replay").unwrap())
            .unwrap()
            .comment,
        "intermediate"
    );
    let (definitions, usages) = session.lookup_maps();
    assert!(!definitions.expect("definitions").contains_key("replay"));
    assert!(!usages.expect("usages").contains_key("replay"));

    // A retained base also works for a new word with no saved chain of its own.
    session
        .import_text("replayed", "Other", &TokenizationRule::default_whitespace())
        .expect("replace with sentence");
    rule(
        &mut session,
        "Past",
        r#"fn transform(word) { word + "ed" }"#,
    );
    apply(&mut session, "replayed", "replay", 2);
    assert_eq!(
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[0])
            .formation_rule_indices,
        [0, 2]
    );
}

#[test]
fn replacement_preserves_ambiguous_bases_in_either_occurrence_order() {
    fn assert_ambiguous(session: &mut Session) {
        let before = session.save_snapshot().expect("snapshot");
        let error = session
            .execute(Command::ApplyFormationRule {
                word: "stems".into(),
                base_word: "stem".into(),
                rule: 1,
            })
            .expect_err("neither root can be inferred");
        assert!(matches!(error, Error::InvalidInput(_)));
        assert_eq!(
            error.to_string(),
            "Word 'stem' has multiple IDs. Choose a specific word."
        );
        let after = session.save_snapshot().expect("unchanged snapshot");
        assert_eq!(after.bytes, before.bytes);
        assert_eq!(after.token, before.token);
    }

    for (first, second) in [(-1, -2), (-2, -1)] {
        let project = serde_json::json!({
            "version": 3,
            "formation": [
                {"description":"Middle","type":"inflection","command":r#"fn transform(word) { "stem" }"#},
                {"description":"Plural","type":"inflection","command":r#"fn transform(word) { word + "s" }"#}
            ],
            "vocabulary": {
                "original":[
                    {"word":"one","meaning":"first definition"},
                    {"word":"two","meaning":"second definition"},
                    {"word":"stems","meaning":""}
                ],
                "formatted":[
                    {"word":[0,0],"comment":"shared"},
                    {"word":[1,0],"comment":"shared"}
                ]
            },
            "sentences":[{"words":[first, second, first, 2],"meaning":""}],
            "dictionary":[]
        });
        let mut session = Session::default();
        session.load_json(&project.to_string()).expect("load");
        assert_ambiguous(&mut session);
        for (sentences, dictionary) in [("", "stems"), ("stems", "")] {
            session
                .import_texts(
                    sentences,
                    dictionary,
                    "Replacement",
                    &TokenizationRule::default_whitespace(),
                )
                .expect("replace text");
            assert_ambiguous(&mut session);
            let snapshot = session.save_snapshot().expect("save");
            let saved: serde_json::Value = serde_json::from_slice(&snapshot.bytes).expect("JSON");
            let stems: Vec<_> = saved["words"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|w| w["spelling"] == "stem")
                .collect();
            assert_eq!(stems.len(), 2);
            assert_ne!(stems[0]["id"], stems[1]["id"]);
            assert_eq!(stems[0]["comment"], "shared");
            assert_eq!(stems[1]["comment"], "shared");
            session
                .load_json(std::str::from_utf8(&snapshot.bytes).expect("UTF-8"))
                .expect("reload");
            assert_ambiguous(&mut session);
            assert_eq!(
                session.save_snapshot().expect("save again").bytes,
                snapshot.bytes
            );
            assert!(
                !session
                    .lookup_maps()
                    .1
                    .expect("usages")
                    .contains_key("stem")
            );
        }
    }
}

#[test]
fn distinct_rule_sequences_survive_when_only_one_chain_is_active() {
    let project = serde_json::json!({
        "version": 3,
        "formation": [
            {"description":"A","type":"inflection","command":r#"fn transform(word) { "stem" }"#},
            {"description":"B","type":"inflection","command":r#"fn transform(word) { "stem" }"#},
            {"description":"Plural","type":"inflection","command":r#"fn transform(word) { word + "s" }"#}
        ],
        "vocabulary": {
            "original":[{"word":"one","meaning":""}],
            "formatted":[{"word":[0,0,2],"comment":"shared"},{"word":[0,1,2]}]
        },
        "sentences":[{"words":[-1],"meaning":""}],
        "dictionary":[]
    });
    let mut session = Session::default();
    session.load_json(&project.to_string()).expect("load");
    let originals: Vec<_> = session.project().words.matching("stems").cloned().collect();
    assert_eq!(originals.len(), 2);
    assert_eq!(originals[0].comment, "shared");
    assert_eq!(originals[1].comment, "");
    session
        .import_text(
            "stem stems",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .unwrap();
    assert!(session.resolve_word("stem").is_err());
    assert!(session.resolve_word("stems").is_err());
    for (i, expected) in [(0, [0, 2]), (1, [1, 2])] {
        session
            .execute(Command::AssignWord {
                segment: 0,
                token: 1,
                word_id: originals[i].id,
            })
            .unwrap();
        let snapshot = session.save_snapshot().unwrap();
        session
            .load_json(std::str::from_utf8(&snapshot.bytes).unwrap())
            .unwrap();
        let annotation = tdector_app::annotate_token(
            session.project(),
            &session.project().segments[0].tokens[1],
        );
        assert_eq!(annotation.formation_rule_indices, expected);
        assert_eq!(annotation.editable_comment, originals[i].comment);
        for word in &originals {
            assert_eq!(session.word(word.id).unwrap(), word);
        }
    }
    session
        .execute(Command::PopFormationRule {
            segment: 0,
            token: 1,
        })
        .unwrap();
    assert_eq!(session.word(originals[0].id).unwrap().comment, "shared");
}

#[test]
fn switching_commented_chains_after_replacement_keeps_both_restorable() {
    let project = serde_json::json!({
        "version": 3,
        "formation": [
            {"description":"Append","type":"inflection","command":r#"fn transform(word) { word + "x" }"#},
            {"description":"Finish","type":"inflection","command":r#"fn transform(word) { "same" }"#}
        ],
        "vocabulary": {
            "original":[{"word":"first","meaning":"one"},{"word":"second","meaning":"two"}],
            "formatted":[{"word":[0,0,1],"comment":"shared"},{"word":[1,0,1],"comment":"shared"}]
        },
        "sentences":[{"words":[-1,-2],"meaning":""}],
        "dictionary":[]
    });
    let mut session = Session::default();
    session.load_json(&project.to_string()).expect("load");
    session
        .import_texts(
            "same",
            "same",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace");

    for root in ["first", "second", "first"] {
        let id = session
            .project()
            .words
            .matching("same")
            .find(|w| {
                session
                    .project()
                    .words
                    .ancestors(w.id)
                    .last()
                    .unwrap()
                    .spelling
                    == root
            })
            .unwrap()
            .id;
        for segment in 0..2 {
            session
                .execute(Command::AssignWord {
                    segment,
                    token: 0,
                    word_id: id,
                })
                .unwrap();
        }
        let snapshot = session.save_snapshot().unwrap();
        session
            .load_json(std::str::from_utf8(&snapshot.bytes).unwrap())
            .unwrap();
        assert_eq!(
            session
                .project()
                .words
                .matching("same")
                .filter(|w| w.formation.is_some())
                .count(),
            2
        );
        for row in &session.project().segments {
            let annotation = tdector_app::annotate_token(session.project(), &row.tokens[0]);
            assert_eq!(annotation.base_word, root);
            assert_eq!(annotation.editable_comment, "shared");
            assert_eq!(annotation.formation_descriptions, ["Append", "Finish"]);
        }
    }
}

#[test]
fn saved_chain_prefix_must_match_the_base_and_be_unambiguous() {
    let project = serde_json::json!({
        "version": 3,
        "formation": [
            {"description":"Middle","type":"inflection","command":r#"fn transform(word) { "middle" }"#},
            {"description":"Final","type":"inflection","command":r#"fn transform(word) { "final" }"#}
        ],
        "vocabulary": {
            "original":[{"word":"one","meaning":""},{"word":"two","meaning":""},{"word":"final","meaning":""}],
            "formatted":[
                {"word":[0,0],"comment":"middle from one"},
                {"word":[1,0,1],"comment":"final via middle from two"}
            ]
        },
        "sentences":[{"words":[2],"meaning":""}],
        "dictionary":[]
    });
    let mut session = Session::default();
    session
        .load_json(&project.to_string())
        .expect("load conflicting chains");
    let before = session.save_snapshot().expect("snapshot");
    for (base, reason) in [
        ("other", "not in the vocabulary"),
        ("middle", "multiple IDs"),
    ] {
        let error = session
            .execute(Command::ApplyFormationRule {
                word: "final".into(),
                base_word: base.into(),
                rule: 1,
            })
            .expect_err("the final rule alone cannot identify a valid base");
        assert!(error.to_string().contains(reason), "{error}");
    }
    let after = session.save_snapshot().expect("unchanged snapshot");
    assert_eq!(after.bytes, before.bytes);
    assert_eq!(after.token, before.token);
}

#[test]
fn mismatched_formation_is_rejected_and_reapplying_same_rule_is_a_noop() {
    let mut session = imported("cats dog");
    gloss(&mut session, "cat", "animal");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    let revision = session.revision();
    assert!(
        session
            .execute(Command::ApplyFormationRule {
                word: "dog".into(),
                base_word: "cat".into(),
                rule: 0
            })
            .is_err()
    );
    assert_eq!(session.revision(), revision);
    apply(&mut session, "cats", "cat", 0);
    let revision = session.revision();
    assert!(
        !session
            .execute(Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0
            })
            .expect("repeat")
    );
    assert_eq!(session.revision(), revision);
}

#[test]
fn save_acknowledgment_rejects_edits_replacements_and_other_sessions() {
    let mut session = imported("cat");
    let mut other = imported("cat");
    let first = session.save_snapshot().expect("snapshot");
    assert!(!other.acknowledge_saved(first.token));
    gloss(&mut session, "cat", "animal");
    assert!(!session.acknowledge_saved(first.token));
    assert!(session.is_dirty());
    let edited = session.save_snapshot().expect("snapshot");
    session
        .import_text(
            "dog",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replacement");
    assert!(!session.acknowledge_saved(edited.token));
    let replacement = session.save_snapshot().expect("snapshot");
    session
        .load_json(std::str::from_utf8(&replacement.bytes).expect("json"))
        .expect("load");
    assert!(!session.acknowledge_saved(replacement.token));
    assert!(!session.is_dirty());
    gloss(&mut session, "dog", "canine");
    assert!(!session.acknowledge_saved(replacement.token));
    let current = session.save_snapshot().expect("snapshot");
    assert!(session.acknowledge_saved(current.token));
    assert!(!session.is_dirty());
}

#[test]
fn queries_run_without_rendering_and_rebuild_after_replacement() {
    let mut session = imported("cat dog\ncat dog\nbird fly");
    let related = session.similar_segments(0, 10).expect("similar sentences");
    assert!(related.iter().any(|(index, _)| *index == 1));
    assert_eq!(session.filtered_indices("dog", SortMode::DEFAULT), [0, 1]);
    assert!(!session.similar_tokens("cat").is_empty());
    session
        .import_text(
            "bird fly\ncat dog\nbird fly",
            "Replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("replace");
    let related = session
        .similar_segments(0, 10)
        .expect("recomputed similarity");
    assert!(related.iter().any(|(index, _)| *index == 2));
    assert!(!related.iter().any(|(index, _)| *index == 1));
    assert_eq!(
        session.lookup_maps().1.expect("usages").get("cat"),
        Some(&vec![1])
    );
    session
        .execute(Command::SetTranslation {
            segment: 2,
            translation: "avian".into(),
        })
        .expect("translation");
    assert_eq!(session.filtered_indices("avian", SortMode::DEFAULT), [2]);
}

#[test]
fn persistence_and_export_are_available_without_a_ui() {
    let mut session = imported("cat cats");
    gloss(&mut session, "cat", "animal");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    session
        .execute(Command::SetTranslation {
            segment: 0,
            translation: "a cat and cats".into(),
        })
        .expect("translation");
    session
        .execute(Command::SetSegmentComment {
            segment: 0,
            comment: "sentence note".into(),
        })
        .expect("comment");
    let snapshot = session.save_snapshot().expect("snapshot");
    let mut restored = Session::default();
    restored
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("JSON"))
        .expect("load");
    assert!(!restored.is_dirty());
    assert_eq!(
        restored.save_snapshot().expect("snapshot").bytes,
        snapshot.bytes
    );
    assert_eq!(
        restored.formation_chain(0, 1).expect("chain")[0].result,
        "cats"
    );
    assert_eq!(restored.project().segments[0].comment, "sentence note");
    assert!(restored.export_typst().contains("a cat and cats"));
}

#[test]
fn related_words_are_ordered_before_limit_is_applied() {
    let mut session = Session::default();
    for word in ["bobcat", "catfish", "cat", "catamaran", "muscat"] {
        gloss(&mut session, word, "meaning");
    }
    assert_eq!(session.related_words("CAT", 2), ["cat", "catamaran"]);
    assert!(session.related_words("", 2).is_empty());
}

#[test]
fn creating_invalid_or_duplicate_rules_is_atomic() {
    let mut session = Session::default();
    for command in ["invalid ! script", "fn unrelated(word) { word }"] {
        assert!(
            session
                .execute(Command::CreateFormationRule {
                    description: "Invalid".into(),
                    rule_type: FormationType::Derivation,
                    command: command.into()
                })
                .is_err()
        );
    }
    assert_eq!(session.revision(), 0);
    rule(&mut session, "Identity", "fn transform(word) { word }");
    let revision = session.revision();
    assert!(
        !session
            .execute(Command::CreateFormationRule {
                description: "Identity".into(),
                rule_type: FormationType::Inflection,
                command: "fn transform(word) { word }".into()
            })
            .expect("duplicate")
    );
    assert_eq!(session.revision(), revision);
}

#[test]
fn text_revision_ignores_metadata_and_tracks_text_changes() {
    let mut session = imported("cat cats");
    let imported_revision = session.text_revision();
    gloss(&mut session, "cat", "animal");
    session
        .execute(Command::SetTranslation {
            segment: 0,
            translation: "translated".into(),
        })
        .expect("translation");
    session
        .execute(Command::SetSegmentComment {
            segment: 0,
            comment: "note".into(),
        })
        .expect("comment");
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "cat"),
            comment: "base note".into(),
        })
        .expect("word comment");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    assert_eq!(session.text_revision(), imported_revision);
    session
        .execute(Command::RemoveFormationRule {
            segment: 0,
            token: 1,
        })
        .expect("remove");
    assert_eq!(session.text_revision(), imported_revision);
    apply(&mut session, "cats", "cat", 0);
    session
        .execute(Command::PopFormationRule {
            segment: 0,
            token: 1,
        })
        .expect("pop");
    assert_eq!(session.text_revision(), imported_revision + 1);
    let snapshot = session.save_snapshot().expect("snapshot");
    session
        .load_json(std::str::from_utf8(&snapshot.bytes).expect("json"))
        .expect("load");
    assert_eq!(session.text_revision(), imported_revision + 2);
    session
        .import_text(
            "dog",
            "replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import");
    assert_eq!(session.text_revision(), imported_revision + 3);
}

#[test]
fn lookup_snapshots_share_unchanged_indices_and_preserve_prior_results() {
    let mut session = imported("cat cat\ndog");
    let (first_heads, first_usages) = session.lookup_maps();
    let first_heads = first_heads.expect("headword map");
    let first_usages = first_usages.expect("usage map");
    gloss(&mut session, "cat", "animal");
    let (second_heads, second_usages) = session.lookup_maps();
    assert!(Arc::ptr_eq(
        &first_heads,
        &second_heads.expect("headword map")
    ));
    assert!(Arc::ptr_eq(
        &first_usages,
        &second_usages.expect("usage map")
    ));
    session
        .import_text(
            "bird",
            "replacement",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import");
    let (_, new_usages) = session.lookup_maps();
    let new_usages = new_usages.expect("new usage map");
    assert!(!Arc::ptr_eq(&first_usages, &new_usages));
    assert_eq!(first_usages.get("cat"), Some(&vec![0]));
    assert!(!new_usages.contains_key("cat"));
    assert_eq!(new_usages.get("bird"), Some(&vec![0]));
}

#[test]
fn token_annotations_share_gloss_chain_and_inherited_comment_resolution() {
    let mut session = imported("cat cats catsx");
    gloss(&mut session, "cat", "animal");
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "cat"),
            comment: "base note".into(),
        })
        .expect("base comment");
    rule(
        &mut session,
        "Plural",
        r#"fn transform(word) { word + "s" }"#,
    );
    rule(
        &mut session,
        "Marker",
        r#"fn transform(word) { word + "x" }"#,
    );
    apply(&mut session, "cats", "cat", 0);
    apply(&mut session, "catsx", "cats", 1);

    let base =
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[0]);
    assert_eq!(base.base_word, "cat");
    assert_eq!(base.base_gloss, "animal");
    assert!(!base.is_derived);
    assert!(base.formation_descriptions.is_empty());
    assert_eq!(base.display_comment, "base note");
    assert_eq!(base.editable_comment, "base note");
    assert!(!base.comment_target.derived && base.comment_target.word == "cat");

    let derived =
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[2]);
    assert_eq!(derived.base_word, "cat");
    assert_eq!(derived.base_gloss, "animal");
    assert!(derived.is_derived);
    assert_eq!(derived.formation_descriptions, ["Plural", "Marker"]);
    assert_eq!(derived.display_comment, "base note");
    assert!(derived.editable_comment.is_empty());
    let (target, text) = session.token_comment(0, 2).expect("derived comment editor");
    assert!(target.derived && target.word == "catsx");
    assert!(
        text.is_empty(),
        "inherited text must not become a formatted comment"
    );

    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "catsx"),
            comment: "derived note".into(),
        })
        .expect("derived comment");
    let derived =
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[2]);
    assert_eq!(derived.display_comment, "derived note");
    assert_eq!(
        session.token_comment(0, 2).expect("editor").1,
        "derived note"
    );
    session
        .execute(Command::SetWordComment {
            target: comment_target(&session, "catsx"),
            comment: String::new(),
        })
        .expect("clear derived comment");
    assert_eq!(
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[2])
            .display_comment,
        "base note",
    );
    assert_eq!(
        session.token_comment(0, 0).expect("base editor").1,
        "base note"
    );
}

#[test]
fn unannotated_tokens_have_empty_metadata_and_invalid_comment_coordinates_fail() {
    let session = imported("unknown");
    let annotation =
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[0]);
    assert_eq!(annotation.base_word, "unknown");
    assert!(annotation.base_gloss.is_empty());
    assert!(annotation.display_comment.is_empty());
    assert!(annotation.editable_comment.is_empty());
    assert!(annotation.formation_descriptions.is_empty());
    assert!(!annotation.is_derived);
    assert!(matches!(
        session.token_comment(1, 0),
        Err(Error::InvalidIndex {
            kind: "segment",
            ..
        })
    ));
    assert!(matches!(
        session.token_comment(0, 1),
        Err(Error::InvalidIndex { kind: "token", .. })
    ));
}
