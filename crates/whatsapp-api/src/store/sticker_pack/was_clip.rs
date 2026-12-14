//! Canvas-aligned composition bounds, Android 2.26.43.72 Q5a.A0B.
use rasterlottie::{AnimatedValue, Layer};
use serde_json::Value;

// The translation (including the anchor) cancels when pulling the mapped
// bounding box back through the same affine transform.
#[derive(Clone, Copy)]
pub(super) struct Basis([f64; 4]);

fn fixed(v: &AnimatedValue) -> Option<&Value> {
    if v.expression.is_some() || v.animated == Some(1) {
        return None;
    }
    v.keyframes.as_ref()
}

impl Basis {
    pub(super) const IDENTITY: Self = Self([1., 0., 0., 1.]);
    pub(super) fn bits(self) -> [u64; 4] {
        self.0.map(f64::to_bits)
    }
    fn append(self, layer: &Layer) -> Option<Self> {
        let Some(t) = &layer.transform else {
            return Some(self);
        };
        let (x, y) = if let Some(scale) = &t.scale {
            let v = fixed(scale)?.as_array()?;
            (v.first()?.as_f64()? / 100., v.get(1)?.as_f64()? / 100.)
        } else {
            (1., 1.)
        };
        let angle = if let Some(rotation) = &t.rotation {
            let k = fixed(rotation)?;
            k.as_f64().or_else(|| k.get(0)?.as_f64())?
        } else {
            0.
        };
        let (s, c) = angle.to_radians().sin_cos();
        let [a, b, d, e] = self.0;
        Some(Self([
            (a * c + b * s) * x,
            (b * c - a * s) * y,
            (d * c + e * s) * x,
            (e * c - d * s) * y,
        ]))
    }
    // Called only after the local parent chain has passed validation.
    pub(super) fn resolve(self, layers: &[Layer], layer: &Layer) -> Option<Self> {
        let basis = if let Some(index) = layer.parent {
            self.resolve(layers, layers.iter().find(|p| p.index == Some(index))?)?
        } else {
            self
        };
        basis.append(layer)
    }
    fn bounds(self, w: f64, h: f64) -> Option<[[f64; 2]; 4]> {
        // Q5a.A0B 045c..047a maps RectF, then 04f8..050a clips the
        // canvas to its axis-aligned bounds. Compute half-extents about
        // the transformed center, then invert the linear part.
        let [a, b, c, d] = self.0;
        let det = a * d - b * c;
        if !det.is_finite() || det == 0. {
            return None;
        }
        let x = (a.abs() * w + b.abs() * h) * 0.5;
        let y = (c.abs() * w + d.abs() * h) * 0.5;
        let corners = [[-x, -y], [x, -y], [x, y], [-x, y]].map(|[u, v]| {
            [
                w * 0.5 + (d * u - b * v) / det,
                h * 0.5 + (a * v - c * u) / det,
            ]
        });
        corners
            .iter()
            .flatten()
            .all(|n| n.abs() <= 1_000_000.)
            .then_some(corners)
    }
}

pub(super) fn intersect(layer: &mut Layer, raw: &Value, basis: Option<Basis>) -> Option<()> {
    let dimension = |key| raw.get(key).and_then(Value::as_f64).unwrap_or_default();
    let (w, h) = (dimension("w"), dimension("h"));
    if w <= 0. || h <= 0. {
        return Some(());
    }
    let corners = basis.unwrap_or(Basis::IDENTITY).bounds(w, h)?;
    let zero = [[0, 0]; 4];
    layer.masks.push(
        serde_json::from_value(serde_json::json!({
            "mode":"i","inv":false,"o":{"a":0,"k":100},
            "pt":{"a":0,"k":{"c":true,"v":corners,"i":zero,"o":zero}}
        }))
        .ok()?,
    );
    Some(())
}
