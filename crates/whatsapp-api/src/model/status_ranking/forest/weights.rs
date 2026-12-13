//! Android 2.26.43.72 I4h.A00 output-weight selection.
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    model_name: String,
    version: i32,
    settings: Map<String, Value>,
}

pub(super) fn resolve(
    direct: Option<HashMap<String, f64>>,
    config: Option<Config>,
) -> Result<Option<HashMap<String, f64>>, &'static str> {
    let Some(config) = config else {
        return Ok(direct);
    };
    if direct.is_some() {
        return Err("supply either weights or weight_config");
    }
    // I4h.A00 0000–0044 and 1Xl.A11 append an underscore and the signed
    // HIM.A00 version to HIM.A02 before reading GuL.A01 (property 37858).
    let key = format!("{}_{}", config.model_name, config.version);
    let Some(entries) = config.settings.get(&key).and_then(Value::as_object) else {
        return Ok(None);
    };
    let mut result = HashMap::new();
    for (name, value) in entries {
        let weight = value
            .as_f64()
            .or_else(|| value.as_str()?.trim().parse().ok());
        if let Some(n) = weight
            && !n.is_nan()
        {
            result.insert(name.clone(), n);
        }
    }
    // 009a–00b6: an empty object disables all outputs. A nonempty
    // object with no usable weights falls back to the unweighted sum.
    Ok((!result.is_empty() || entries.is_empty()).then_some(result))
}
