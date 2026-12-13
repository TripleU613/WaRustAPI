//! Android 2.26.43.72 HeC.A0C, model loading and representation selection.
use super::{Model, Tree};
use prost::Message;
use std::collections::HashMap;

// GCl.dynamicMethod info string, fields 1–8. GiZ.forNumber accepts 0 and 1.
#[derive(Message)]
struct AndroidModel {
    #[prost(string, repeated, tag = "1")]
    features: Vec<String>,
    #[prost(message, repeated, tag = "2")]
    trees: Vec<AndroidTree>,
    #[prost(int32, optional, tag = "3")]
    objective: Option<i32>,
    #[prost(double, optional, tag = "4")]
    base: Option<f64>,
    #[prost(string, repeated, tag = "5")]
    outputs: Vec<String>,
    #[prost(float, repeated, tag = "6")]
    bases: Vec<f32>,
    #[prost(message, repeated, tag = "7")]
    mappings: Vec<Mapping>,
    #[prost(bool, repeated, tag = "8")]
    categorical: Vec<bool>,
}

// GCe.dynamicMethod and P6D.<clinit> specify a string to uint32 map.
#[derive(Message)]
struct Mapping {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(map = "string, uint32", tag = "2")]
    codes: HashMap<String, u32>,
}

// GCf.dynamicMethod field 1 is node_. HeC.A0C 0808–0884 uses only
// field 2, flattening categories in repeated-record order.
#[derive(Message)]
struct Split {
    #[prost(uint32, repeated, tag = "2")]
    categories: Vec<u32>,
}

// GCm.dynamicMethod fields 1–8, packed primitive lists and GCf records.
#[derive(Message)]
struct AndroidTree {
    #[prost(int32, repeated, tag = "1")]
    features: Vec<i32>,
    #[prost(double, repeated, tag = "2")]
    conditions: Vec<f64>,
    #[prost(int32, repeated, tag = "3")]
    left: Vec<i32>,
    #[prost(int32, repeated, tag = "4")]
    right: Vec<i32>,
    #[prost(bool, repeated, tag = "5")]
    default_left: Vec<bool>,
    #[prost(message, repeated, tag = "6")]
    splits: Vec<Split>,
    #[prost(float, repeated, tag = "7")]
    vectors: Vec<f32>,
    #[prost(float, repeated, tag = "8")]
    values: Vec<f32>,
}

impl AndroidTree {
    // HeC.A0C 025a–02ce and 055c–059a validate the full model before
    // narrowing. A single incompatible tree selects I0V for all trees.
    fn packable(&self) -> bool {
        let n = self.features.len();
        let size = if self.values.is_empty() {
            self.conditions.len()
        } else {
            self.values.len()
        };
        self.left.len() == n
            && self.right.len() == n
            && self.default_left.len() <= n
            && size <= 0x1000000
            && self.features.iter().all(|&x| i8::try_from(x).is_ok())
            && self.left.iter().zip(&self.right).all(|(&l, &r)| {
                i8::try_from(l).is_ok()
                    && i8::try_from(r).is_ok()
                    && r == if l < 0 { l } else { l + 1 }
            })
    }

    fn resolve(self, multiple: bool) -> Tree {
        // HeC.A0C 06a4, 06d6 and 0704 use int-to-short, including sentinels.
        let narrow = |items: Vec<i32>| items.into_iter().map(|v| v as i16).collect();
        let mut category_offsets = vec![0];
        let mut category_values = Vec::new();
        for split in self.splits {
            category_values.extend(split.categories.into_iter().map(|v| v as i32));
            category_offsets.push(category_values.len());
        }
        Tree {
            // HeC.A0C 0744–07be prefers the float list over legacy doubles.
            values: if self.values.is_empty() {
                self.conditions.into_iter().map(|v| v as f32).collect()
            } else {
                self.values
            },
            features: narrow(self.features),
            left: narrow(self.left),
            right: narrow(self.right),
            default_left: self.default_left,
            category_offsets,
            category_values,
            // 2LD.A1K compares the output count with one. I0V.AI3
            // contributes nothing when a vector tree has no leaf data.
            leaf_vectors: multiple.then_some(self.vectors),
        }
    }
}

pub(super) fn decode(
    bytes: &[u8],
    weights: Option<HashMap<String, f64>>,
    compact: bool,
    boost_config: super::boost::Rules,
) -> Result<super::Forest, &'static str> {
    let m = AndroidModel::decode(bytes).map_err(|_| "invalid Android status model protobuf")?;
    // HeC.A0C 0130–0222. GiZ ordinal zero is the classifier.
    let objective = i32::from(m.objective == Some(1));
    let count = m.outputs.len().max(1);
    let mut base = m.base.unwrap_or_default();
    if objective == 0 && base == 0.0 {
        base = 0.5;
    }
    let mut base_scores = m.bases;
    base_scores.resize(count, base as f32);
    let categories = m
        .mappings
        .into_iter()
        .map(|m| {
            let codes = m
                .codes
                .into_iter()
                .map(|(name, code)| (name, code as i32))
                .collect();
            (m.name, codes)
        })
        .collect();
    let pack = compact && m.trees.iter().all(AndroidTree::packable);
    let mut forest = super::Forest::try_from(Model {
        features: m.features,
        feature_is_categorical: m.categorical,
        categories,
        outputs: m.outputs,
        base_scores,
        objective,
        boost_config,
        weights,
        weight_config: None,
        trees: m
            .trees
            .into_iter()
            .map(|tree| tree.resolve(count > 1))
            .collect(),
    })?;
    forest.requested_compact = compact;
    if pack {
        forest.packed = Some(super::compact::Compact::pack(std::mem::take(
            &mut forest.model.trees,
        )));
    }
    Ok(forest)
}
