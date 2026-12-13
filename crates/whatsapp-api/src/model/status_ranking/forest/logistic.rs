//! Android 2.26.43.72 I4i scoring when the tree model is unavailable.
use super::{Prediction, boost};
use crate::model::status_ranking::Engagement;
use serde::Deserialize;
use serde_json::{Number, Value};
use std::collections::{BTreeMap, HashMap};

/// I4i constructor values resolved offline. The caller selects this path
/// explicitly because device model availability is unknown.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Logistic {
    // IDJ.invoke 04b4 reads string property 13646.
    #[serde(deserialize_with = "parse")]
    coefficients: Option<HashMap<String, f64>>,
    // 195.A01 is 1XC.invoke case 27, integer property 11493.
    denominator_offset: i32,
    #[serde(default)]
    boost_config: boost::Rules,
}

impl std::fmt::Debug for Logistic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Logistic([redacted])")
    }
}

fn parse<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<HashMap<String, f64>>, D::Error> {
    let text = String::deserialize(d)?;
    // I4i.<init> 0012–0080 catches JSONException around the whole loop.
    let parsed = serde_json::from_str::<HashMap<String, Value>>(&text)
        .ok()
        .and_then(|entries| {
            entries
                .into_iter()
                .map(|(k, v)| {
                    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
                    Some((k, n))
                })
                .collect()
        });
    Ok(parsed)
}

impl Logistic {
    /// Score the projected numeric map and the merged thirty-day counters.
    pub fn predict(&self, numeric: &BTreeMap<String, Number>, month: Engagement) -> Prediction {
        // I4i.AI0 0014–0096 narrows each input through floatValue() before
        // multiplying by a double coefficient. The intercept is added last.
        let mut logit = 0.0;
        if let Some(weights) = &self.coefficients {
            for (key, value) in numeric {
                if let Some(n) = value.as_f64() {
                    logit += f64::from(n as f32) * weights.get(key).copied().unwrap_or_default();
                }
            }
            logit += weights.get("intercept").copied().unwrap_or_default();
        }
        // Hex.<init> 0012–0048 reads Hdu.A07, HMX.A00 clicks / A02 impressions.
        let prior = 1.0 / (1.0 + (-logit).exp());
        let denominator = self.denominator_offset.wrapping_add(month.impressions);
        let raw = (prior + f64::from(month.clicks)) / f64::from(denominator);
        // AI0 00cc–00fa checks the result before I4h.CV0 adjusts it.
        let score = if raw.is_finite() && raw >= 0.0 {
            raw
        } else {
            0.0
        };
        Prediction {
            score: self.boost_config.apply(numeric, score),
            outputs: Vec::new(),
            compact_used: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_inputs_narrow_before_accumulation_and_boost_after_validation() {
        let mut config = serde_json::json!({
            "denominator_offset":1,
            "coefficients":r#"{"impressions_at_30d":1,"intercept":-16777216}"#,
            "boost_config":r#"{"cross_post_source==1":{"boost_value":-0.25}}"#
        });
        let inputs = BTreeMap::from([
            ("impressions_at_30d".into(), 16_777_217.into()),
            ("cross_post_source".into(), 1.into()),
        ]);
        let score = |config| {
            serde_json::from_value::<Logistic>(config)
                .unwrap()
                .predict(&inputs, Engagement::default())
                .score
        };
        // Java floatValue rounds 2^24 + 1 to 2^24, leaving a zero logit.
        assert_eq!(score(config.clone()), 0.25);
        config["denominator_offset"] = 0.into();
        // Zero denominator clears the raw score. A later rule may reduce it.
        assert_eq!(score(config), -0.25);
    }
}
