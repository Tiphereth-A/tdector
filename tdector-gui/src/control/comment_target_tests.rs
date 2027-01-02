//! Comment dialogs must distinguish base and derived ownership even for equal text.
use super::*;
fn same_spelling_comments() -> (DecryptionApp, Context) {
    let (mut app, ctx, _) = app();
    app.session.load_json(&json!({
        "version":4,
        "formation":[{"description":"Identity","type":"inflection","command":"fn transform(word) {word}"}],
        "words":[{"id":1,"spelling":"cat","comment":"base comment","formation":null},
                 {"id":2,"spelling":"cat","comment":"derived comment","formation":{"parent_id":1,"rule_id":1}}],
        "sentences":[{"words":[2,1],"meaning":""},{"words":[2,1],"meaning":""}],"dictionary":[]
    }).to_string()).unwrap();
    app.reset_project_view(&ctx);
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
fn saving_an_untouched_draft_keeps_the_detached_words_own_comment() {
    let (mut app, ctx, _) = app();
    let project = json!({
        "version": 3,
        "formation": [
            {"description":"Plural","type":"inflection","command":r#"fn transform(word) { word + "s" }"#}
        ],
        "vocabulary": {
            "original": [{"word":"cat","meaning":"animal"},{"word":"cats","meaning":""}],
            "formatted": [{"word":[0,0],"comment":"keep note"}]
        },
        "sentences": [{"words":[1,-1],"meaning":""}],
        "dictionary": []
    });
    app.session.load_json(&project.to_string()).expect("load");
    app.reset_project_view(&ctx);
    let editor = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert_eq!(comment_value(&mut app, &ctx, &editor), "");
    let removal = open(
        &mut app,
        &ctx,
        json!({"kind":"remove-formation-rule","segment_id":"S1","token":1}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":removal,"action":"remove"}),
    );
    assert_eq!(comment_value(&mut app, &ctx, &editor), "");
    let revision = app.session.revision();
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":editor,"action":"save"}),
    );
    let saved = app.session.save_snapshot().expect("save");
    let mut restored = tdector_app::Session::default();
    restored
        .load_json(std::str::from_utf8(&saved.bytes).expect("UTF-8"))
        .expect("reload");
    assert_eq!(restored.token_comment(0, 0).expect("plain").1, "");
    assert_eq!(
        restored.token_comment(0, 1).expect("detached").1,
        "keep note"
    );
    assert_eq!(app.session.revision(), revision);
}

#[test]
fn merge_only_conflicts_with_a_draft_for_the_removed_word() {
    for token in [0, 1] {
        let (mut app, ctx) = same_spelling_comments();
        let editor = open(
            &mut app,
            &ctx,
            json!({"kind":"word-comment","segment_id":"S1","token":token}),
        );
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":editor,"control":"comment","value":"my draft"}),
        );
        assert!(app.apply_command(
            Command::SetTranslation {
                segment: 0,
                translation: "unrelated".into()
            },
            &ctx
        ));
        assert!(!app.update_comment_popup.as_ref().expect("editor").conflict);
        assert!(app.apply_command(
            Command::MergeWords {
                source: 2,
                destination: 1
            },
            &ctx
        ));

        assert!(app.session.word(2).is_err());
        assert_eq!(app.session.word(1).unwrap().comment, "base comment");
        let revision = app.session.revision();
        let save = json!({"handle":editor,"action":"save"});
        if token == 0 {
            let error = app
                .control_execute(&ctx, "invoke", save)
                .expect_err("owner removed");
            assert_eq!(error.code, "action_disabled");
            assert!(error.message.contains("changed"));
            assert_eq!(app.session.revision(), revision);
            assert_eq!(comment_value(&mut app, &ctx, &editor), "my draft");
            assert_eq!(app.session.word(1).unwrap().comment, "base comment");
        } else {
            execute(&mut app, &ctx, "invoke", save);
            assert_eq!(app.session.word(1).unwrap().comment, "my draft");
        }
    }
}

#[test]
fn untouched_comment_editor_shows_only_the_surviving_words_comment_after_merge() {
    let (mut app, ctx) = same_spelling_comments();
    let target = json!({"kind":"word-comment","segment_id":"S1","token":0});
    let original = open(&mut app, &ctx, target.clone());
    assert_eq!(comment_value(&mut app, &ctx, &original), "derived comment");
    assert!(app.apply_command(
        Command::MergeWords {
            source: 2,
            destination: 1
        },
        &ctx
    ));
    let survivor = open(&mut app, &ctx, target);
    assert_ne!(original, survivor);
    assert_eq!(comment_value(&mut app, &ctx, &survivor), "base comment");
}

#[test]
fn edited_comment_follows_formation_changes_on_the_same_word_id() {
    let (mut app, ctx) = same_spelling_comments();
    let args = json!({"kind":"word-comment","segment_id":"S1","token":0});
    let mut handle = open(&mut app, &ctx, args.clone());
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"comment","value":"draft"}),
    );
    for (command, kind) in [
        (
            Command::RemoveFormationRule {
                segment: 0,
                token: 0,
            },
            "base_word",
        ),
        (
            Command::ApplyFormationById {
                word_id: 2,
                parent_id: 1,
                rule: 0,
            },
            "formatted_word",
        ),
    ] {
        assert!(app.apply_command(command, &ctx));
        let reopened = execute(&mut app, &ctx, "open", args.clone());
        assert_eq!(reopened["reused"], true);
        handle = reopened["handle"]
            .as_str()
            .expect("reused editor handle")
            .into();
        let info = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
        assert_eq!(info["target"]["comment_target"]["word_id"], 2);
        assert_eq!(info["target"]["comment_target"]["kind"], kind);
        assert_eq!(comment_value(&mut app, &ctx, &handle), "draft");
    }
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"save"}),
    );
    assert_eq!(app.session.word(2).expect("edited word").comment, "draft");
    assert_eq!(app.session.word(1).expect("parent").comment, "base comment");
}

#[test]
fn untouched_derived_editor_follows_the_same_id_after_detachment() {
    let (mut app, ctx) = same_spelling_comments();
    let derived = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert!(app.apply_command(
        Command::RemoveFormationRule {
            segment: 0,
            token: 0
        },
        &ctx
    ));
    let editor = execute(
        &mut app,
        &ctx,
        "open",
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert_eq!(editor["reused"], true);
    let base = editor["handle"].as_str().expect("base handle");
    assert_ne!(base, derived);
    assert_eq!(comment_value(&mut app, &ctx, base), "derived comment");
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":base,"control":"comment","value":"revised"}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":base,"action":"save"}),
    );
    assert_eq!(app.session.word(1).unwrap().comment, "base comment");
    assert_eq!(app.session.word(2).unwrap().comment, "revised");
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
    assert_eq!(app.session.word(1).unwrap().comment, "edited base");
    assert_eq!(app.session.word(2).unwrap().comment, "derived comment");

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
    assert_eq!(app.session.word(1).unwrap().comment, "edited base");
    assert_eq!(app.session.word(2).unwrap().comment, "edited derived");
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
            json!({"word":"cat","comment_target":{"kind":target_kind,"word":"cat","word_id":2-token}})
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
    assert_eq!(app.session.word(1).unwrap().comment, "base comment");
    assert_eq!(app.session.word(2).unwrap().comment, "derived comment");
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
        Some(UpdateCommentDialog::new(&app.session, 1, 0).expect("derived comment"));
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
        json!({"word":"cat","comment_target":{"kind":"formatted_word","word":"cat","word_id":2}})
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
    assert_eq!(app.session.word(1).unwrap().comment, "base comment");
    assert_eq!(
        app.session.word(2).unwrap().comment,
        "registry-selected derived"
    );
}
