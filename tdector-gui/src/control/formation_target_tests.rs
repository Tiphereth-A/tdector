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
    assert!(app.session.project().formation(&tokens[0]).is_none());
    assert_eq!(tokens[1].original, "cat");
    let link = app.session.project().formation(&tokens[1]).unwrap();
    assert_eq!(link.parent_id, tokens[0].word_id);
    assert_eq!(link.rule_index(), 0);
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
fn retained_unglossed_word_can_open_a_formation_editor_without_occurrences() {
    let mut app = DecryptionApp::default();
    let ctx = Context::default();
    let rule = TokenizationRule::default_whitespace();
    app.session
        .import_text("cat", "First", &rule)
        .expect("import cat");
    let cat = app.session.resolve_word("cat").expect("cat ID");
    app.session
        .import_text("dog", "Replacement", &rule)
        .expect("replace with dog");
    app.reset_project_view(&ctx);
    assert!(
        app.session
            .word(cat)
            .expect("retained cat")
            .gloss
            .is_empty()
    );
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat"}),
    );
    let info = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    assert_eq!(info["target"]["word_id"], cat);
    assert!(
        app.control_execute(
            &ctx,
            "open",
            json!({"kind":"word-formation","word":"unknown"})
        )
        .is_err()
    );
}

#[test]
fn parent_choices_fit_an_800_point_viewport_with_42_ids() {
    let (mut app, ctx) = plural_app();
    for _ in 0..41 {
        app.session
            .execute(Command::CopyWord {
                segment: 0,
                token: 0,
            })
            .expect("copy parent");
    }
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cats"}),
    );
    let render = |app: &mut DecryptionApp| {
        for _ in 0..3 {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1024.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| app.render_popups(ui.ctx(), &None, &None, &mut None),
            );
            frame.textures_delta.clear();
        }
    };
    render(&mut app);
    let info = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    let rect = &info["geometry"];
    let y = rect["outer_position"][1].as_f64().expect("dialog position");
    let height = rect["outer_size"][1].as_f64().expect("dialog height");
    assert!(y >= 0.0 && y + height <= 800.0, "{rect}");
    let choices = info["controls"]
        .as_array()
        .expect("controls")
        .iter()
        .find(|c| c["name"] == "parent-id")
        .expect("parent selector")["choices"]
        .as_array()
        .expect("parent choices");
    assert_eq!(choices.len(), 42);
    assert_eq!(choices[0]["label"], "cat #1");
    assert_eq!(choices[41]["label"], "cat #42");
    let last = &choices.last().expect("last parent")["value"];
    execute(
        &mut app,
        &ctx,
        "scroll",
        json!({"handle":handle,"area":"parents","x":0,"y":900}),
    );
    render(&mut app);
    assert!(
        app.control_windows
            .borrow()
            .lookup(&handle)
            .expect("open editor")
            .scroll
            .is_empty()
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"parent-id","value":last}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"apply"}),
    );
    assert_eq!(
        app.session
            .word(2)
            .expect("derived word")
            .formation
            .expect("applied rule")
            .parent_id,
        last.as_i64().expect("selected ID")
    );
}

#[test]
fn identity_rule_needs_a_distinct_parent_before_and_after_reload() {
    let ctx = Context::default();
    let mut app = DecryptionApp::default();
    assert!(app.import_text(
        "cat",
        "Fresh",
        &TokenizationRule::default_whitespace(),
        &ctx
    ));
    assert!(app.apply_command(
        Command::CreateFormationRule {
            description: "Identity".into(),
            rule_type: tdector_eval::FormationType::Inflection,
            command: "fn transform(word) { word }".into(),
        },
        &ctx
    ));
    for reload in [false, true] {
        let saved = app.session.save_snapshot().unwrap();
        if reload {
            app.session
                .load_json(std::str::from_utf8(&saved.bytes).unwrap())
                .unwrap();
            app.reset_project_view(&ctx);
        }
        let revision = app.session.revision();
        let handle = open(
            &mut app,
            &ctx,
            json!({"kind":"word-formation","word":"cat"}),
        );
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":handle,"control":"rule","value":0}),
        );
        let state = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
        let apply = state["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "apply")
            .unwrap();
        assert_eq!(apply["enabled"], false);
        assert!(apply["reason"].as_str().unwrap().contains("parent"));
        assert_ne!(
            execute(
                &mut app,
                &ctx,
                "get",
                json!({"handle":handle,"control":"preview"})
            )["value"],
            "cat"
        );
        let error = app
            .control_execute(&ctx, "invoke", json!({"handle":handle,"action":"apply"}))
            .unwrap_err();
        assert_eq!(error.code, "action_disabled");
        assert_eq!(app.session.revision(), revision);
        assert_eq!(app.session.save_snapshot().unwrap().bytes, saved.bytes);
        execute(&mut app, &ctx, "close", json!({"handle":handle}));
    }

    // The original word remains a valid parent for an explicit copy.
    assert!(app.apply_command(
        Command::CopyWord {
            segment: 0,
            token: 0
        },
        &ctx
    ));
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":0}),
    );
    for (control, value) in [("rule", 0), ("parent-id", 1)] {
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":handle,"control":control,"value":value}),
        );
    }
    assert_formation_draft(&mut app, &ctx, &handle, "cat", Some(0), "cat");
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"apply"}),
    );
    assert_eq!(app.session.word(2).unwrap().formation.unwrap().parent_id, 1);
}

#[test]
fn preview_follows_parent_eligibility_while_the_draft_is_open() {
    let (mut app, ctx) = duplicate_surface_app();
    let revision = app.session.revision();
    let parent = app.session.project().segments[0].tokens[1].word_id;
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":0}),
    );
    for (control, value) in [("rule", 0), ("parent-id", parent)] {
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":handle,"control":control,"value":value}),
        );
    }
    let apply = json!({"handle":handle,"action":"apply"});
    let error = app
        .control_execute(&ctx, "invoke", apply.clone())
        .expect_err("cycle");
    assert_eq!(error.code, "action_disabled");
    assert_eq!(app.session.revision(), revision);
    assert!(app.apply_command(
        Command::RemoveFormationRule {
            segment: 0,
            token: 1
        },
        &ctx
    ));
    assert_formation_draft(&mut app, &ctx, &handle, "cat", Some(0), "cat");
    execute(&mut app, &ctx, "invoke", apply);
    assert_eq!(
        app.session
            .word(1)
            .expect("original")
            .formation
            .expect("new edge")
            .parent_id,
        parent
    );
}

#[test]
fn saving_untouched_empty_comment_after_identity_detach_keeps_project_clean() {
    let (mut app, ctx) = duplicate_surface_app();
    let target = json!({"kind":"word-comment","segment_id":"S1","token":1});
    open(&mut app, &ctx, target.clone());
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
    let saved = app.session.save_snapshot().unwrap();
    assert!(app.session.acknowledge_saved(saved.token));
    let revision = app.session.revision();
    let editor = execute(&mut app, &ctx, "open", target);
    assert_eq!(editor["reused"], true);
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":editor["handle"],"action":"save"}),
    );
    assert!(!app.session.is_dirty());
    assert_eq!(app.session.revision(), revision);
    assert_eq!(app.session.save_snapshot().unwrap().bytes, saved.bytes);
}

#[test]
fn pending_removal_cannot_detach_a_different_id_at_the_same_coordinate() {
    let (mut app, ctx) = plural_app();
    let target = json!({"kind":"remove-formation-rule","segment_id":"S1","token":1});
    let removal = open(&mut app, &ctx, target.clone());
    let original = app.session.resolve_word("cats").expect("original");
    assert!(app.apply_command(
        Command::CopyWord {
            segment: 0,
            token: 1
        },
        &ctx
    ));
    let copy = app.session.project().segments[0].tokens[1].word_id;
    assert_ne!(original, copy);
    let revision = app.session.revision();
    let error = app
        .control_execute(&ctx, "invoke", json!({"handle":removal,"action":"remove"}))
        .expect_err("the confirmation was for the original ID");
    assert_eq!(error.code, "stale_handle");
    assert_eq!(app.session.revision(), revision);
    assert!(app.session.word(copy).expect("copy").formation.is_some());

    let current = open(&mut app, &ctx, target);
    assert_ne!(current, removal);
    assert_eq!(
        execute(&mut app, &ctx, "inspect", json!({"handle":current}))["target"]["word_id"],
        copy
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":current,"action":"remove"}),
    );
    assert!(app.session.word(copy).expect("copy").formation.is_none());
    assert!(
        app.session
            .word(original)
            .expect("original")
            .formation
            .is_some()
    );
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
fn coordinate_formation_open_selects_an_id_and_ambiguous_word_only_fails() {
    let (mut app, ctx) = duplicate_surface_app();
    let selected = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":1}),
    );
    assert_formation_draft(&mut app, &ctx, &selected, "cat", Some(0), "cat");
    execute(&mut app, &ctx, "close", json!({"handle":selected}));

    assert!(
        app.control_execute(&ctx, "open", json!({"kind":"word-formation","word":"cat"}))
            .is_err()
    );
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
        json!({"kind":"word-formation","word":"cat","segment_id":"S1","token":0}),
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

#[test]
fn merge_follows_the_surviving_parent_in_an_open_formation_editor() {
    for extra_copy in [false, true] {
        let (mut app, ctx, _) = app();
        app.session
            .load_json(include_str!(
                "../../../tdector-app/tests/fixtures/word-identities.json"
            ))
            .expect("two branches");
        app.reset_project_view(&ctx);
        if extra_copy {
            assert!(app.apply_command(
                Command::CopyWord {
                    segment: 0,
                    token: 1
                },
                &ctx
            ));
        }
        let handle = open(
            &mut app,
            &ctx,
            json!({"kind":"word-formation","word":"catsb","segment_id":"S1","token":4}),
        );
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":handle,"control":"rule-search","value":"Add b"}),
        );
        assert!(app.apply_command(
            Command::MergeWords {
                source: 3,
                destination: 2
            },
            &ctx
        ));

        let revision = app.session.revision();
        assert_formation_draft(&mut app, &ctx, &handle, "cats", Some(3), "catsb");
        let draft = app.word_formation_popup.as_ref().expect("open draft");
        assert_eq!(draft.parent_id, Some(2));
        assert_eq!(draft.rule_search_text, "Add b");
        execute(
            &mut app,
            &ctx,
            "invoke",
            json!({"handle":handle,"action":"apply"}),
        );
        assert_eq!(app.session.revision(), revision);
        assert_eq!(
            app.session
                .word(5)
                .expect("child")
                .formation
                .expect("link")
                .parent_id,
            2
        );
    }
}

#[test]
fn parent_selector_moves_only_the_requested_branch() {
    let (mut app, ctx, _) = app();
    app.session
        .load_json(include_str!(
            "../../../tdector-app/tests/fixtures/word-identities.json"
        ))
        .unwrap();
    app.reset_project_view(&ctx);
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"catsb","segment_id":"S1","token":4}),
    );
    let field = json!({"handle":handle,"control":"parent-id"});
    assert_eq!(execute(&mut app, &ctx, "get", field.clone())["value"], 3);
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"base-word","value":"cats"}),
    );
    assert_eq!(execute(&mut app, &ctx, "get", field)["value"], 3);
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"parent-id","value":2}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"apply"}),
    );
    assert_eq!(app.session.word(5).unwrap().formation.unwrap().parent_id, 2);
    assert_eq!(app.session.word(6).unwrap().formation.unwrap().parent_id, 5);
    assert_eq!(app.session.word(3).unwrap().comment, "second");
}
