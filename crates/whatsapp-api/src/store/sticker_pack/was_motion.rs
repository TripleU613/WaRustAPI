//! Android 2.26.43.72 spatial keyframes for trusted WAS tray frames.
use rasterlottie::{Layer, PositionValue, ShapeItem};
use serde_json::{Value, json};

pub(super) fn has_path(keys: &Value) -> bool {
    keys.as_array().is_some_and(|keys| {
        keys.iter()
            .any(|k| k.get("to").is_some() || k.get("ti").is_some())
    })
}

fn point(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

pub(super) fn sample(keys: &Value, frame: f32, end: f32) -> Option<[f32; 2]> {
    let (key, a, b, t) = super::was_remap::segment(keys, frame, end)?;
    let (a, b) = (point(a)?, point(b)?);
    let t = f64::from(t.clamp(0., 1.));
    // NqR.A04 0000..0044 leaves identical endpoints without a path.
    // 006e..00de uses a line unless both offsets exist and at least one
    // is nonzero. Controls are relative to their respective endpoints.
    if a == b || t == 0. {
        return Some(a.map(|x| x as f32));
    }
    if t == 1. {
        return Some(b.map(|x| x as f32));
    }
    let offsets = match (key.get("to"), key.get("ti")) {
        (Some(out), Some(input)) => [point(out)?, point(input)?],
        _ => [[0.; 2]; 2],
    };
    if offsets == [[0.; 2]; 2] {
        return Some(std::array::from_fn(|i| (a[i] + t * (b[i] - a[i])) as f32));
    }
    // PjH.A06 01a8..01d2 multiplies eased progress by PathMeasure length.
    // Approximate that distance with a fixed-size chord table.
    let at = |u: f64| -> [f64; 2] {
        let v = 1. - u;
        std::array::from_fn(|i| {
            v * v * v * a[i]
                + 3. * v * u * (v * (a[i] + offsets[0][i]) + u * (b[i] + offsets[1][i]))
                + u * u * u * b[i]
        })
    };
    const STEPS: usize = 128;
    let mut lengths = [0.; STEPS + 1];
    let mut prev = a;
    for i in 1..=STEPS {
        let p = at(i as f64 / STEPS as f64);
        lengths[i] = lengths[i - 1] + (p[0] - prev[0]).hypot(p[1] - prev[1]);
        prev = p;
    }
    let distance = lengths[STEPS] * t;
    let i = lengths.partition_point(|&d| d < distance).clamp(1, STEPS);
    let weight = (distance - lengths[i - 1]) / (lengths[i] - lengths[i - 1]);
    let result = at(((i - 1) as f64 + weight) / STEPS as f64);
    result
        .iter()
        .all(|v| v.abs() <= 1_000_000.)
        .then(|| result.map(|v| v as f32))
}

pub(super) fn freeze(layers: &mut [Layer], frame: f32, end: f32) -> Option<()> {
    let apply = |position: &mut Option<PositionValue>| -> Option<()> {
        if let Some(PositionValue::Combined(v)) = position
            && let Some(keys) = &v.keyframes
            && has_path(keys)
        {
            if v.expression.is_some() {
                return None;
            }
            v.keyframes = Some(json!(sample(keys, frame, end)?));
            v.animated = Some(0);
        }
        Some(())
    };
    fn visit(
        items: &mut [ShapeItem],
        apply: &impl Fn(&mut Option<PositionValue>) -> Option<()>,
    ) -> Option<()> {
        for item in items {
            if matches!(item.item_type.as_str(), "tr" | "rc" | "el") {
                apply(&mut item.position)?;
            }
            visit(&mut item.items, apply)?;
        }
        Some(())
    }
    for layer in layers {
        if let Some(t) = &mut layer.transform {
            apply(&mut t.position)?;
        }
        visit(&mut layer.shapes, &apply)?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distance_is_not_the_cubic_parameter() {
        let keys = json!([{"t":0,"s":[0,0],"e":[80,0],"to":[0,0],"ti":[-80,0]},{"t":10}]);
        let [x, y] = sample(&keys, 5., 20.).unwrap();
        assert!((x - 40.).abs() < 0.01);
        assert_eq!(y, 0.);
    }
    #[test]
    fn links_spatial_segment_then_line_and_stationary_point() {
        let keys = json!([{"t":0,"s":[0,0],"to":[0,40],"ti":[0,40]},{"t":10,"s":[40,0],"to":[6,5]},{"t":20,"s":[60,0],"e":[60,0],"to":[10,0],"ti":[0,10]},{"t":30}]);
        assert_eq!(sample(&keys, 5., 30.), Some([20., 30.]));
        assert_eq!(sample(&keys, 15., 30.), Some([50., 0.]));
        assert_eq!(sample(&keys, 25., 30.), Some([60., 0.]));
    }
}
