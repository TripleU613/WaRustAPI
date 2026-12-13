//! Android 2.26.43.72 status ranking, resolved trees and compact forests.
mod boost;
mod compact;
pub mod logistic;
mod proto;
mod weights;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    Protobuf(Encoded),
    Arrays(Model),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Encoded {
    proto_hex: String,
    #[serde(default)]
    compact: bool,
    #[serde(default)]
    boost_config: boost::Rules,
    weights: Option<HashMap<String, f64>>,
    weight_config: Option<weights::Config>,
}

impl TryFrom<Source> for Forest {
    type Error = &'static str;
    fn try_from(input: Source) -> Result<Self, Self::Error> {
        match input {
            Source::Arrays(model) => Self::try_from(model),
            Source::Protobuf(input) => {
                let bytes = hex::decode(input.proto_hex)
                    .map_err(|_| "expected hexadecimal status model")?;
                proto::decode(
                    &bytes,
                    weights::resolve(input.weights, input.weight_config)?,
                    input.compact,
                    input.boost_config,
                )
            }
        }
    }
}

/// Android HaK model from resolved arrays or a hex-encoded GCl protobuf.
#[derive(Deserialize)]
#[serde(try_from = "Source")]
pub struct Forest {
    model: Model,
    packed: Option<compact::Compact>,
    requested_compact: bool,
}

impl std::fmt::Debug for Forest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Forest([redacted])")
    }
}

/// I4j.AI0 named predictions and their combined value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prediction {
    /// Per-output transformed scores in model order.
    pub outputs: Vec<(String, f64)>,
    /// Combined score after any eligible rule adjustments.
    pub score: f64,
    /// Present when the caller requested compact storage. False means fallback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact_used: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    features: Vec<String>,
    #[serde(default)]
    categories: HashMap<String, HashMap<String, i32>>,
    feature_is_categorical: Vec<bool>,
    outputs: Vec<String>,
    base_scores: Vec<f32>,
    objective: i32,
    #[serde(default)]
    boost_config: boost::Rules,
    weights: Option<HashMap<String, f64>>,
    weight_config: Option<weights::Config>,
    trees: Vec<Tree>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tree {
    values: Vec<f32>,
    features: Vec<i16>,
    left: Vec<i16>,
    right: Vec<i16>,
    default_left: Vec<bool>,
    #[serde(default)]
    category_offsets: Vec<usize>,
    #[serde(default)]
    category_values: Vec<i32>,
    leaf_vectors: Option<Vec<f32>>,
}

impl TryFrom<Model> for Forest {
    type Error = &'static str;
    fn try_from(mut model: Model) -> Result<Self, Self::Error> {
        model.weights = weights::resolve(model.weights.take(), model.weight_config.take())?;
        // HaK.<init> has at least one output. I4j.AI0 names an anonymous one "score".
        if model.outputs.is_empty() {
            model.outputs.push("score".into());
        }
        if model.outputs.len() != model.base_scores.len()
            || model.outputs.iter().collect::<HashSet<_>>().len() != model.outputs.len()
        {
            return Err("expected distinct output names and a base score per output");
        }
        if model.base_scores.iter().any(|v| !v.is_finite())
            || model
                .weights
                .iter()
                .flat_map(|w| w.values())
                .any(|v| !v.is_finite())
        {
            return Err("non-finite status model coefficient");
        }
        for tree in &model.trees {
            if tree
                .values
                .iter()
                .chain(tree.leaf_vectors.iter().flatten())
                .any(|n| !n.is_finite())
            {
                return Err("non-finite status tree value");
            }
            tree.validate()?;
        }
        Ok(Self {
            model,
            packed: None,
            requested_compact: false,
        })
    }
}

impl Tree {
    // Reject reachable cycles before scoring. An explicit stack avoids recursion
    // for a deep tree and retains the native short-array terminal cases.
    fn validate(&self) -> Result<(), &'static str> {
        let mut seen = vec![0u8; self.values.len()];
        let mut stack = vec![(0usize, false)];
        while let Some((i, exit)) = stack.pop() {
            let Some(mark) = seen.get_mut(i) else {
                continue;
            };
            if exit {
                *mark = 2;
                continue;
            }
            match *mark {
                1 => return Err("cyclic status tree"),
                2 => continue,
                _ => *mark = 1,
            }
            stack.push((i, true));
            if i < self.features.len() && self.left.get(i).is_some_and(|v| *v >= 0) {
                for &child in [self.left.get(i), self.right.get(i)].into_iter().flatten() {
                    if let Ok(index) = usize::try_from(child) {
                        stack.push((index, false));
                    }
                }
            }
        }
        Ok(())
    }

    fn category_right(offsets: &[usize], categories: &[i32], split: f32, value: f32) -> bool {
        // I0X.A00 006a–00ca. Membership goes right, an invalid category left.
        if !(0.0..16_777_216.0).contains(&value) || split < 0.0 || split.fract() != 0.0 {
            return false;
        }
        let slot = split as usize;
        let Some(&end) = slot.checked_add(1).and_then(|i| offsets.get(i)) else {
            return false;
        };
        let start = offsets[slot];
        categories
            .get(start..end)
            .is_some_and(|slice| slice.contains(&(value as i32)))
    }

    fn leaf(&self, inputs: &[Option<f32>], categorical: &[bool]) -> Option<f32> {
        let mut node = 0usize;
        loop {
            let &value = self.values.get(node)?;
            // I0X.A00 0000–002a returns the current index for terminal nodes.
            let (Some(&feature), Some(&left)) = (self.features.get(node), self.left.get(node))
            else {
                return Some(value);
            };
            if left < 0 {
                return Some(value);
            }
            let index = feature as usize;
            let right = match inputs.get(index).copied().flatten() {
                None => !self.default_left.get(node).copied().unwrap_or(false),
                Some(n) if categorical.get(index) == Some(&true) => {
                    Self::category_right(&self.category_offsets, &self.category_values, value, n)
                }
                Some(n) => n >= value,
            };
            let next = if right { *self.right.get(node)? } else { left };
            node = usize::try_from(next).ok()?;
        }
    }
}

impl Forest {
    /// Evaluate numeric and string maps for one resolved status snapshot.
    pub fn predict(
        &self,
        numeric: &BTreeMap<String, Number>,
        strings: &BTreeMap<String, String>,
    ) -> Prediction {
        let model = &self.model;
        // HaK.A01 resolves in feature order. Unknown category labels remain missing.
        let inputs: Vec<_> = model
            .features
            .iter()
            .map(|name| {
                if let Some(dictionary) = model.categories.get(name) {
                    strings
                        .get(name)
                        .and_then(|s| dictionary.get(s))
                        .map(|&n| n as f32)
                } else {
                    numeric.get(name).and_then(Number::as_f64).map(|n| n as f32)
                }
            })
            .collect();
        let mut sums = vec![0.0; model.outputs.len()];
        if let Some(compact) = &self.packed {
            compact.accumulate(&inputs, &model.feature_is_categorical, &mut sums);
        }
        for tree in &model.trees {
            let Some(leaf) = tree.leaf(&inputs, &model.feature_is_categorical) else {
                continue;
            };
            // I0V.AI3 widens f32 leaves into double accumulators, with zero
            // for vector components outside the array.
            if let Some(vector) = &tree.leaf_vectors {
                for (i, sum) in sums.iter_mut().enumerate() {
                    let slot = (leaf as i32).wrapping_add(i as i32);
                    if let Some(&n) = vector.get(slot as usize) {
                        *sum += f64::from(n);
                    }
                }
            } else {
                sums[0] += f64::from(leaf);
            }
        }
        let mut score = 0.0;
        let mut outputs = Vec::with_capacity(sums.len());
        for ((sum, name), &base) in sums.into_iter().zip(&model.outputs).zip(&model.base_scores) {
            // HaK.A00 objective 1 is additive. Other values use a logit prior.
            let p = f64::from(base);
            let n = if model.objective == 1 {
                sum + p
            } else {
                let prior = if p > 0.0 && p < 1.0 { p } else { 0.5 };
                1.0 / (1.0 + (-(sum + (prior / (1.0 - prior)).ln())).exp())
            };
            // I4j.AI0 0058–00cc distinguishes absent weights and missing keys.
            score += n * model
                .weights
                .as_ref()
                .map_or(1.0, |w| *w.get(name).unwrap_or(&0.0));
            outputs.push((name.clone(), n));
        }
        Prediction {
            outputs,
            score: model.boost_config.apply(numeric, score),
            compact_used: self.requested_compact.then_some(self.packed.is_some()),
        }
    }
}
