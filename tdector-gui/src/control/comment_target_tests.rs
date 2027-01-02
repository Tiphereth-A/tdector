//! Comment dialogs must distinguish base and derived ownership even for equal text.
use super::*;
use tdector_core::enums::CommentTarget;

fn same_spelling_comments() -> (DecryptionApp, Context) {
    let (mut app, ctx, _) = app();
    assert!(app.import_text(
        "cat cats\ncat cats",
        "Same-spelling comments",
        &TokenizationRule::default_whitespace(),
        &ctx,
    ));
    // Apply identity to both original cats, then derive and remove a plural on
    // the other tokens. This creates a valid mixed project through production
    // commands: token 0 is identity-derived cat, token 1 is original cat.
    for command in [
        Command::CreateFormationRule {
            description: "Identity".into(),
            rule_type: tdector_eval::FormationType::Derivation,
            command: "fn transform(word) { word }".into(),
        },
        Command::ApplyFormationRule {
            word: "cat".into(),
            base_word: "cat".into(),
            rule: 0,
        },
        Command::CreateFormationRule {
            description: "Plural".into(),
            rule_type: tdector_eval::FormationType::Inflection,
            command: "fn transform(word) { word + \"s\" }".into(),
        },
        Command::ApplyFormationRule {
            word: "cats".into(),
            base_word: "cat".into(),
            rule: 1,
        },
        Command::RemoveFormationRule {
            segment: 0,
            token: 1,
        },
        Command::SetWordComment {
            target: CommentTarget::BaseWord("cat".into()),
            comment: "base comment".into(),
        },
        Command::SetWordComment {
            target: CommentTarget::FormattedWord("cat".into()),
            comment: "derived comment".into(),
        },
    ] {
        assert!(app.apply_command(command, &ctx));
    }
    for segment in 0..2 {
        let tokens = &app.session.project().segments[segment].tokens;
        assert_eq!(tokens[0].original, "cat");
        assert_eq!(tokens[0].formation_rule_indices, vec![0]);
        assert_eq!(tokens[1].original, "cat");
        assert!(tokens[1].formation_rule_indices.is_empty());
        assert!(matches!(
            app.session.token_comment(segment, 0).expect("derived target").0,
            CommentTarget::FormattedWord(word) if word == "cat"
        ));
        assert!(matches!(
            app.session.token_comment(segment, 1).expect("base target").0,
            CommentTarget::BaseWord(word) if word == "cat"
        ));
    }
    let saved = app.session.save_snapshot().expect("valid project snapshot");
    app.session
        .prepare_load_json(std::str::from_utf8(&saved.bytes).expect("UTF-8 project"))
        .expect("mixed same-spelling fixture must pass the production loader");
    assert!(app.session.acknowledge_saved(saved.token));
    app.sync_control_windows();
    (app, ctx)
}

fn comment_value(app: &mut DecryptionApp, ctx: &Context, handle: &str) -> Value {
    execute(
        app,
        ctx,
        "get",
        json!({"handle":handle,"control":"comment"}),
    )["value"]
        .clone()
}

#[test]
fn base_and_identity_derived_comments_do_not_reuse_or_save_each_others_target() {
    let (mut app, ctx) = same_spelling_comments();
    let base = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":1}),
    );
    assert_eq!(comment_value(&mut app, &ctx, &base), "base comment");
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":base,"control":"comment","value":"edited base"}),
    );

    let conflict = app
        .control_execute(
            &ctx,
            "open",
            json!({"kind":"word-comment","segment_id":"S1","token":0}),
        )
        .expect_err(
            "same spelling with different comment ownership occupies another singleton target",
        );
    assert_eq!(conflict.code, "already_open");
    assert_eq!(conflict.details.expect("occupied handle")["handle"], base);
    assert_eq!(comment_value(&mut app, &ctx, &base), "edited base");
    assert!(!app.session.is_dirty());
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":base,"action":"save"}),
    );
    assert_eq!(
        app.session.project().vocabulary_comments["cat"],
        "edited base"
    );
    assert_eq!(
        app.session.project().formatted_word_comments["cat"],
        "derived comment"
    );

    let derived = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert_ne!(base, derived);
    assert_eq!(comment_value(&mut app, &ctx, &derived), "derived comment");
    let conflict = app
        .control_execute(
            &ctx,
            "open",
            json!({"kind":"word-comment","segment_id":"S2","token":1}),
        )
        .expect_err("derived singleton must also reject a base target with the same spelling");
    assert_eq!(conflict.code, "already_open");
    assert_eq!(
        conflict.details.expect("occupied handle")["handle"],
        derived
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":derived,"control":"comment","value":"edited derived"}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":derived,"action":"save"}),
    );
    assert_eq!(
        app.session.project().vocabulary_comments["cat"],
        "edited base"
    );
    assert_eq!(
        app.session.project().formatted_word_comments["cat"],
        "edited derived"
    );
}

#[test]
fn equal_full_comment_targets_reuse_drafts_across_token_coordinates() {
    let (mut app, ctx) = same_spelling_comments();
    for (token, target_kind) in [(1, "base_word"), (0, "formatted_word")] {
        let handle = open(
            &mut app,
            &ctx,
            json!({"kind":"word-comment","segment_id":"S1","token":token}),
        );
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":handle,"control":"comment","value":"preserved draft"}),
        );
        let reused = execute(
            &mut app,
            &ctx,
            "open",
            json!({"kind":"word-comment","segment_id":"S2","token":token}),
        );
        assert_eq!(reused["handle"], handle);
        assert_eq!(reused["reused"], true);
        assert_eq!(comment_value(&mut app, &ctx, &handle), "preserved draft");
        let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
        assert_eq!(
            inspection["target"],
            json!({"word":"cat","comment_target":{"kind":target_kind,"word":"cat"}})
        );
        app.sync_control_windows();
        app.sync_control_windows();
        assert_eq!(
            execute(&mut app, &ctx, "inspect", json!({"handle":handle}))["target"],
            inspection["target"]
        );
        assert!(!app.session.is_dirty());
        execute(
            &mut app,
            &ctx,
            "invoke",
            json!({"handle":handle,"action":"cancel"}),
        );
    }
    assert_eq!(
        app.session.project().vocabulary_comments["cat"],
        "base comment"
    );
    assert_eq!(
        app.session.project().formatted_word_comments["cat"],
        "derived comment"
    );
}

#[test]
fn registry_reconciliation_replaces_identity_when_comment_ownership_changes() {
    let (mut app, ctx) = same_spelling_comments();
    let base = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":1}),
    );
    // Model replacement of the typed GUI draft independently of control_open.
    // Registry reconciliation must use its actual ownership, not just its title.
    app.update_comment_popup =
        Some(UpdateCommentDialog::for_token(&app.session, 1, 0).expect("derived comment"));
    app.sync_control_windows();
    let derived = app
        .control_windows
        .borrow()
        .find("word-comment", None)
        .expect("replacement comment window")
        .handle
        .clone();
    assert_ne!(
        base, derived,
        "changing comment ownership must invalidate the previous window identity"
    );
    assert_eq!(
        app.control_execute(&ctx, "inspect", json!({"handle":base}))
            .expect_err("replaced base target")
            .code,
        "stale_handle"
    );
    let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":derived}));
    assert_eq!(
        inspection["target"],
        json!({"word":"cat","comment_target":{"kind":"formatted_word","word":"cat"}})
    );
    let reused = execute(
        &mut app,
        &ctx,
        "open",
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert_eq!(reused["handle"], derived);
    assert_eq!(reused["reused"], true);
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":derived,"control":"comment","value":"registry-selected derived"}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":derived,"action":"save"}),
    );
    assert_eq!(
        app.session.project().vocabulary_comments["cat"],
        "base comment"
    );
    assert_eq!(
        app.session.project().formatted_word_comments["cat"],
        "registry-selected derived"
    );
}

#[test]
fn a_draft_moving_to_an_existing_comment_requires_an_explicit_choice() {
    for (choice, expected) in [
        ("cancel", "animal"),
        ("keep-both", "animal\n\nplural"),
        ("replace", "plural"),
    ] {
        let (mut app, ctx, _) = app();
        for command in [
            Command::SetWordComment {
                target: CommentTarget::BaseWord("cat".into()),
                comment: "animal".into(),
            },
            Command::CreateFormationRule {
                description: "Plural".into(),
                rule_type: tdector_eval::FormationType::Inflection,
                command: r#"fn transform(word) { word + "s" }"#.into(),
            },
            Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0,
            },
        ] {
            assert!(app.apply_command(command, &ctx));
        }
        let args = json!({"kind":"word-comment","segment_id":"S1","token":1});
        let source = open(&mut app, &ctx, args.clone());
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":source,"control":"comment","value":"plural"}),
        );
        assert!(app.apply_command(
            Command::RemoveFormationRule {
                segment: 0,
                token: 1
            },
            &ctx
        ));
        let dest = open(&mut app, &ctx, args);
        assert_ne!(source, dest);
        assert_eq!(comment_value(&mut app, &ctx, &dest), "plural");
        let blocked = app
            .control_execute(&ctx, "invoke", json!({"handle":dest,"action":"save"}))
            .expect_err("normal Save must not overwrite the existing base comment");
        assert_eq!(blocked.code, "action_disabled");
        assert_eq!(app.session.project().vocabulary_comments["cat"], "animal");
        assert_eq!(
            execute(
                &mut app,
                &ctx,
                "get",
                json!({"handle":dest,"control":"saved-comment"})
            )["value"],
            "animal"
        );
        execute(
            &mut app,
            &ctx,
            "invoke",
            json!({"handle":dest,"action":choice}),
        );
        assert_eq!(app.session.project().vocabulary_comments["cat"], expected);
    }
}

#[test]
fn an_open_word_comment_follows_formation_changes_and_rejects_the_old_owner() {
    for edited in [false, true] {
        let (mut app, ctx, _) = app();
        for command in [
            Command::SetWordComment {
                target: CommentTarget::BaseWord("cats".into()),
                comment: "original".into(),
            },
            Command::CreateFormationRule {
                description: "Plural".into(),
                rule_type: tdector_eval::FormationType::Inflection,
                command: r#"fn transform(word) { word + "s" }"#.into(),
            },
        ] {
            assert!(app.apply_command(command, &ctx));
        }
        let args = json!({"kind":"word-comment","segment_id":"S1","token":1});
        let base = open(&mut app, &ctx, args.clone());
        if edited {
            execute(
                &mut app,
                &ctx,
                "set",
                json!({"handle":base,"control":"comment","value":"draft"}),
            );
        }
        let before = app.update_comment_popup.clone().expect("original target");
        assert!(app.apply_command(
            Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0,
            },
            &ctx
        ));
        assert!(
            before
                .save_command(&app.session, WordCommentSave::Save)
                .is_err()
        );
        assert_eq!(
            app.control_execute(&ctx, "inspect", json!({"handle":base}))
                .expect_err("obsolete target")
                .code,
            "stale_handle"
        );
        let derived = open(&mut app, &ctx, args.clone());
        assert_eq!(
            comment_value(&mut app, &ctx, &derived),
            if edited { "draft" } else { "original" }
        );
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":derived,"control":"comment","value":"revised"}),
        );
        execute(
            &mut app,
            &ctx,
            "invoke",
            json!({"handle":derived,"action":"save"}),
        );
        assert_eq!(
            app.session.project().formatted_word_comments["cats"],
            "revised"
        );
        assert!(
            !app.session
                .project()
                .vocabulary_comments
                .contains_key("cats")
        );

        let prior = open(&mut app, &ctx, args.clone());
        if edited {
            execute(
                &mut app,
                &ctx,
                "set",
                json!({"handle":prior,"control":"comment","value":"final draft"}),
            );
        }
        assert!(app.apply_command(
            Command::RemoveFormationRule {
                segment: 0,
                token: 1
            },
            &ctx
        ));
        let restored = open(&mut app, &ctx, args);
        let expected = if edited { "final draft" } else { "revised" };
        assert_eq!(comment_value(&mut app, &ctx, &restored), expected);
        assert_eq!(
            execute(&mut app, &ctx, "inspect", json!({"handle":restored}))["target"]["comment_target"],
            json!({"kind":"base_word","word":"cat"})
        );
        execute(
            &mut app,
            &ctx,
            "invoke",
            json!({"handle":restored,"action":"save"}),
        );
        assert_eq!(app.session.project().vocabulary_comments["cat"], expected);
    }
}
