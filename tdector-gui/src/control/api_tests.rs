use super::*;

#[path = "comment_target_tests.rs"]
mod comment_target_tests;
#[path = "formation_target_tests.rs"]
mod formation_target_tests;
#[path = "mouse_menu_tests.rs"]
mod mouse_menu_tests;
#[path = "word_edit_tests.rs"]
mod word_edit_tests;

fn app() -> (DecryptionApp, Context, String) {
    let ctx = Context::default();
    let mut app = DecryptionApp::default();
    assert!(app.import_text(
        "cat cats\ndog cat",
        "Fixture",
        &TokenizationRule::default_whitespace(),
        &ctx
    ));
    assert!(app.apply_command(
        Command::SetGloss {
            word: "cat".into(),
            meaning: "animal".into()
        },
        &ctx
    ));
    let saved = app.session.save_snapshot().expect("snapshot");
    assert!(app.session.acknowledge_saved(saved.token));
    app.sync_control_windows();
    let main = app.control_windows.borrow().main_handle().to_owned();
    (app, ctx, main)
}

fn execute(app: &mut DecryptionApp, ctx: &Context, command: &str, args: Value) -> Value {
    app.control_execute(ctx, command, args)
        .unwrap_or_else(|e| panic!("{command}: {}: {}", e.code, e.message))
}

fn open(app: &mut DecryptionApp, ctx: &Context, args: Value) -> String {
    execute(app, ctx, "open", args)["handle"]
        .as_str()
        .expect("handle")
        .into()
}

#[test]
fn drafts_round_trip_unicode_and_multiline_without_dirtying_until_save() {
    let (mut app, ctx, _) = app();
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"segment-comment","segment_id":"S1"}),
    );
    let text = "猫 🐈\nsecond line\r\n";
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"comment","value":text}),
    );
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":handle,"control":"comment"})
        )["value"],
        text
    );
    assert!(!app.session.is_dirty());
    assert_eq!(app.session.project().segments[0].comment, "");
    let reused = execute(
        &mut app,
        &ctx,
        "open",
        json!({"kind":"segment-comment","segment_id":"S1"}),
    );
    assert_eq!(reused["handle"], handle);
    assert_eq!(reused["reused"], true);
    let conflict = app
        .control_execute(
            &ctx,
            "open",
            json!({"kind":"segment-comment","segment_id":"S2"}),
        )
        .expect_err("occupied singleton");
    assert_eq!(conflict.code, "already_open");
    assert_eq!(conflict.details.expect("existing handle")["handle"], handle);
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"save"}),
    );
    assert!(app.session.is_dirty());
    assert_eq!(app.session.project().segments[0].comment, text);
    assert_eq!(
        app.control_execute(&ctx, "inspect", json!({"handle":handle}))
            .expect_err("closed")
            .code,
        "stale_handle"
    );
}

#[test]
fn cancel_discards_draft_and_reopen_uses_new_handle() {
    let (mut app, ctx, _) = app();
    let h = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":h,"control":"comment","value":"discard"}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"cancel"}),
    );
    let next = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
    );
    assert_ne!(h, next);
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":next,"control":"comment"})
        )["value"],
        ""
    );
    assert!(!app.session.is_dirty());
}

#[test]
fn formation_fields_refresh_preview_and_disabled_actions_are_rejected() {
    let (mut app, ctx, _) = app();
    let h = open(&mut app, &ctx, json!({"kind":"new-formation-rule"}));
    assert_eq!(
        app.control_execute(&ctx, "invoke", json!({"handle":h,"action":"create"}))
            .expect_err("empty description")
            .code,
        "action_disabled"
    );
    for (control, value) in [
        ("description", "Plural"),
        ("script", "fn transform(word) { word + \"s\" }"),
        ("test-word", "cat"),
    ] {
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":h,"control":control,"value":value}),
        );
    }
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":h,"control":"preview"})
        )["value"],
        "cats"
    );
    assert!(!app.session.is_dirty());
    assert_eq!(
        app.control_execute(
            &ctx,
            "set",
            json!({"handle":h,"control":"preview","value":"override"})
        )
        .expect_err("readonly")
        .code,
        "read_only_control"
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"create"}),
    );
    let h = open(
        &mut app,
        &ctx,
        json!({"kind":"word-formation","word":"cats"}),
    );
    assert_eq!(
        app.control_execute(&ctx, "invoke", json!({"handle":h,"action":"apply"}))
            .expect_err("no rule")
            .code,
        "action_disabled"
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":h,"control":"base-word","value":"cat"}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":h,"control":"rule","value":0}),
    );
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":h,"control":"preview"})
        )["value"],
        "cats"
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"apply"}),
    );
    let main = app.control_windows.borrow().main_handle().to_owned();
    let generation = app.control_windows.borrow().generation;
    assert_eq!(app.control_execute(&ctx,"set",json!({"handle":main,"control":format!("g{generation}:segment:S1:token:1:gloss"),"value":"blocked"})).expect_err("derived gloss").code,"read_only_control");
    let chain = open(
        &mut app,
        &ctx,
        json!({"kind":"formation-chain","segment_id":"S1","token":1}),
    );
    assert_eq!(
        execute(&mut app, &ctx, "inspect", json!({"handle":chain}))["results"]["steps"][0]["description"],
        "Plural"
    );
}

#[test]
fn immediate_edits_noops_sort_modes_and_project_generation() {
    let (mut app, ctx, main) = app();
    let generation = app.control_windows.borrow().generation;
    let revision = app.session.revision();
    for legacy in ["segment:0:translation", "segment:1:token:0:gloss"] {
        let control = format!("g{generation}:{legacy}");
        assert!(
            app.control_execute(
                &ctx,
                "set",
                json!({"handle":main,"control":control,"value":"wrong row"}),
            )
            .is_err()
        );
        assert_eq!(app.session.revision(), revision);
    }
    let id = format!("g{generation}:segment:S1:translation");
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":main,"control":id,"value":"猫"}),
    );
    let revision = app.session.revision();
    let noop = execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":main,"control":id,"value":"猫"}),
    );
    assert_eq!(noop["changed"], false);
    assert_eq!(revision, app.session.revision());
    for sort in [
        "index-asc",
        "index-desc",
        "original-asc",
        "original-desc",
        "length-asc",
        "length-desc",
        "count-asc",
        "count-desc",
        "translated-ratio-asc",
        "translated-ratio-desc",
        "translated-count-asc",
        "translated-count-desc",
    ] {
        execute(
            &mut app,
            &ctx,
            "set",
            json!({"handle":main,"control":"sort","value":sort}),
        );
        assert_eq!(
            execute(
                &mut app,
                &ctx,
                "get",
                json!({"handle":main,"control":"sort"})
            )["value"],
            sort
        );
    }
    let popup = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
    assert!(app.import_text(
        "replacement",
        "New",
        &TokenizationRule::default_whitespace(),
        &ctx
    ));
    assert_eq!(app.control_windows.borrow().main_handle(), main);
    assert_eq!(
        app.control_execute(&ctx, "inspect", json!({"handle":popup}))
            .expect_err("stale popup")
            .code,
        "stale_handle"
    );
    assert_eq!(
        app.control_execute(
            &ctx,
            "set",
            json!({"handle":main,"control":id,"value":"no"})
        )
        .expect_err("stale control")
        .code,
        "unknown_control"
    );
}

#[test]
fn pin_preserves_handles_and_sessions_reject_each_others_handles() {
    let (mut app, ctx, _) = app();
    let h = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
    let pinned = execute(
        &mut app,
        &ctx,
        "open",
        json!({"kind":"references","word":"cat","pinned":true}),
    );
    assert_eq!(pinned["handle"], h);
    assert_eq!(
        execute(&mut app, &ctx, "inspect", json!({"handle":h}))["pinned"],
        true
    );
    let second = open(&mut app, &ctx, json!({"kind":"references","word":"dog"}));
    assert_ne!(h, second);
    let mut other = DecryptionApp::default();
    assert_eq!(
        other
            .control_execute(&ctx, "inspect", json!({"handle":h}))
            .expect_err("different instance")
            .code,
        "stale_handle"
    );
}

#[test]
fn dirty_shutdown_keeps_a_real_confirmation_and_cancel_preserves_project() {
    let (mut app, ctx, _) = app();
    assert!(app.apply_command(
        Command::SetTranslation {
            segment: 0,
            translation: "changed".into()
        },
        &ctx
    ));
    let result = execute(&mut app, &ctx, "quit", json!({}));
    assert_eq!(result["closed"], false);
    let h = result["handle"].as_str().expect("confirmation");
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"cancel"}),
    );
    assert!(!app.closing);
    assert!(app.session.is_dirty());
    let result = execute(&mut app, &ctx, "quit", json!({}));
    let result = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":result["handle"],"action":"confirm"}),
    );
    assert_eq!(result["closed"], true);
    assert!(app.closing);
}

#[test]
fn invalid_geometry_controls_and_scope_are_rejected() {
    let (mut app, ctx, main) = app();
    assert_eq!(
        app.control_execute(
            &ctx,
            "focus",
            json!({"handle":main,"control":"does-not-exist"})
        )
        .expect_err("unknown")
        .code,
        "unknown_control"
    );
    assert_eq!(
        app.control_execute(
            &ctx,
            "scroll",
            json!({"handle":main,"area":"g999:segment:S1","x":0,"y":0})
        )
        .expect_err("stale")
        .code,
        "unknown_control"
    );
    let h = open(
        &mut app,
        &ctx,
        json!({"kind":"segment-menu","segment_id":"S1"}),
    );
    assert_eq!(
        app.control_execute(&ctx, "resize", json!({"handle":h,"width":300,"height":300}))
            .expect_err("not resizable")
            .code,
        "unsupported_operation"
    );
}

struct Files {
    directory: PathBuf,
}

#[test]
fn definitions_and_references_have_independent_results_and_pins() {
    let (mut app, ctx, _) = app();
    let handle = open(&mut app, &ctx, json!({"kind":"definition","word":"cat"}));
    let popup = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    assert_eq!(popup["results"]["items"], json!([]));
    assert_eq!(popup["results"]["total"], 0);

    app.session
        .import_texts(
            "cat runs",
            "cat animal\ndog sees cat\ncat pet",
            "Fixture",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import dictionary");
    app.reset_project_view(&ctx);
    let references = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
    let (definitions, usages) = app.session.lookup_maps();
    for pinned in [false, true] {
        let handle = open(
            &mut app,
            &ctx,
            json!({"kind":"definition","word":"cat","pinned":pinned}),
        );
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_popups(ui.ctx(), &definitions, &usages, &mut None);
            app.render_pinned_popups(ui.ctx(), &definitions, &usages, &mut None);
        });
        output.textures_delta.clear();
        let popup = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
        assert!(popup["geometry"].is_object());
        assert_eq!(popup["pinned"], pinned);
        assert_eq!(popup["results"]["total"], 2);
        assert_eq!(popup["results"]["items"][0]["segment_id"], "D1");
        assert_eq!(popup["results"]["items"][1]["segment_id"], "D2");
        let popup = execute(&mut app, &ctx, "inspect", json!({"handle":references}));
        assert!(popup["geometry"].is_object());
        assert_eq!(popup["pinned"], false);
        assert_eq!(popup["results"]["total"], 4);
        assert_eq!(popup["results"]["items"][0]["text"], "cat runs");
        assert_eq!(popup["results"]["items"][1]["text"], "cat animal");
        assert_eq!(popup["results"]["items"][2]["text"], "cat pet");
        assert_eq!(popup["results"]["items"][3]["text"], "dog sees cat");
    }
}

#[test]
fn open_resolves_displayed_segment_ids_before_selecting_a_token() {
    let (mut app, ctx, _) = app();
    app.session
        .import_texts(
            "cat runs",
            "cat animal\ndog sees cat\ncat pet",
            "Fixture",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import dictionary");
    app.reset_project_view(&ctx);
    let status = execute(&mut app, &ctx, "status", json!({}));
    assert_eq!(status["sentence_count"], 1);
    assert_eq!(status["dictionary_item_count"], 3);
    assert_eq!(status["segment_count"], 4);
    let main = execute(
        &mut app,
        &ctx,
        "inspect",
        json!({"handle":status["main_handle"]}),
    );
    assert_eq!(main["displayed_segments"], json!(["S1", "D1", "D2", "D3"]));
    let generation = main["generation"].as_u64().expect("generation");
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":main["handle"], "control":format!("g{generation}:segment:D2:translation"), "value":"pet"}),
    );
    assert_eq!(app.session.project().segments[2].translation, "pet");
    assert!(app.session.project().segments[0].translation.is_empty());
    for (id, word) in [
        ("S1", "runs"),
        ("D1", "animal"),
        ("D2", "pet"),
        ("D3", "sees"),
    ] {
        let handle = open(
            &mut app,
            &ctx,
            json!({"kind":"word-menu", "segment_id":id, "token":1}),
        );
        let popup = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
        assert!(popup["target"].get("segment").is_none());
        assert_eq!(popup["target"]["segment_id"], id);
        assert_eq!(popup["target"]["word"], word);
        let windows = execute(&mut app, &ctx, "windows", json!({}));
        let listed = windows["windows"]
            .as_array()
            .expect("windows")
            .iter()
            .find(|window| window["handle"] == handle)
            .expect("open menu");
        assert_eq!(listed["target"], popup["target"]);
        execute(&mut app, &ctx, "close", json!({"handle":handle}));
    }
    for args in [
        json!({"kind":"segment-comment"}),
        json!({"kind":"segment-comment","segment":0}),
        json!({"kind":"segment-comment","segment_index":0}),
        json!({"kind":"segment-comment","segment_id":"S1","segment_index":0}),
        json!({"kind":"segment-comment","segment_id":1}),
        json!({"kind":"segment-comment","segment_id":"1"}),
        json!({"kind":"segment-comment","segment_id":"S0"}),
        json!({"kind":"segment-comment","segment_id":"S2"}),
        json!({"kind":"segment-comment","segment_id":"0"}),
        json!({"kind":"segment-comment","segment_id":"D0"}),
        json!({"kind":"segment-comment","segment_id":"D1","segment":0}),
        json!({"kind":"segment-comment","segment_id":"2"}),
        json!({"kind":"segment-comment","segment_id":"D4"}),
        json!({"kind":"segment-comment","segment_id":format!("D{}", usize::MAX)}),
    ] {
        assert!(app.control_execute(&ctx, "open", args).is_err());
    }
}

#[test]
fn menu_actions_open_the_selected_sentence_or_dictionary_item() {
    let (mut app, ctx, _) = app();
    let project = json!({
        "version": 3,
        "formation": [{
            "description":"Plural", "type":"inflection",
            "command":r#"fn transform(word) { word + "s" }"#
        }],
        "vocabulary": {
            "original": [{"word":"cat","meaning":"feline"}, {"word":"dog","meaning":"canine"}],
            "formatted": [{"word":[0,0]}, {"word":[1,0]}]
        },
        "sentences": [{"words":[0,-1],"meaning":""}],
        "dictionary": [{"keyword":1,"items":[{"words":[-2],"meaning":""}]}]
    });
    app.session
        .load_json(&project.to_string())
        .expect("menu fixture");
    app.reset_project_view(&ctx);
    let revision = app.session.revision();
    for (id, base, word) in [("S1", "cat", "cats"), ("D1", "dog", "dogs")] {
        for action in [
            "segment-comment",
            "similar-segments",
            "word-comment",
            "word-formation",
            "formation-chain",
            "remove-formation-rule",
        ] {
            let row_action = matches!(action, "segment-comment" | "similar-segments");
            let target = if row_action {
                json!({"kind":"segment-menu", "segment_id":id})
            } else {
                json!({"kind":"word-menu", "segment_id":id, "token":1})
            };
            let menu = open(&mut app, &ctx, target);
            let opened = execute(
                &mut app,
                &ctx,
                "invoke",
                json!({"handle":menu, "action":action}),
            );
            let handle = &opened["handle"];
            let popup = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
            assert_eq!(popup["kind"], action);
            let target = &popup["target"];
            if row_action || matches!(action, "formation-chain" | "remove-formation-rule") {
                assert_eq!(target["segment_id"], id);
            }
            if !row_action {
                assert_eq!(target["word"], word);
            }
            if action == "word-formation" {
                let draft = execute(
                    &mut app,
                    &ctx,
                    "get",
                    json!({"handle":handle, "control":"base-word"}),
                );
                assert_eq!(draft["value"], base);
            }
            execute(&mut app, &ctx, "close", json!({"handle":handle}));
        }
    }
    assert_eq!(app.session.revision(), revision);
}

#[test]
fn regrouping_invalidates_old_controls_and_keeps_drafts_on_their_meaning() {
    let (mut app, ctx, main) = app();
    // D1 and D3 share a spelling, but only D3 and S1 use the plural rule.
    let project = json!({
        "version": 3,
        "formation": [{
            "description": "Plural",
            "type": "inflection",
            "command": r#"fn transform(word) { word + "s" }"#
        }],
        "vocabulary": {
            "original": [
                {"word":"cat","meaning":"animal"}, {"word":"cats","meaning":"group"},
                {"word":"dog","meaning":""}, {"word":"first","meaning":""},
                {"word":"second","meaning":""}, {"word":"third","meaning":""}
            ],
            "formatted": [{"word":[0,0]}]
        },
        "sentences": [{"words":[-1],"meaning":""}],
        "dictionary": [
            {"keyword":1,"items":[{"words":[3],"meaning":""}]},
            {"keyword":2,"items":[{"words":[4],"meaning":""}]},
            {"keyword":-1,"items":[{"words":[5],"meaning":""}]}
        ]
    });
    app.session
        .load_json(&project.to_string())
        .expect("dictionary");
    app.reset_project_view(&ctx);
    let generation = app.control_windows.borrow().generation;
    let draft = open(
        &mut app,
        &ctx,
        json!({"kind":"segment-comment","segment_id":"D3"}),
    );
    let word_draft = open(
        &mut app,
        &ctx,
        json!({"kind":"word-comment","segment_id":"D3","token":1}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":word_draft,"control":"comment","value":"word on third"}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":draft,"control":"comment","value":"on third"}),
    );
    let similarity = open(
        &mut app,
        &ctx,
        json!({"kind":"similar-segments","segment_id":"D2"}),
    );
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":similarity,"action":"pin"}),
    );

    // Detachment preserves both IDs. Only an explicit merge regroups these rows.
    let removal = open(
        &mut app,
        &ctx,
        json!({"kind":"remove-formation-rule","segment_id":"S1","token":0}),
    );
    let result = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":removal,"action":"remove"}),
    );
    assert!(result.get("moved_segments").is_none());
    assert_eq!(app.control_windows.borrow().generation, generation);
    let outcome = app
        .execute_gui_command(
            Command::MergeWords {
                source: 7,
                destination: 2,
            },
            &ctx,
        )
        .unwrap();
    assert_eq!(
        json!(outcome.moved_segment_ids(app.session.project())),
        json!({"D2":"D3","D3":"D2"})
    );
    assert_eq!(app.control_windows.borrow().generation, generation + 1);
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":word_draft,"action":"save"}),
    );
    assert_eq!(
        app.session.token_comment(2, 1).expect("third").1,
        "word on third"
    );
    for handle in [draft, similarity] {
        assert_eq!(
            app.control_execute(&ctx, "inspect", json!({"handle":handle}))
                .expect_err("old target")
                .code,
            "stale_handle"
        );
    }
    let stale_control = format!("g{generation}:segment:D3:translation");
    assert_eq!(
        app.control_execute(
            &ctx,
            "set",
            json!({"handle":main,"control":stale_control,"value":"wrong"})
        )
        .expect_err("old row")
        .code,
        "unknown_control"
    );
    let windows = execute(&mut app, &ctx, "windows", json!({}));
    let windows = windows["windows"].as_array().expect("open windows");
    let pinned = windows
        .iter()
        .find(|w| w["kind"] == "similar-segments")
        .expect("pinned search");
    assert_eq!(pinned["target"]["segment_id"], "D3");
    let draft = windows
        .iter()
        .find(|w| w["kind"] == "segment-comment")
        .expect("open comment draft");
    assert_eq!(draft["target"]["segment_id"], "D2");
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":draft["handle"],"action":"save"}),
    );
    let rows = &app.session.project().segments;
    assert_eq!(rows[0].display_text(), "cats");
    assert_eq!(rows[2].dictionary_keyword(), Some("cats"));
    assert_eq!(
        app.session
            .project()
            .words
            .matching("cats")
            .next()
            .expect("original cats")
            .gloss,
        "group"
    );
    assert_eq!(rows[2].tokens[1].original, "third");
    assert_eq!(rows[2].comment, "on third");
    assert_eq!(rows[3].tokens[1].original, "second");
    assert!(rows[3].comment.is_empty() && rows[3].translation.is_empty());
}

#[test]
fn all_direct_popup_kinds_support_inspection() {
    let (mut app, ctx, _) = app();
    for args in [
        json!({"kind":"definition","word":"cat"}),
        json!({"kind":"references","word":"cat"}),
        json!({"kind":"similar-tokens","word":"cat"}),
        json!({"kind":"similar-segments","segment_id":"S1"}),
        json!({"kind":"word-menu","segment_id":"S1","token":0}),
        json!({"kind":"segment-menu","segment_id":"S1"}),
        json!({"kind":"formation-chain","segment_id":"S1","token":0}),
        json!({"kind":"word-formation","word":"cat"}),
        json!({"kind":"word-comment","segment_id":"S1","token":0}),
        json!({"kind":"segment-comment","segment_id":"S1"}),
        json!({"kind":"new-formation-rule"}),
    ] {
        let kind = args["kind"].clone();
        let handle = open(&mut app, &ctx, args);
        assert_eq!(
            execute(&mut app, &ctx, "inspect", json!({"handle":handle}))["kind"],
            kind
        );
        execute(&mut app, &ctx, "close", json!({"handle":handle}));
    }
}

#[test]
fn a_new_mouse_operation_invalidates_the_previous_file_confirmation() {
    let files = Files::new();
    let input = files.path("incoming.json");
    let (mut app, ctx, _) = app();
    std::fs::write(&input, app.session.save_snapshot().expect("snapshot").bytes).expect("fixture");
    assert!(app.apply_command(
        Command::SetTranslation {
            segment: 0,
            translation: "dirty".into()
        },
        &ctx
    ));
    let old = execute(&mut app, &ctx, "load", json!({"path":input}))["handle"].clone();
    assert!(app.control_data.pending.is_some());
    app.trigger_action(AppAction::Import, &ctx);
    assert!(app.control_data.pending.is_none());
    assert_eq!(
        app.control_execute(&ctx, "inspect", json!({"handle":old}))
            .expect_err("old confirmation")
            .code,
        "stale_handle"
    );
    let active = app
        .control_windows
        .borrow()
        .find("confirmation", None)
        .expect("replacement")
        .handle
        .clone();
    assert_ne!(old, active);
}
impl Files {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "tdector-control-test-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("test directory");
        Self { directory }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn atomic_save_conflicts_and_reload_acknowledge_the_exact_snapshot() {
    let files = Files::new();
    let output = files.path("project.json");
    let (mut app, ctx, main) = app();
    let first = execute(&mut app, &ctx, "save", json!({"output":output}));
    assert!(first["save_token"].as_str().is_some());
    assert!(!app.session.is_dirty());
    let generation = app.control_windows.borrow().generation;
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":main,"control":format!("g{generation}:segment:S1:translation"),"value":"Saved 猫\nline"}),
    );
    execute(&mut app, &ctx, "save", json!({}));
    assert!(!app.session.is_dirty());
    assert!(app.apply_command(
        Command::SetSegmentComment {
            segment: 0,
            comment: "mouse save".into()
        },
        &ctx
    ));
    app.save_project(&ctx);
    assert!(!app.session.is_dirty());
    execute(&mut app, &ctx, "save", json!({}));
    let saved = std::fs::read(&output).expect("saved bytes");
    let mut reloaded = DecryptionApp::default();
    execute(&mut reloaded, &ctx, "load", json!({"path":output}));
    assert_eq!(
        reloaded.session.project().segments[0].translation,
        "Saved 猫\nline"
    );
    std::fs::write(&output, b"external writer").expect("external change");
    let error = app
        .control_execute(&ctx, "save", json!({}))
        .expect_err("conflict");
    assert_eq!(error.code, "input_changed");
    assert!(
        error.details.expect("dialog")["dialog_handle"]
            .as_str()
            .is_some()
    );
    assert_eq!(
        std::fs::read(&output).expect("preserved"),
        b"external writer"
    );
    assert_ne!(saved, b"external writer");
}

#[test]
fn dirty_load_confirmation_retains_its_prepared_path_operation() {
    let files = Files::new();
    let input = files.path("incoming.json");
    let (mut app, ctx, _) = app();
    let mut replacement = tdector_app::Session::default();
    replacement
        .import_text(
            "replacement",
            "Incoming",
            &TokenizationRule::default_whitespace(),
        )
        .expect("import fixture");
    std::fs::write(&input, replacement.save_snapshot().expect("snapshot").bytes)
        .expect("write fixture");
    assert!(app.apply_command(
        Command::SetTranslation {
            segment: 0,
            translation: "dirty".into()
        },
        &ctx
    ));
    let pending = execute(&mut app, &ctx, "load", json!({"path":input}));
    assert_eq!(pending["applied"], false);
    assert_eq!(app.session.project().project_name, "Fixture");
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":pending["handle"],"action":"confirm"}),
    );
    assert_eq!(app.session.project().project_name, "Incoming");
    assert_eq!(
        app.control_data.source.as_ref().expect("bound file").0,
        input
    );
    assert!(!app.session.is_dirty());
    assert!(app.confirmation.is_none());
}

#[test]
fn new_project_excludes_previous_metadata_unless_replace_text_is_explicit() {
    let files = Files::new();
    let source = files.path("private.json");
    let input = files.path("sentences.txt");
    let previous = json!({
        "version": 3,
        "project_name": "Previous",
        "formation": [{
            "description": "Plural", "type": "inflection",
            "command": "fn transform(word) { word + \"s\" }"
        }],
        "vocabulary": {
            "original": [{"word":"secret","meaning":"private meaning","comment":"private comment"}],
            "formatted": [{"word":[0,0],"comment":"private derived comment"}]
        },
        "sentences": [{"words":[0,-1],"meaning":"private translation"}],
        "dictionary": [{"keyword":0,"items":[{"words":[-1],"meaning":"private definition"}]}]
    });
    std::fs::write(&source, previous.to_string()).expect("previous project");
    std::fs::write(&input, "unrelated").expect("new text");
    for (review, replace_text) in [(false, false), (true, false), (false, true), (true, true)] {
        let ctx = Context::default();
        let mut app = DecryptionApp::default();
        execute(&mut app, &ctx, "load", json!({"path":source}));
        let before = app.session.save_snapshot().expect("loaded project");
        let mut args = json!({"sentences":input,"tokenizer":"whitespace","review":review});
        if replace_text {
            args["replace_text"] = json!(true);
        }
        let result = execute(&mut app, &ctx, "new", args);
        if review {
            assert_eq!(
                app.session.save_snapshot().expect("pending").bytes,
                before.bytes
            );
            execute(
                &mut app,
                &ctx,
                "invoke",
                json!({"handle":result["handle"],"action":"apply"}),
            );
        }
        assert!(app.project_filename.is_none());
        assert!(app.control_data.source.is_none());
        assert!(!app.session.acknowledge_saved(before.token));
        assert!(app.session.is_dirty());
        assert_eq!(
            app.session
                .project()
                .words
                .matching("secrets")
                .any(|w| w.comment == "private derived comment"),
            replace_text
        );
        let output = files.path(&format!("created-{review}-{replace_text}.json"));
        execute(&mut app, &ctx, "save", json!({"output":output}));
        let saved: Value =
            serde_json::from_slice(&std::fs::read(output).expect("save")).expect("JSON");
        assert_eq!(
            saved["words"].as_array().unwrap().len(),
            if replace_text { 3 } else { 1 }
        );
        if replace_text {
            assert_eq!(saved["words"][0]["comment"], "private comment");
            assert_eq!(saved["words"][1]["comment"], "private derived comment");
            assert_eq!(saved["words"][0]["gloss"], "private meaning");
        } else {
            assert!(
                saved["words"]
                    .as_array()
                    .expect("saved words")
                    .iter()
                    .all(|word| word["gloss"] == "")
            );
        }
        assert_eq!(
            saved["formation"],
            if replace_text {
                previous["formation"].clone()
            } else {
                json!([])
            }
        );
        assert_eq!(saved["dictionary"], json!([]));
        assert_eq!(
            saved["sentences"],
            json!([{"words":[if replace_text {3} else {1}],"meaning":"","comment":""}])
        );
    }
    assert_eq!(
        std::fs::read_to_string(source).expect("source"),
        previous.to_string()
    );
}

#[test]
fn new_requires_input_and_a_tokenizer_and_never_commits_failed_tokenization() {
    let (mut app, ctx, _) = app();
    let before = app.session.save_snapshot().expect("before").bytes;
    for (command, args, code) in [
        ("import", json!({"path":"old.txt"}), "unknown_command"),
        ("new", json!({"tokenizer":"character"}), "invalid_input"),
        ("new", json!({"sentences":"unread.txt"}), "invalid_input"),
        (
            "new",
            json!({"sentences":"unread.txt","tokenizer":"whitespace","replace_text":"true"}),
            "invalid_input",
        ),
    ] {
        assert_eq!(
            app.control_execute(&ctx, command, args)
                .expect_err("invalid command")
                .code,
            code
        );
    }
    let files = Files::new();
    let input = files.path("sentences.txt");
    let script = files.path("invalid.rhai");
    std::fs::write(&input, "cat runs").expect("sentences");
    std::fs::write(&script, "fn tokenize(line) { [123] }").expect("invalid script");
    let error = app
        .control_execute(
            &ctx,
            "new",
            json!({"sentences": input, "tokenizer": script}),
        )
        .expect_err("wrong token type");
    assert_eq!(error.code, "script_error");
    assert_eq!(app.session.save_snapshot().expect("after").bytes, before);
    assert!(!app.session.is_dirty());
    assert!(app.pending_import.is_none());
}

#[test]
fn failed_dictionary_import_keeps_the_open_project_and_review_draft() {
    let (mut app, ctx, _) = app();
    let files = Files::new();
    let original = files.path("original.json");
    execute(&mut app, &ctx, "save", json!({"output":original}));
    let before = app.session.save_snapshot().expect("saved project");
    let input = files.path("sentences.txt");
    let dictionary = files.path("dictionary.txt");
    let script = files.path("tokenize.rhai");
    std::fs::write(&input, "unrelated").expect("sentences");
    std::fs::write(&dictionary, "bad").expect("dictionary");
    std::fs::write(
        &script,
        r#"fn tokenize(line) { if line == "bad" { throw "bad dictionary"; } [[0, line]] }"#,
    )
    .expect("script");
    let handle = execute(
        &mut app,
        &ctx,
        "new",
        json!({"sentences":input,"dictionary":dictionary,"tokenizer":script,"review":true}),
    )["handle"]
        .clone();
    let apply = json!({"handle":handle,"action":"apply"});
    let error = app
        .control_execute(&ctx, "invoke", apply.clone())
        .expect_err("dictionary failed");
    assert_eq!(error.code, "script_error");
    let after = app.session.save_snapshot().expect("retained project");
    assert_eq!(after.bytes, before.bytes);
    assert_eq!(after.token, before.token);
    assert!(!app.session.is_dirty());
    assert_eq!(app.project_filename.as_deref(), original.to_str());
    assert_eq!(
        app.control_data.source.as_ref().expect("source").0,
        original
    );

    let keep = json!({"handle":handle, "control":"replace-text"});
    assert_eq!(execute(&mut app, &ctx, "get", keep)["value"], false);
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"replace-text","value":"true"}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":handle,"control":"tokenizer","value":"word-based"}),
    );
    execute(&mut app, &ctx, "invoke", apply);
    assert_eq!(
        app.session
            .project()
            .words
            .matching("cat")
            .next()
            .expect("cat")
            .gloss,
        "animal"
    );
    assert_eq!(app.session.project().dictionary_item_count(), 1);
}

#[test]
fn new_creates_dictionary_only_and_preserves_requested_review_through_confirmation() {
    let files = Files::new();
    let dictionary = files.path("meanings.txt");
    let script = files.path("split.rhai");
    let source = "fn tokenize(line) { line.split(\"|\").map(|w| [0, w]) }\n";
    std::fs::write(&dictionary, "猫犬\n猫鳥").expect("dictionary");
    let (mut app, ctx, _) = app();
    let created = execute(
        &mut app,
        &ctx,
        "new",
        json!({"dictionary":dictionary,"tokenizer":"character"}),
    );
    assert_eq!(created["applied"], true);
    assert_eq!(created["project_name"], "meanings");
    assert_eq!(created["sentence_count"], 0);
    assert_eq!(created["dictionary_item_count"], 2);
    let project = app.session.project();
    assert_eq!(project.segments[0].tokens[1].original, "犬");
    for (index, row) in project.segments.iter().enumerate() {
        assert_eq!(
            project.words.copy_number("猫", row.tokens[0].word_id),
            Some(index + 1)
        );
    }
    assert!(app.pending_import.is_none());
    assert!(app.session.is_dirty());

    std::fs::write(&dictionary, "cat|pet").expect("replacement");
    std::fs::write(&script, source).expect("custom script");
    let pending = execute(
        &mut app,
        &ctx,
        "new",
        json!({"dictionary":dictionary,"tokenizer":script,"review":true}),
    );
    assert_eq!(pending["kind"], "confirmation");
    assert!(app.pending_import.is_none());
    std::fs::write(&script, "changed after request").expect("modify source");
    let draft = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":pending["handle"],"action":"confirm"}),
    );
    assert_eq!(draft["kind"], "import-options");
    assert_eq!(app.session.project().dictionary_item_count(), 2);
    let preview = execute(
        &mut app,
        &ctx,
        "get",
        json!({"handle":draft["handle"],"control":"preview"}),
    );
    assert_eq!(preview["value"], json!(["cat", "pet"]));
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":draft["handle"],"action":"apply"}),
    );
    assert_eq!(app.session.project().tokenizer.as_deref(), Some(source));
    assert_eq!(app.session.project().dictionary_item_count(), 1);
}

#[test]
fn failed_one_step_import_previews_the_new_tokenizer() {
    let files = Files::new();
    let dictionary = files.path("dictionary.txt");
    std::fs::write(&dictionary, " cat animal").expect("dictionary");
    let (mut app, ctx, _) = app();
    let handle = execute(
        &mut app,
        &ctx,
        "new",
        json!({"dictionary":dictionary,"tokenizer":"whitespace","review":true}),
    )["handle"]
        .clone();
    let get = |app: &mut DecryptionApp, name: &str| {
        execute(app, &ctx, "get", json!({"handle":handle,"control":name}))["value"].clone()
    };
    assert_eq!(get(&mut app, "preview"), json!(["cat", "animal"]));
    let error = app
        .control_execute(
            &ctx,
            "invoke",
            json!({"handle":handle,"action":"character-based"}),
        )
        .expect_err("leading space becomes a blank keyword");
    assert_eq!(error.code, "invalid_input");
    assert_eq!(get(&mut app, "tokenizer"), "character-based");
    assert_eq!(
        get(&mut app, "preview"),
        json!([" ", "c", "a", "t", " ", "a", "n", "i", "m", "a", "l"])
    );
}

#[test]
fn import_previews_both_builtins_and_preserves_the_custom_draft_until_cancel() {
    let files = Files::new();
    let path = files.path("import.txt");
    std::fs::write(&path, "\r\nα β\r\n  \nnext").expect("text");
    let (mut app, ctx, _) = app();
    let before = app.session.revision();
    let handle = execute(
        &mut app,
        &ctx,
        "new",
        json!({"sentences":path,"tokenizer":"whitespace","review":true}),
    )["handle"]
        .clone();
    let get = |app: &mut DecryptionApp, name: &str| {
        execute(app, &ctx, "get", json!({"handle":handle,"control":name}))["value"].clone()
    };
    let set = |app: &mut DecryptionApp, name: &str, value: &str| {
        execute(
            app,
            &ctx,
            "set",
            json!({"handle":handle,"control":name,"value":value}),
        );
    };

    let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    assert_eq!(inspection["results"]["sentence_count"], 2);
    assert_eq!(inspection["results"]["dictionary_item_count"], 0);
    for area in ["sentences", "dictionary", "script", "preview"] {
        execute(
            &mut app,
            &ctx,
            "scroll",
            json!({"handle":handle, "area":area, "x":0, "y":12}),
        );
    }
    assert_eq!(get(&mut app, "tokenizer"), "word-based");
    for (choice, rule, tokens) in [
        (
            "word-based",
            TokenizationRule::default_whitespace(),
            json!(["α", "β"]),
        ),
        (
            "character-based",
            TokenizationRule::default_character(),
            json!(["α", " ", "β"]),
        ),
    ] {
        set(&mut app, "tokenizer", choice);
        assert_eq!(get(&mut app, "script"), rule.command);
        assert_eq!(get(&mut app, "preview"), tokens);
        let error = app
            .control_execute(
                &ctx,
                "set",
                json!({
                    "handle":handle,"control":"script","value":"bad edit"
                }),
            )
            .expect_err("built-in script is read-only");
        assert_eq!(error.code, "read_only_control");
    }

    set(&mut app, "tokenizer", "custom-script");
    set(&mut app, "script", "fn tokenize(line) {");
    assert_eq!(get(&mut app, "preview"), json!([]));
    assert!(app.pending_import.as_ref().expect("draft").preview.is_err());
    assert!(app.error_message.is_none());
    let script = "fn tokenize(line) { [[0, line]] }";
    set(&mut app, "script", script);
    set(&mut app, "tokenizer", "word-based");
    set(&mut app, "tokenizer", "custom-script");
    assert_eq!(get(&mut app, "script"), script);
    assert_eq!(get(&mut app, "preview"), json!(["α β"]));

    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":handle,"action":"cancel"}),
    );
    assert!(app.pending_import.is_none());
    assert_eq!(app.session.revision(), before);
    assert!(!app.session.is_dirty());
}

#[test]
fn import_custom_tokenizer_previews_and_applies_in_the_same_dialog() {
    let files = Files::new();
    let input = files.path("import.txt");
    let dictionary = files.path("dictionary.txt");
    std::fs::write(&input, "alpha beta\ngamma").expect("text");
    std::fs::write(&dictionary, "\u{feff}alpha first\nalpha second").expect("dictionary");
    let (mut app, ctx, _) = app();
    let imported = execute(
        &mut app,
        &ctx,
        "new",
        json!({"sentences":input,"dictionary":dictionary,"tokenizer":"whitespace","review":true}),
    );
    let custom = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":imported["handle"],"action":"custom-script"}),
    );
    assert_eq!(imported["handle"], custom["handle"]);
    let h = custom["handle"].as_str().expect("custom handle");
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":h,"control":"script","value":r#"fn tokenize(line) {
            let tokens = line.split().map(|w| [0, w]);
            tokens.push([1, "."]);
            tokens
        }"#}),
    );
    execute(
        &mut app,
        &ctx,
        "set",
        json!({"handle":h,"control":"test-text","value":"alpha beta"}),
    );
    let tested = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"test"}),
    );
    assert_eq!(tested["preview"], json!(["alpha", "beta"]));
    assert_eq!(tested["separators"], json!({"1":"."}));
    let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":h}));
    assert_eq!(
        inspection["results"]["preview_separators"],
        tested["separators"]
    );
    assert!(!app.session.is_dirty());
    execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":h,"action":"apply"}),
    );
    assert!(app.session.is_dirty());
    assert_eq!(
        app.session.project().segments[0].tokens[0].original,
        "alpha"
    );
    assert_eq!(
        app.session.lookup_maps().0.expect("definitions")["alpha"],
        [2, 3]
    );
    assert_eq!(
        app.session.project().segments[3].tokens[1].original,
        "second"
    );
    assert!(app.pending_import.is_none());
}

#[test]
fn removal_confirmation_tracks_live_rule_and_disables_after_last_removal() {
    let (mut app, ctx, _) = app();
    for description in ["Plural", "Alternative plural"] {
        assert!(app.apply_command(
            Command::CreateFormationRule {
                description: description.into(),
                rule_type: tdector_eval::FormationType::Inflection,
                command: "fn transform(word) { word + \"s\" }".into(),
            },
            &ctx
        ));
    }
    let apply = |rule| Command::ApplyFormationRule {
        word: "cats".into(),
        base_word: "cat".into(),
        rule,
    };
    assert!(app.apply_command(apply(0), &ctx));
    let handle = open(
        &mut app,
        &ctx,
        json!({"kind":"remove-formation-rule","segment_id":"S1","token":1}),
    );
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":handle,"control":"rule-description"})
        )["value"],
        "Plural"
    );
    assert!(app.apply_command(apply(1), &ctx));
    assert_eq!(
        execute(
            &mut app,
            &ctx,
            "get",
            json!({"handle":handle,"control":"rule-description"})
        )["value"],
        "Alternative plural"
    );
    let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    assert!(
        inspection["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == "remove" && a["enabled"] == true)
    );
    assert!(app.apply_command(
        Command::RemoveFormationRule {
            segment: 0,
            token: 1
        },
        &ctx
    ));
    let inspection = execute(&mut app, &ctx, "inspect", json!({"handle":handle}));
    assert_eq!(inspection["target"]["word"], "cats");
    for (name, value) in [
        ("word", "cats"),
        ("base-word", "cats"),
        ("rule-description", ""),
    ] {
        assert_eq!(
            execute(
                &mut app,
                &ctx,
                "get",
                json!({"handle":handle,"control":name})
            )["value"],
            value
        );
    }
    assert!(
        inspection["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == "remove" && a["enabled"] == false)
    );
    let revision = app.session.revision();
    let error = app
        .control_execute(&ctx, "invoke", json!({"handle":handle,"action":"remove"}))
        .unwrap_err();
    assert_eq!(error.code, "action_disabled");
    assert_eq!(app.session.revision(), revision);
    assert_eq!(
        app.remove_formation_rule_popup
            .as_ref()
            .unwrap()
            .formatted_word,
        "cats"
    );
}

#[test]
fn word_menu_keeps_the_same_word_and_references_after_rule_removal() {
    let (mut app, ctx, _) = app();
    assert!(app.apply_command(
        Command::CreateFormationRule {
            description: "Plural".into(),
            rule_type: tdector_eval::FormationType::Inflection,
            command: "fn transform(word) { word + \"s\" }".into(),
        },
        &ctx
    ));
    assert!(app.apply_command(
        Command::ApplyFormationRule {
            word: "cats".into(),
            base_word: "cat".into(),
            rule: 0,
        },
        &ctx
    ));
    let menu = open(
        &mut app,
        &ctx,
        json!({"kind":"word-menu","segment_id":"S1","token":1}),
    );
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
    assert_eq!(app.session.project().segments[0].display_text(), "cat cats");
    assert!(app.session.formation_chain(0, 1).expect("chain").is_empty());
    let inspected = execute(&mut app, &ctx, "inspect", json!({"handle":menu}));
    assert_eq!(
        inspected["target"],
        json!({"word":"cats","word_id":2,"segment_id":"S1","token":1})
    );
    assert_eq!(app.word_menu_popup.as_ref().unwrap().0, "cats");
    let reference = execute(
        &mut app,
        &ctx,
        "invoke",
        json!({"handle":menu,"action":"references"}),
    );
    let inspected = execute(
        &mut app,
        &ctx,
        "inspect",
        json!({"handle":reference["handle"]}),
    );
    assert_eq!(inspected["kind"], "references");
    assert_eq!(inspected["target"]["word"], "cats");
    assert_eq!(
        app.reference_popup.as_ref().expect("reference popup").word,
        "cats"
    );
}
