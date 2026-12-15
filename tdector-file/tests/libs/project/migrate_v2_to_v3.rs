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
    let expected: Value = serde_json::from_str(EXPECTED).expect("v3 project");
    for input in [V1, INPUT, EXPECTED] {
        let value = serde_json::from_str(input).expect("fixture JSON");
        let project = load_project_from_json(value).expect("load project");
        let saved = convert_to_saved_project(&project).expect("save v3");
        assert_eq!(serde_json::to_value(saved).expect("v3 JSON"), expected);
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
    value["version"] = json!(3);
    assert_eq!(serde_json::to_value(saved).expect("v3 JSON"), value);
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
