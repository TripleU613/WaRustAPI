//! Offline Android 2.26.43.72 I4h.A07 status predictions.
use super::forest::Prediction;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    entries: Vec<(i64, Prediction)>,
    #[serde(default)]
    force_refresh: bool,
}

/// Resolved score snapshot keyed by local user identifiers. Its Debug
/// implementation omits identifiers, output labels and scores.
#[derive(Default, Deserialize)]
#[serde(from = "Snapshot")]
pub struct ScoreCache(HashMap<i64, Prediction>);

impl std::fmt::Debug for ScoreCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ScoreCache([redacted])")
    }
}

impl From<Snapshot> for ScoreCache {
    fn from(snapshot: Snapshot) -> Self {
        // I4h.CV0 001c–0038 starts from an empty map when forced.
        if snapshot.force_refresh {
            Self::default()
        } else {
            Self(snapshot.entries.into_iter().collect())
        }
    }
}

impl ScoreCache {
    /// I4h.AZn resolves the combined score. CV1 also needs the same map
    /// for presentation, so retain the full I9M result for inspection.
    pub fn get(&self, user: i64) -> Option<&Prediction> {
        self.0.get(&user)
    }

    /// I4h.CV0 0070–008a collects misses before any scoring. Absent
    /// features leave a miss unscored (01aa). Preserve unrelated entries.
    pub fn refresh(&mut self, users: &[i64], mut score: impl FnMut(usize) -> Option<Prediction>) {
        let mut new = HashMap::new();
        for (index, key) in users.iter().enumerate() {
            if !self.0.contains_key(key)
                && let Some(p) = score(index)
            {
                new.insert(*key, p);
            }
        }
        self.0.extend(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_skips_existing_scores_and_keeps_the_last_successful_duplicate() {
        let mut cache: ScoreCache = serde_json::from_str(
            r#"{"entries":[[4,{"outputs":[],"score":8}],[8,{"outputs":[],"score":9}]]}"#,
        )
        .unwrap();
        let mut called = Vec::new();
        cache.refresh(&[4, 3, 3, 6, 3], |i| {
            called.push(i);
            (i < 3).then_some(Prediction {
                score: i as f64,
                outputs: vec![],
                compact_used: None,
            })
        });
        assert_eq!(called, [1, 2, 3, 4]);
        assert_eq!(cache.get(3).unwrap().score, 2.0);
        assert_eq!(cache.get(4).unwrap().score, 8.0);
        assert_eq!(cache.get(8).unwrap().score, 9.0);
        assert!(cache.get(6).is_none());
        assert_eq!(format!("{cache:?}"), "ScoreCache([redacted])");
    }
}
