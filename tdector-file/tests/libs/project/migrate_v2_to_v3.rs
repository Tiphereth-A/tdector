use serde_json::{Value, json};
use tdector_file::project::{
    convert_to_saved_project, load_project_from_json, update_v2::migrate_v2_to_v3,
};

const V1: &str = include_str!("sample/migrate_v1_to_v2.json");
const INPUT: &str = include_str!("sample/migrate_v2_to_v3.json");
const EXPECTED: &str = include_str!("sample/migrate_v2_to_v3.expected.json");

#[test]
fn test_migrate_v2_to_v3() {
    let v2_value: Value = serde_json::from_str(INPUT).expect("Failed to parse INPUT");
    let migrated = migrate_v2_to_v3(v2_value).expect("Failed to migrate v2 JSON to v3");
    let expected_value: Value = serde_json::from_str(EXPECTED).expect("Failed to parse EXPECTED");

    assert_eq!(migrated, expected_value);
}

#[test]
fn legacy_projects_roundtrip_through_the_current_format() {
    let expected = load_project_from_json(serde_json::from_str(EXPECTED).unwrap()).unwrap();
    for input in [V1, INPUT, EXPECTED] {
        let value = serde_json::from_str(input).expect("fixture JSON");
        let project = load_project_from_json(value).expect("load project");
        let saved = convert_to_saved_project(&project).expect("save v4");
        assert_eq!(saved.version, 4);
        let reloaded = load_project_from_json(serde_json::to_value(saved).unwrap()).unwrap();
        assert!(reloaded.words.iter().eq(project.words.iter()));
        for word in expected.words.iter() {
            let actual = reloaded.words.matching(&word.spelling).next().unwrap();
            assert_eq!(actual.comment, word.comment);
            assert_eq!(actual.gloss, word.gloss);
            assert_eq!(actual.formation, word.formation);
        }
        assert_eq!(reloaded.segments.len(), expected.segments.len());
        for (row, expected_row) in reloaded.segments.iter().zip(&expected.segments) {
            assert_eq!(row.display_text(), expected_row.display_text());
            assert_eq!(row.translation, expected_row.translation);
            assert_eq!(row.comment, expected_row.comment);
        }
    }
}

#[test]
fn version_two_preserves_existing_dictionary_items_and_tokenizer_source() {
    let mut value: Value = serde_json::from_str(INPUT).expect("v2 project");
    value["tokenizer"] = json!("fn tokenize(line) { line.split() }\r\n");
    value["dictionary"] = json!([{"keyword": -1, "items": [
        {"words": [0], "meaning": "first", "comment": "one"},
        {"words": [-1], "meaning": "second", "comment": "two"}
    ]}]);

    let project = load_project_from_json(value.clone()).expect("extended v2 project");
    let saved = convert_to_saved_project(&project).expect("upgraded project");
    assert_eq!(saved.version, 4);
    assert_eq!(saved.tokenizer.as_deref(), value["tokenizer"].as_str());
    let restored = load_project_from_json(serde_json::to_value(saved).unwrap()).unwrap();
    assert_eq!(restored.dictionary_item_count(), 2);
    let meanings = &restored.segments[restored.sentence_count()..];
    assert_ne!(meanings[0].tokens[0].word_id, meanings[1].tokens[0].word_id);
    assert_eq!(meanings[0].tokens[0].word_id, meanings[1].tokens[1].word_id);
    for (a, b) in restored.segments.iter().zip(&project.segments) {
        assert_eq!(a.tokens, b.tokens);
        assert_eq!(a.comment, b.comment);
        assert_eq!(a.translation, b.translation);
    }
}

#[test]
fn migration_does_not_replace_invalid_dictionary_data() {
    let mut value: Value = serde_json::from_str(INPUT).expect("v2 project");
    value["dictionary"] = Value::Null;
    assert!(load_project_from_json(value).is_err());
}

#[test]
fn migration_accepts_only_version_two() {
    for version in [1, 3, 4] {
        let mut input: Value = serde_json::from_str(INPUT).expect("v2 project");
        input["version"] = json!(version);
        assert!(migrate_v2_to_v3(input).is_err());
    }
}
