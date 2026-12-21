use serde_json::Value;
use tdector_eval::{AppError, AppResult, check_execution};

pub fn migrate_v2_to_v3(mut value: Value) -> AppResult<Value> {
    check_execution()?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            AppError::InvalidProjectFormat("Missing or invalid version field".to_string())
        })?;
    if version != 2 {
        return Err(AppError::InvalidProjectFormat(format!(
            "Expected version 2 for migration, got {version}"
        )));
    }

    // Some version 2 files already contain dictionary entries and tokenizer
    // source. Only add the required dictionary when the field was absent.
    if value.get("dictionary").is_none() {
        value["dictionary"] = Value::Array(Vec::new());
    }
    value["version"] = Value::Number(3.into());
    Ok(value)
}
