use super::*;

fn duplicate_surface_app() -> (DecryptionApp, Context) {
    let (mut app, ctx, _) = app();
    let project = json!({
        "version": 2,
        "project_name": "Same spelling, different formation",
        "formation": [{
            "description": "Identity inflection",
            "type": "inflection",
            "command": "fn transform(word) { word }"
        }],
        "vocabulary": {
            "original": [
                {"word": "cat", "meaning": "animal"},
                {"word": "dog", "meaning": "another animal"}
            ],
            "formatted": [{"word": [0, 0]}]
        },
        "sentences": [{"words": [0, -1, 1], "meaning": ""}]
    });
    app.session
        .load_json(&project.to_string())
        .expect("original and identity-derived forms are a valid project");
    app.sync_control_windows();
    let tokens = &app.session.project().segments[0].tokens;
    assert_eq!(tokens[0].original, "cat");
    assert_eq!(tokens[0].base_word.as_deref(), Some("cat"));
    assert!(tokens[0].formation_rule_indices.is_empty());
    assert_eq!(tokens[1].original, "cat");
    assert_eq!(tokens[1].base_word.as_deref(), Some("cat"));
    assert_eq!(tokens[1].formation_rule_indices, [0]);
    assert!(!app.session.is_dirty());
    (app, ctx)
}

fn assert_formation_draft(
    app: &mut DecryptionApp,
    ctx: &Context,
    handle: &str,
    base: &str,
    rule: Option<usize>,
    preview: &str,
) {
    for (name, value) in [
        ("base-word", json!(base)),
        ("rule", json!(rule)),
        ("preview", json!(preview)),
    ] {
        assert_eq!(
            execute(app, ctx, "get", json!({"handle":handle,"control":name}))["value"],
            value,
            "formation draft field {name}"
        );
    }
}

fn plural_app() -> (DecryptionApp, Context) {
    let (mut app, ctx, _) = app();
    for command in [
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
    (app, ctx)
}

#[test]
fn detached_word_seeds_the_same_formation_draft_before_and_after_reload() {
    let (mut app, ctx) = plural_app();
    assert!(app.apply_command(
        Command::RemoveFormationRule {
            segment: 0,
            token: 1
        },
        &ctx
    ));
    let check = |app: &mut DecryptionApp| {
        let handle = open(
            app,
            &ctx,
            json!({"kind":"word-formation","word":"cats","segment_id":"S1","token":1}),
        );
        assert_formation_draft(app, &ctx, &handle, "cats", None, "");
        execute(app, &ctx, "close", json!({"handle":handle}));
    };
    check(&mut app);
    let saved = app.session.save_snapshot().expect("save");
    app.session
        .load_json(std::str::from_utf8(&saved.bytes).expect("UTF-8"))
        .expect("reload");
    app.reset_project_view(&ctx);
    check(&mut app);
}

#[test]
fn open_formation_suggestions_follow_detach_and_reapply_without_resetting_the_draft() {
    let (mut app, ctx) = plural_app();
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cats"}),
    );
    let related = |app: &mut DecryptionApp| {
        execute(
            app,
            &ctx,
            "get",
            json!({"handle":handle,"control":"related-words"}),
        )["value"]
            .clone()
    };
    let revision = app.session.text_revision();
    assert_eq!(related(&mut app), json!(["cat"]));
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
    assert_eq!(related(&mut app), json!(["cat", "cats"]));
    assert_formation_draft(&mut app, &ctx, &handle, "cat", Some(0), "cats");
    assert!(app.apply_command(
        Command::ApplyFormationRule {
            word: "cats".into(),
            base_word: "cat".into(),
            rule: 0
        },
        &ctx,
    ));
    assert_eq!(related(&mut app), json!(["cat"]));
    assert_eq!(app.session.text_revision(), revision);
}

#[test]
fn mouse_formation_open_uses_the_clicked_tokens_chain_not_the_first_matching_word() {
    let (mut app, ctx) = duplicate_surface_app();
    let revision = app.session.revision();

    // This is the same mouse lifecycle entrypoint used by the word-menu button.
    assert!(app.open_from_mouse(&ctx, "word-formation", Some("cat"), Some(0), Some(1)));
    assert!(app.error_message.is_none());
    let windows = execute(&mut app, &ctx, "windows", json!({}));
    let handle = windows["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|window| window["kind"] == "word-formation")
        .expect("mouse-opened formation is discoverable")["handle"]
        .as_str()
        .unwrap();
    assert_formation_draft(&mut app, &ctx, handle, "cat", Some(0), "cat");
    assert_eq!(app.session.revision(), revision);
    assert!(!app.session.is_dirty());
}

#[test]
fn coordinate_formation_open_seeds_the_selected_token_while_word_only_remains_compatible() {
    let (mut app, ctx) = duplicate_surface_app();
    let selected = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":1}),
    );
    assert_formation_draft(&mut app, &ctx, &selected, "cat", Some(0), "cat");
    execute(&mut app, &ctx, "close", json!({"handle":selected}));

    // A word-only request still uses the first matching occurrence, here the original.
    let word_only = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat"}),
    );
    assert_formation_draft(&mut app, &ctx, &word_only, "cat", None, "");
    assert!(!app.session.is_dirty());
}

#[test]
fn invalid_formation_coordinates_are_rejected_before_opening_a_draft() {
    for (args, code) in [
        (
            json!({"kind":"word-formation","word":"cat","segment_id":"S100","token":1}),
            "invalid_index",
        ),
        (
            json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":99}),
            "invalid_index",
        ),
        (
            json!({"kind":"word-formation","word":"cat","segment_id":"S1"}),
            "invalid_input",
        ),
        (
            json!({"kind":"word-formation","word":"cat","token":1}),
            "invalid_input",
        ),
        (
            json!({"kind":"word-formation","word":"cat","segment":-1,"token":1}),
            "invalid_input",
        ),
        (
            json!({"kind":"word-formation","word":"dog","segment_id":"S1","token":1}),
            "invalid_input",
        ),
    ] {
        let (mut app, ctx) = duplicate_surface_app();
        let windows = execute(&mut app, &ctx, "windows", json!({}));
        let revision = app.session.revision();
        let snapshot = app.session.save_snapshot().unwrap().bytes;
        let error = app
            .control_execute(&ctx, "open", args.clone())
            .expect_err("invalid coordinates must not create a formation draft");
        assert_eq!(error.code, code, "request: {args}");
        assert!(app.word_formation_popup.is_none());
        assert_eq!(execute(&mut app, &ctx, "windows", json!({})), windows);
        assert_eq!(app.session.revision(), revision);
        assert_eq!(app.session.save_snapshot().unwrap().bytes, snapshot);
        assert!(!app.session.is_dirty());
    }
}

#[test]
fn invalid_formation_coordinates_do_not_reuse_or_overwrite_an_existing_draft() {
    let (mut app, ctx) = duplicate_surface_app();
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat"}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"base-word","value":"user draft"}),
    );
    let before = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    for (args, code) in [
        (
            json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":99}),
            "invalid_index",
        ),
        (
            json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":2}),
            "invalid_input",
        ),
    ] {
        let error = app
            .control_execute(&ctx, "open", args)
            .expect_err("coordinates must be validated before same-word draft reuse");
        assert_eq!(error.code, code);
        assert_eq!(
            execute(&mut app, &ctx, "inspect", json!({"handle":handle})),
            before
        );
        assert!(!app.session.is_dirty());
    }
}
