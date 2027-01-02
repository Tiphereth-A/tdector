use super::*;

fn invoke(app: &mut DecryptionApp, ctx: &Context, handle: &str, action: &str) -> Value {
    execute(app, ctx, "invoke", json!({"handle":handle,"action":action}))
}

fn from_menu(app: &mut DecryptionApp, ctx: &Context, token: usize, action: &str) -> String {
    let menu = open(
        app,
        ctx,
        json!({"kind":"word-menu","segment_id":"S1","token":token}),
    );
    let opened = invoke(app, ctx, &menu, action);
    assert_eq!(opened["kind"], action);
    opened["handle"].as_str().expect("dialog handle").into()
}

#[test]
fn menu_identity_operations_require_confirmation_and_keep_the_surviving_comment() {
    let (mut app, ctx, _) = app();
    app.session
        .load_json(include_str!(
            "../../../tdector-app/tests/fixtures/word-identities.json"
        ))
        .expect("two branches");
    app.reset_project_view(&ctx);
    let revision = app.session.revision();
    let copy = from_menu(&mut app, &ctx, 2, "copy-word");
    invoke(&mut app, &ctx, &copy, "cancel");
    assert_eq!(app.session.revision(), revision);
    let copy = from_menu(&mut app, &ctx, 2, "copy-word");
    invoke(&mut app, &ctx, &copy, "confirm");
    assert_eq!(app.session.project().segments[0].tokens[2].word_id, 7);
    assert_eq!(app.session.word(7).expect("copy").comment, "second");
    assert_eq!(app.session.project().segments[0].tokens[6].word_id, 3);
    let assign = from_menu(&mut app, &ctx, 6, "assign-word");
    let info = execute(&mut app, &ctx, "inspect", json!({"handle":assign}));
    let choices = &info["controls"][0]["choices"];
    // Excluding the selected copy (#2) must not renumber the other choices.
    for (index, id, badge) in [(0, 2, "#1"), (1, 7, "#3")] {
        assert_eq!(choices[index]["value"], id);
        let label = choices[index]["label"].as_str().expect("choice label");
        assert_eq!(label.split_whitespace().next(), Some(badge));
    }
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":assign,"control":"other-id","value":"7"}),
    );
    invoke(&mut app, &ctx, &assign, "confirm");
    assert_eq!(app.session.project().segments[0].tokens[6].word_id, 7);
    let merge = from_menu(&mut app, &ctx, 1, "merge-words");
    let revision = app.session.revision();
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":merge,"control":"other-id","value":3}),
    );
    invoke(&mut app, &ctx, &merge, "swap");
    let info = execute(&mut app, &ctx, "inspect", json!({"handle":merge}));
    assert_eq!(info["target"]["word_id"], 2);
    assert_eq!(info["results"]["source_id"], 3);
    assert_eq!(info["results"]["destination_id"], 2);
    assert_eq!(info["results"]["comment"], "first");
    assert_eq!(info["results"]["discards_comment"], true);
    assert_eq!(info["results"]["children"], 1);
    assert_eq!(app.session.revision(), revision);
    invoke(&mut app, &ctx, &merge, "confirm");
    assert_eq!(
        app.session.word(2).expect("surviving word").comment,
        "first"
    );
    assert!(app.session.word(3).is_err());
    assert_eq!(
        app.session
            .word(5)
            .expect("child")
            .formation
            .expect("redirected parent")
            .parent_id,
        2
    );
    assert_eq!(
        app.session.word(7).expect("independent copy").comment,
        "second"
    );
}

#[test]
fn identity_dialog_rejects_missing_or_incompatible_ids_and_stale_confirmations() {
    let (mut app, ctx, _) = app();
    let menu = open(
        &mut app,
        &ctx,
        json!({"kind":"word-menu","segment_id":"S1","token":0}),
    );
    let revision = app.session.revision();
    for action in ["assign-word", "merge-words"] {
        let error = app
            .control_execute(&ctx, "invoke", json!({"handle":menu,"action":action}))
            .expect_err("no duplicate for this spelling");
        assert_eq!(error.code, "action_disabled");
    }
    assert_eq!(app.session.revision(), revision);
    let copy = invoke(&mut app, &ctx, &menu, "copy-word");
    invoke(
        &mut app,
        &ctx,
        copy["handle"].as_str().expect("copy handle"),
        "confirm",
    );
    let selected = app.session.project().segments[0].tokens[0].word_id;
    let edit = json!({"kind":"assign-word","segment_id":"S1","token":0});
    let handle = open(&mut app, &ctx, edit.clone());
    let revision = app.session.revision();
    for invalid_id in [selected, 2, 0, 999] {
        let error = app
            .control_execute(
                &ctx,
                "set",
                json!({
                    "handle":handle,"control":"other-id","value": invalid_id
                }),
            )
            .expect_err("ineligible ID");
        assert_eq!(error.code, "invalid_input");
    }
    let err = app
        .control_execute(
            &ctx,
            "open",
            json!({
                "kind":"merge-words","segment_id":"S1","token":0
            }),
        )
        .expect_err("occupied dialog");
    assert_eq!(err.code, "already_open");
    assert_eq!(err.details.expect("existing handle")["handle"], handle);
    assert_eq!(open(&mut app, &ctx, edit), handle);
    assert_eq!(app.session.revision(), revision);
    let menu = open(
        &mut app,
        &ctx,
        json!({"kind":"word-menu","segment_id":"S1","token":0}),
    );
    assert!(app.apply_command(
        Command::CopyWord {
            segment: 0,
            token: 0
        },
        &ctx
    ));
    let err = app
        .control_execute(&ctx, "invoke", json!({"handle":handle,"action":"confirm"}))
        .expect_err("replaced occurrence");
    assert_eq!(err.code, "stale_handle");
    let err = app
        .control_execute(&ctx, "invoke", json!({"handle":menu,"action":"copy-word"}))
        .expect_err("the menu also belongs to the replaced ID");
    assert_eq!(err.code, "stale_handle");
    assert_ne!(app.session.project().segments[0].tokens[0].word_id, 1);
}

#[test]
fn merge_into_a_descendant_requires_swapping_or_detaching() {
    let (mut app, ctx, _) = app();
    app.session.load_json(&json!({
        "version":4, "formation":[{"description":"Identity","type":"inflection","command":"fn transform(word) { word }"}],
        "words":[{"id":1,"spelling":"cat","formation":null},
                 {"id":2,"spelling":"cat","comment":"discard","formation":{"parent_id":1,"rule_id":1}}],
        "sentences":[{"words":[1,2],"meaning":""}]
    }).to_string()).expect("identity fixture");
    app.reset_project_view(&ctx);
    let h = from_menu(&mut app, &ctx, 0, "merge-words");
    let error = app
        .control_execute(&ctx, "invoke", json!({"handle":h,"action":"confirm"}))
        .expect_err("invalid merge direction");
    assert_eq!(error.code, "action_disabled");
    assert!(error.message.contains("cycle"));
    assert!(!app.session.is_dirty());
    invoke(&mut app, &ctx, &h, "swap");
    let info = execute(&mut app, &ctx, "inspect", json!({"handle":h}));
    assert_eq!(info["results"]["comment"], "");
    assert_eq!(info["results"]["discards_comment"], true);
    invoke(&mut app, &ctx, &h, "confirm");
    assert_eq!(app.session.word(1).expect("surviving word").comment, "");
    assert!(app.session.word(2).is_err());
}

#[test]
fn gloss_controls_write_only_the_selected_copy_and_merge_keeps_the_destination() {
    let (mut app, ctx, main) = app();
    let copy = from_menu(&mut app, &ctx, 0, "copy-word");
    invoke(&mut app, &ctx, &copy, "confirm");
    let generation = app.control_windows.borrow().generation;
    let gloss =
        |row: &str, token: usize| format!("g{generation}:segment:{row}:token:{token}:gloss");
    let original = app.session.project().segments[1].tokens[1].word_id;
    let copied = app.session.project().segments[0].tokens[0].word_id;
    assert_ne!(original, copied);
    assert_eq!(
        app.session.word(copied).expect("copied cat").gloss,
        "animal"
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({
            "handle": main, "control": gloss("S1", 0), "value": "machine"
        }),
    );
    let state = execute(&mut app, &ctx, "inspect", json!({"handle":main}));
    let controls = state["controls"].as_array().expect("controls");
    for (id, expected) in [(gloss("S1", 0), "machine"), (gloss("S2", 1), "animal")] {
        let field = controls
            .iter()
            .find(|c| c["id"] == id)
            .expect("gloss control");
        assert_eq!(field["value"], expected);
    }
    let merge = from_menu(&mut app, &ctx, 0, "merge-words");
    let preview = execute(&mut app, &ctx, "inspect", json!({"handle":merge}));
    assert_eq!(preview["results"]["gloss"], "animal");
    assert_eq!(preview["results"]["discards_gloss"], true);
    assert!(
        preview["controls"][0]["choices"][0]["label"]
            .as_str()
            .expect("choice label")
            .contains("animal")
    );
    invoke(&mut app, &ctx, &merge, "confirm");
    assert!(app.session.word(copied).is_err());
    assert_eq!(
        app.session.word(original).expect("original cat").gloss,
        "animal"
    );
    assert_eq!(
        app.session.project().segments[0].tokens[0].word_id,
        original
    );
}
