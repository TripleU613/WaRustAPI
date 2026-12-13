//! Android 2.26.43.72 I0W packed forest representation.
use super::Tree;
use std::ops::Range;

struct Bounds {
    nodes: Range<usize>,
    values: Range<usize>,
    offsets: Range<usize>,
    leaves: Range<usize>,
}

#[derive(Default)]
pub(super) struct Compact {
    bounds: Vec<Bounds>,
    features: Vec<i8>,
    left: Vec<i8>,
    default_left: Vec<u64>,
    values: Vec<f32>,
    offsets: Vec<usize>,
    categories: Vec<i32>,
    vectors: Vec<f32>,
}

impl Compact {
    pub(super) fn pack(trees: Vec<Tree>) -> Self {
        let mut out = Self::default();
        for tree in trees {
            let start = out.left.len();
            let values = out.values.len();
            let offsets = out.offsets.len();
            let leaves = out.vectors.len();
            // HeC.A0C 059a–05f8 packs the left child and feature into signed
            // bytes. Missing directions share a bit array across tree boundaries.
            out.features
                .extend(tree.features.into_iter().map(|v| v as i8));
            out.left.extend(tree.left.into_iter().map(|v| v as i8));
            out.default_left.resize(out.left.len().div_ceil(64), 0);
            for (i, flag) in tree.default_left.into_iter().enumerate() {
                if flag {
                    let bit = start + i;
                    out.default_left[bit / 64] |= 1u64 << (bit % 64);
                }
            }
            out.values.extend(tree.values);
            out.offsets.extend(
                tree.category_offsets
                    .into_iter()
                    .map(|offset| out.categories.len() + offset),
            );
            out.categories.extend(tree.category_values);
            if let Some(v) = tree.leaf_vectors {
                out.vectors.extend(v);
            }
            out.bounds.push(Bounds {
                nodes: start..out.left.len(),
                values: values..out.values.len(),
                offsets: offsets..out.offsets.len(),
                leaves: leaves..out.vectors.len(),
            });
        }
        out
    }

    fn leaf(&self, b: &Bounds, inputs: &[Option<f32>], categorical: &[bool]) -> Option<f32> {
        let values = &self.values[b.values.clone()];
        let mut i = 0;
        loop {
            let &split = values.get(i)?;
            if i >= b.nodes.len() {
                return Some(split);
            }
            let slot = b.nodes.start + i;
            let left = self.left[slot];
            if left < 0 {
                return Some(split);
            }
            let index = self.features[slot] as usize;
            // I0W.A00 00fc–0148 uses the next consecutive child for a right branch.
            let right = match inputs.get(index).copied().flatten() {
                None => self.default_left[slot / 64] & (1u64 << (slot % 64)) == 0,
                Some(n) if categorical.get(index) == Some(&true) => Tree::category_right(
                    &self.offsets[b.offsets.clone()],
                    &self.categories,
                    split,
                    n,
                ),
                Some(n) => n >= split,
            };
            i = left as usize + usize::from(right);
        }
    }

    pub(super) fn accumulate(
        &self,
        inputs: &[Option<f32>],
        categorical: &[bool],
        sums: &mut [f64],
    ) {
        for bounds in &self.bounds {
            let Some(leaf) = self.leaf(bounds, inputs, categorical) else {
                continue;
            };
            if sums.len() == 1 {
                sums[0] += f64::from(leaf);
                continue;
            }
            // I0W.AI3 0074–00ba prevents a vector from reaching the next tree.
            let vector = &self.vectors[bounds.leaves.clone()];
            for (i, sum) in sums.iter_mut().enumerate() {
                let slot = (leaf as i32).wrapping_add(i as i32);
                if let Some(&value) = vector.get(slot as usize) {
                    *sum += f64::from(value);
                }
            }
        }
    }
}
