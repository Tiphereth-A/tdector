use serde_json::{Value, json};
use tdector_file::project::{
    convert_to_saved_project,
    importer::migrate_to_latest,
    load_project_from_json,
    models::{SavedProjectV3, SavedProjectV4},
    try_convert_from_saved_project_v3, try_convert_from_saved_project_v4,
    update_v3::migrate_v3_to_v4,
};

const INPUT: &str = include_str!("sample/migrate_v3_to_v4.json");
const EXPECTED: &str = include_str!("sample/migrate_v3_to_v4.expected.json");

#[test]
fn test_migrate_v3_to_v4() {
    let input = serde_json::from_str(INPUT).expect("v3 fixture");
    let expected: Value = serde_json::from_str(EXPECTED).expect("v4 fixture");
    let migrated = migrate_v3_to_v4(input).expect("upgrade to v4");
    assert_eq!(migrated, expected);
}

#[test]
fn migration_accepts_only_version_three() {
    for version in [json!(1), json!(2), json!(4), json!(5), Value::Null] {
        let mut input: Value = serde_json::from_str(INPUT).expect("v3 fixture");
        input["version"] = version;
        assert!(migrate_v3_to_v4(input).is_err());
    }
}

#[test]
fn legacy_and_current_loaders_preserve_the_same_words_and_references() {
    let expected: Value = serde_json::from_str(EXPECTED).expect("v4 fixture");
    for input in [INPUT, EXPECTED] {
        let value: Value = serde_json::from_str(input).expect("fixture");
        let latest = migrate_to_latest(value.clone()).expect("current format");
        assert_eq!(serde_json::to_value(&latest).expect("saved JSON"), expected);
        let project = load_project_from_json(value).expect("load project");
        let saved = convert_to_saved_project(&project).expect("save project");
        assert_eq!(serde_json::to_value(saved).expect("saved JSON"), expected);
    }
    let legacy = try_convert_from_saved_project_v3(serde_json::from_str(INPUT).unwrap()).unwrap();
    let current =
        try_convert_from_saved_project_v4(serde_json::from_str(EXPECTED).unwrap()).unwrap();
    assert!(legacy.words.iter().eq(current.words.iter()));
}

#[test]
fn version_four_uses_stored_spellings_without_replaying_scripts() {
    let mut current: Value = serde_json::from_str(EXPECTED).expect("v4 fixture");
    current["words"][2]["spelling"] = json!("saved result");
    current["formation"][0]["command"] = json!(r#"fn transform(word) { throw "replayed"; }"#);
    let decoded = serde_json::from_value(current.clone()).expect("decode v4");
    for project in [
        load_project_from_json(current.clone()).expect("load JSON"),
        try_convert_from_saved_project_v4(decoded).expect("load decoded records"),
    ] {
        assert_eq!(project.segments[0].tokens[2].original, "saved result");
        assert_eq!(project.segments[0].tokens[7].original, "saved result");
        let saved = convert_to_saved_project(&project).expect("save");
        assert_eq!(serde_json::to_value(saved).expect("serialize"), current);
    }
}

#[test]
fn version_four_still_requires_valid_rule_references() {
    let mut current: Value = serde_json::from_str(EXPECTED).expect("v4 fixture");
    current["words"][2]["formation"]["rule_id"] = json!(99);
    assert!(load_project_from_json(current.clone()).is_err());
    assert!(try_convert_from_saved_project_v4(serde_json::from_value(current).unwrap()).is_err());
}

#[test]
fn export_rejects_a_missing_rule_even_on_an_unused_word() {
    let mut project = load_project_from_json(serde_json::from_str(EXPECTED).expect("v4 JSON"))
        .expect("v4 project");
    project.segments.clear();
    project.dictionary_start = None;
    project.formation_rules.clear();
    let err = convert_to_saved_project(&project).expect_err("missing formation rule");
    assert!(err.to_string().contains("Invalid rule 1 for word 3"));
}

#[test]
fn decoded_legacy_rules_use_the_current_script_after_an_edit() {
    let mut saved: SavedProjectV3 = serde_json::from_str(INPUT).expect("v3 fixture");
    let rule = &mut saved.formation[0];
    assert_eq!(rule.apply("cat").expect("prime script cache"), "cats");
    rule.command = r#"fn transform(word) { word + "z" }"#.into();
    let project = try_convert_from_saved_project_v3(saved).expect("migrate edited rule");
    assert_eq!(project.segments[0].tokens[2].original, "catz");
    assert_eq!(project.segments[0].tokens[6].original, "catzab");
    assert_eq!(
        project.formation_rules[0]
            .apply("cat")
            .expect("current script"),
        "catz"
    );
}

#[test]
fn decoded_v4_keeps_stored_spellings_and_uses_the_current_script_for_new_edits() {
    let mut saved: SavedProjectV4 = serde_json::from_str(EXPECTED).expect("v4 fixture");
    assert_eq!(
        saved.formation[0].apply("cat").expect("prime script cache"),
        "cats"
    );
    saved.formation[0].command = r#"fn transform(word) { word + "z" }"#.into();
    let project = try_convert_from_saved_project_v4(saved).expect("load edited v4");
    assert_eq!(project.segments[0].tokens[2].original, "cats");
    assert_eq!(
        project.formation_rules[0]
            .apply("cat")
            .expect("updated rule"),
        "catz"
    );
}

#[test]
fn identical_original_spellings_keep_their_distinct_meanings_through_migration() {
    let legacy = json!({
        "version":3,
        "vocabulary":{"original":[
            {"word":"bank","meaning":"financial institution"},
            {"word":"bank","meaning":"river edge"}
        ]},
        "sentences":[{"words":[1,0],"meaning":""}],
        "dictionary":[{"keyword":1,"items":[{"words":[0],"meaning":""},{"words":[],"meaning":""}]}]
    });
    let migrated = migrate_v3_to_v4(legacy).expect("upgrade homographs");
    assert!(migrated.get("glosses").is_none());
    let project = load_project_from_json(migrated).expect("load homographs");
    assert_eq!(
        project.words.get(1).expect("first root").gloss,
        "financial institution"
    );
    assert_eq!(
        project.words.get(2).expect("second root").gloss,
        "river edge"
    );
    assert_eq!(
        project.words.get(3).expect("copy of second root").gloss,
        "river edge"
    );
    assert_eq!(project.segments[2].tokens[0].word_id, 3);
    assert_eq!(project.segments[0].tokens[0].word_id, 2);
}

#[test]
fn development_v4_glosses_are_preserved_on_each_copy_and_unbound_words() {
    let old = json!({
        "version":4,"last_word_id":12,
        "words":[{"id":3,"spelling":"bank"},{"id":8,"spelling":"bank"}],
        "glosses":{"bank":"shared","cat":"animal"},
        "sentences":[{"words":[3,8,3],"meaning":""}]
    });
    let saved = migrate_to_latest(old.clone()).expect("upgrade earlier v4");
    let normalized = serde_json::to_value(&saved).expect("normalized JSON");
    assert!(normalized.get("glosses").is_none());
    assert_eq!(saved.last_word_id, 13);
    for mut project in [
        load_project_from_json(old.clone()).expect("load earlier v4"),
        try_convert_from_saved_project_v4(
            serde_json::from_value(old.clone()).expect("decode earlier v4"),
        )
        .expect("load decoded v4"),
        load_project_from_json(normalized).expect("load normalized v4"),
    ] {
        assert_eq!(project.words.get(3).expect("first copy").gloss, "shared");
        assert_eq!(project.words.get(8).expect("second copy").gloss, "shared");
        assert_eq!(project.words.get(13).expect("unused root").spelling, "cat");
        assert_eq!(project.words.get(13).expect("unused gloss").gloss, "animal");
        assert!(project.words.set_gloss(8, "separate".into()));
        let saved = convert_to_saved_project(&project).expect("save edited copies");
        let reloaded = load_project_from_json(serde_json::to_value(saved).expect("saved JSON"))
            .expect("reopen");
        assert_eq!(reloaded.words.get(3).expect("first copy").gloss, "shared");
        assert_eq!(
            reloaded.words.get(8).expect("second copy").gloss,
            "separate"
        );
    }
    let mut invalid = old;
    invalid["sentences"][0]["words"] = json!([13]);
    assert!(load_project_from_json(invalid).is_err());
}
