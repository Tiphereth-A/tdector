use serde_json::{Value, json};
use tdector_app::{Command, Session};
use tdector_core::project::Formation;

fn forest() -> Value {
    serde_json::from_str(include_str!("fixtures/word-identities.json")).unwrap()
}

fn load(data: Value) -> Session {
    let mut s = Session::default();
    s.load_json(&data.to_string()).expect("project");
    s
}

fn reload(s: &mut Session) -> Value {
    let bytes = s.save_snapshot().unwrap().bytes;
    s.load_json(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(s.save_snapshot().unwrap().bytes, bytes);
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn detaching_a_branch_then_duplicating_an_edge_preserves_ids_and_children() {
    let mut s = load(forest());
    let before = reload(&mut s);
    let revision = s.text_revision();
    s.execute(Command::RemoveFormationRule {
        segment: 0,
        token: 2,
    })
    .unwrap();
    assert_eq!(s.text_revision(), revision);
    assert_eq!(s.word(3).unwrap().formation, None);
    assert_eq!(
        s.project()
            .words
            .ancestors(6)
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        [6, 5, 3]
    );
    assert_eq!(s.formation_chain(0, 5).unwrap().len(), 2);
    let mut expected = before.clone();
    expected["words"][2]["formation"] = Value::Null;
    assert_eq!(reload(&mut s), expected);

    s.execute(Command::ApplyFormationById {
        word_id: 3,
        parent_id: 1,
        rule: 0,
    })
    .unwrap();
    expected["words"][2]["formation"] = before["words"][1]["formation"].clone();
    assert_eq!(reload(&mut s), expected);
    assert_eq!(s.word(2).unwrap().formation, s.word(3).unwrap().formation);
    assert!(s.resolve_word("cats").is_err());
    let target = s.token_comment(2, 0).unwrap().0;
    s.execute(Command::SetWordComment {
        target,
        comment: "edited".into(),
    })
    .unwrap();
    reload(&mut s);
    for (row, t) in [(0, 2), (0, 6), (1, 1), (2, 0)] {
        assert_eq!(s.token_comment(row, t).unwrap().1, "edited");
    }
    assert_eq!(s.token_comment(0, 1).unwrap().1, "first");
}

#[test]
fn copying_assigning_and_explicitly_merging_moves_only_the_chosen_words() {
    let mut s = load(forest());
    let revision = s.text_revision();
    s.execute(Command::CopyWord {
        segment: 0,
        token: 2,
    })
    .unwrap();
    let copy = s.project().segments[0].tokens[2].word_id;
    assert_eq!(copy, 7);
    assert_eq!(
        s.word(copy).unwrap().formation,
        s.word(3).unwrap().formation
    );
    assert_eq!(s.word(copy).unwrap().comment, "second");
    assert_eq!(s.word(5).unwrap().formation.unwrap().parent_id, 3);
    assert_eq!(s.project().segments[0].tokens[6].word_id, 3);
    s.execute(Command::AssignWord {
        segment: 0,
        token: 6,
        word_id: copy,
    })
    .unwrap();
    assert_eq!(s.text_revision(), revision);
    reload(&mut s);
    let target = s.token_comment(0, 2).unwrap().0;
    s.execute(Command::SetWordComment {
        target,
        comment: "copy note".into(),
    })
    .unwrap();
    assert_eq!(s.token_comment(0, 6).unwrap().1, "copy note");
    assert_eq!(s.token_comment(1, 1).unwrap().1, "second");
    let preview = s.preview_merge(3, 2).unwrap();
    assert_eq!((preview.occurrences, preview.children), (2, 1));
    assert_eq!(preview.comment, "first");
    s.execute(Command::MergeWords {
        source: 3,
        destination: 2,
    })
    .unwrap();
    let saved = reload(&mut s);
    assert_eq!(saved["dictionary"].as_array().unwrap().len(), 1);
    assert_eq!(saved["dictionary"][0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(s.word(2).unwrap().comment, preview.comment);
    assert!(s.word(3).is_err());
    assert_eq!(
        s.word(5).unwrap().formation,
        Some(Formation {
            parent_id: 2,
            rule_id: 4
        })
    );
    assert_eq!(s.word(6).unwrap().formation.unwrap().parent_id, 5);
    assert_eq!(s.word(4).unwrap().formation.unwrap().parent_id, 2);
    s.execute(Command::MergeWords {
        source: copy,
        destination: 2,
    })
    .unwrap();
    reload(&mut s);
    assert!(!s.project().words.has_duplicates("cats"));
    assert_eq!(s.word(2).unwrap().comment, "first");
    assert!(s.word(copy).is_err());
    s.execute(Command::CopyWord {
        segment: 0,
        token: 1,
    })
    .unwrap();
    assert!(s.project().segments[0].tokens[1].word_id > copy);
}

#[test]
fn invalid_edits_and_bad_files_leave_the_live_forest_unchanged() {
    let mut data = forest();
    data["formation"][1]["command"] = json!("fn transform(word) {word}");
    data["words"][2]["formation"]["parent_id"] = json!(2);
    let mut s = load(data.clone());
    let before = s.save_snapshot().unwrap();
    for command in [
        Command::MergeWords {
            source: 2,
            destination: 3,
        },
        Command::MergeWords {
            source: 1,
            destination: 2,
        },
        Command::MergeWords {
            source: 2,
            destination: 2,
        },
        Command::ApplyFormationById {
            word_id: 2,
            parent_id: 3,
            rule: 1,
        },
        Command::ApplyFormationById {
            word_id: 2,
            parent_id: 2,
            rule: 1,
        },
        Command::AssignWord {
            segment: 0,
            token: 2,
            word_id: 1,
        },
    ] {
        assert!(s.execute(command).is_err());
    }
    for (path, value) in [
        ("/words/0/id", json!(2)),
        ("/words/2/formation/parent_id", json!(3)),
        ("/words/2/formation/parent_id", json!(88)),
        ("/words/1/formation/rule_id", json!(0)),
        ("/words/1/spelling", Value::Null),
        ("/sentences/0/words/1", json!(99)),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(s.load_json(&invalid.to_string()).is_err(), "{path}");
    }
    let after = s.save_snapshot().unwrap();
    assert_eq!(before.token, after.token);
    assert_eq!(before.bytes, after.bytes);
}

#[test]
fn legacy_import_preserves_separate_comments_and_expands_shared_prefixes() {
    let mut s = load(json!({
        "version":3,"formation":forest()["formation"],
        "vocabulary":{"original":[{"word":"cat","meaning":""}],"formatted":[
            {"word":[0,1,3,4],"comment":"long"},
            {"word":[0,0],"comment":"first"},
            {"word":[0,1],"comment":"second"}
        ]},
        "sentences":[{"words":[-2,-3,-1],"meaning":""}],"dictionary":[]
    }));
    reload(&mut s);
    assert_eq!(s.token_comment(0, 0).unwrap().1, "first");
    assert_eq!(s.token_comment(0, 1).unwrap().1, "second");
    s.execute(Command::RemoveFormationRule {
        segment: 0,
        token: 1,
    })
    .unwrap();
    reload(&mut s);
    assert_eq!(s.formation_chain(0, 2).unwrap().len(), 2);
    assert_eq!(s.formation_chain(0, 0).unwrap().len(), 1);
}

#[test]
fn merge_keeps_only_the_survivors_comment_even_when_empty_after_reload() {
    for (source, destination) in [(3, 2), (2, 3)] {
        let mut data = forest();
        data["words"][1]["comment"] = json!("");
        data["words"][2]["comment"] = json!("猫\r\n\r\nsecond\n\nsecond\n");
        let mut s = load(data);
        let survivor = s.word(destination).unwrap().clone();
        assert_eq!(
            s.preview_merge(source, destination).unwrap().comment,
            survivor.comment
        );
        s.execute(Command::MergeWords {
            source,
            destination,
        })
        .unwrap();
        reload(&mut s);
        assert_eq!(s.word(destination).unwrap(), &survivor);
        assert!(s.word(source).is_err());
        for token in [1, 2, 6] {
            let (target, comment) = s.token_comment(0, token).unwrap();
            assert_eq!(target.word_id, destination);
            assert_eq!(comment, survivor.comment);
        }
        assert_eq!(s.word(4).unwrap().comment, "a");
        assert_eq!(s.word(5).unwrap().comment, "b");
    }
}

#[test]
fn popping_two_branches_redirects_occurrences_without_changing_any_word() {
    let mut data = forest();
    data["words"][0]["comment"] = json!("A\r\n\r\nB");
    let mut s = load(data);
    let before = reload(&mut s);
    for token in [1, 2] {
        s.execute(Command::PopFormationRule { segment: 0, token })
            .unwrap();
        assert_eq!(reload(&mut s)["words"], before["words"]);
        assert_eq!(s.token_comment(0, token).unwrap().1, "A\r\n\r\nB");
    }
}

#[test]
fn detach_preserves_both_complete_branches_of_an_eight_word_tree() {
    let names = [
        "cat", "cats", "catsa", "catsab", "catsax", "catsb", "catsba", "catsbx",
    ];
    let rows:Vec<_>=names.iter().enumerate().map(|(index,spelling)|
        json!({"id":index+1,"spelling":spelling,"comment":format!("note-{spelling}"),"formation":null})
    ).collect();
    let mut s = load(json!({
        "version":4,"formation":forest()["formation"],"words":rows,
        "sentences":[{"words":[1,2,3,4,5,6,7,8,2],"meaning":""}]
    }));
    for (word_id, parent_id, rule) in [
        (2, 1, 0),
        (3, 2, 2),
        (4, 3, 3),
        (5, 3, 4),
        (6, 2, 3),
        (7, 6, 2),
        (8, 6, 4),
    ] {
        s.execute(Command::ApplyFormationById {
            word_id,
            parent_id,
            rule,
        })
        .unwrap();
    }
    let mut expected = reload(&mut s);
    expected["words"][1]["formation"] = Value::Null;
    s.execute(Command::RemoveFormationRule {
        segment: 0,
        token: 8,
    })
    .unwrap();
    assert_eq!(reload(&mut s), expected);
    for id in 3..=8 {
        assert_eq!(s.project().words.ancestors(id).last().unwrap().id, 2);
    }
}

#[test]
fn imported_definitions_keep_independent_glosses_and_assigned_uses_share_them() {
    let mut s = Session::default();
    s.import_texts(
        "bank bank",
        "bank money\nbank river",
        "Senses",
        &tdector_eval::TokenizationRule::default_whitespace(),
    )
    .expect("import two definitions");
    let first = s.project().segments[1].tokens[0].word_id;
    let second = s.project().segments[2].tokens[0].word_id;
    assert_ne!(first, second);
    let revision = s.revision();
    assert!(
        s.execute(Command::SetGloss {
            word: "bank".into(),
            meaning: "ambiguous".into()
        })
        .is_err()
    );
    assert_eq!(s.revision(), revision);
    let set = |word_id, meaning: &str| Command::SetGlossById {
        word_id,
        meaning: meaning.into(),
    };
    assert!(
        s.execute(set(first, "financial institution"))
            .expect("first gloss")
    );
    assert!(s.execute(set(second, "river edge")).expect("second gloss"));
    assert!(
        !s.execute(set(second, "river edge"))
            .expect("unchanged gloss")
    );
    s.execute(Command::AssignWord {
        segment: 0,
        token: 1,
        word_id: second,
    })
    .expect("assign second occurrence");
    let saved = reload(&mut s);
    assert_eq!(saved["version"], 4);
    assert!(saved.get("glosses").is_none());
    for (index, meaning) in ["financial institution", "river edge"]
        .into_iter()
        .enumerate()
    {
        let row = &s.project().segments[index + 1];
        let id = row.tokens[0].word_id;
        assert_eq!(
            saved["words"]
                .as_array()
                .expect("word records")
                .iter()
                .find(|w| w["id"] == id)
                .expect("saved keyword")["gloss"],
            meaning
        );
        assert_eq!(s.project().base_gloss(&row.tokens[0]), meaning);
        assert_eq!(
            s.project()
                .base_gloss(&s.project().segments[0].tokens[index]),
            meaning
        );
        assert_eq!(s.export_typst().matches(meaning).count(), 2);
    }
    s.execute(set(second, "")).expect("clear second gloss");
    reload(&mut s);
    assert_eq!(
        s.word(first).expect("first keyword").gloss,
        "financial institution"
    );
    assert!(s.word(second).expect("second keyword").gloss.is_empty());
    assert_eq!(
        tdector_text::text_analysis::TextProcessor::count_segment_translated_tokens(
            &s.project().segments[0],
            s.project()
        ),
        1
    );
    let indices = s.filtered_indices(
        "",
        tdector_core::enums::SortMode {
            field: tdector_core::enums::SortField::TranslatedCount,
            direction: tdector_core::enums::SortDirection::Ascending,
        },
    );
    assert_eq!(indices, [2, 0, 1]);
    s.execute(Command::MergeWords {
        source: first,
        destination: second,
    })
    .expect("merge into an empty gloss");
    reload(&mut s);
    assert!(s.word(first).is_err());
    assert!(s.word(second).expect("surviving keyword").gloss.is_empty());
    assert!(!s.export_typst().contains("financial institution"));
}

#[test]
fn derived_gloss_follows_the_exact_root_and_detaching_restores_its_own_meaning() {
    let mut data = forest();
    data["words"][2]["gloss"] = json!("independent cats");
    let mut s = load(data);
    s.execute(Command::CopyWord {
        segment: 0,
        token: 0,
    })
    .expect("copy root");
    let root = s.project().segments[0].tokens[0].word_id;
    assert_eq!(s.word(root).expect("new root").gloss, "feline");
    s.execute(Command::SetGlossById {
        word_id: root,
        meaning: "copy".into(),
    })
    .expect("edit root copy");
    s.execute(Command::ApplyFormationById {
        word_id: 3,
        parent_id: root,
        rule: 0,
    })
    .expect("reparent branch");
    assert!(
        s.execute(Command::SetGlossById {
            word_id: 3,
            meaning: "invalid".into()
        })
        .is_err()
    );
    reload(&mut s);
    let annotation = |session: &Session, i: usize| {
        tdector_app::annotate_token(session.project(), &session.project().segments[0].tokens[i])
    };
    assert_eq!(annotation(&s, 3).base_gloss, "feline");
    assert_eq!(annotation(&s, 5).base_word_id, root);
    assert_eq!(annotation(&s, 5).base_gloss, "copy");
    assert_eq!(s.word(3).expect("derived word").gloss, "independent cats");
    assert!(s.export_typst().contains("copy (Plural A; Add b; Add x)"));
    s.execute(Command::RemoveFormationRule {
        segment: 0,
        token: 2,
    })
    .expect("detach branch");
    reload(&mut s);
    for i in [2, 4, 5, 6] {
        assert_eq!(annotation(&s, i).base_word_id, 3);
        assert_eq!(annotation(&s, i).base_gloss, "independent cats");
    }
    assert_eq!(annotation(&s, 1).base_gloss, "feline");
    assert_eq!(s.word(root).expect("root copy").gloss, "copy");
}
