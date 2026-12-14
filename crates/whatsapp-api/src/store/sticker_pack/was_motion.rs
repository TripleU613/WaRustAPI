//! Android 2.26.43.72 spatial keyframes for trusted WAS tray frames.
use rasterlottie::{Layer, PositionValue, ShapeItem};
use serde_json::{Value, json};

fn point(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

pub(super) fn sample(keys: &Value, frame: f32, end: f32) -> Option<[f32; 2]> {
    let (key, a, b, t) = super::was_remap::segment(keys, frame, end, None)?;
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

// The renderer models the split flag as u8. Preserve JSON boolean
// position flags without touching unrelated scale or shape fields.
pub(super) fn normalize(value: &mut Value) {
    match value {
        Value::Object(obj) => {
            if let Some(p) = obj.get_mut("p")
                && let Some(flag) = p.get("s").and_then(Value::as_bool)
                && p.get("x").is_some()
                && p.get("y").is_some()
            {
                p["s"] = u8::from(flag).into();
            }
            obj.values_mut().for_each(normalize);
        }
        Value::Array(values) => values.iter_mut().for_each(normalize),
        _ => {}
    }
}

pub(super) fn resolve(position: &mut PositionValue, frame: f32, end: f32) -> Option<()> {
    let pair = match position {
        // PjH.A08 001c..004a advances two independent scalar tracks.
        PositionValue::Split(v) if v.split == Some(1) => {
            let axis = |value: &rasterlottie::AnimatedValue| {
                if value.expression.is_some() {
                    return None;
                }
                super::was_remap::seconds(value.keyframes.as_ref()?, frame, end)
            };
            [axis(v.x.as_ref()?)?, axis(v.y.as_ref()?)?]
        }
        PositionValue::Combined(v) => {
            let Some(keys) = &v.keyframes else {
                return Some(());
            };
            if !keys.get(0).is_some_and(Value::is_object) {
                return Some(());
            }
            if v.expression.is_some() {
                return None;
            }
            let (active, _, _, _) = super::was_remap::segment(keys, frame, end, Some(0))?;
            if active.get("to").is_some() || active.get("ti").is_some() {
                sample(keys, frame, end)?
            } else {
                // PjH.A05 007a..00ae and NqB.A0B 0054..007a pass
                // separate eased fractions into the two coordinate lerps.
                let axis = |i: usize| -> Option<f32> {
                    let (_, a, b, t) = super::was_remap::segment(keys, frame, end, Some(i))?;
                    let start = a.get(i)?.as_f64()? as f32;
                    Some(start + (b.get(i)?.as_f64()? as f32 - start) * t)
                };
                [axis(0)?, axis(1)?]
            }
        }
        _ => return Some(()),
    };
    if !pair.iter().all(|n| n.abs() <= 1_000_000.) {
        return None;
    }
    *position = PositionValue::Combined(rasterlottie::AnimatedValue {
        animated: Some(0),
        keyframes: Some(json!(pair)),
        expression: None,
    });
    Some(())
}

// PWA.A00 case 23 and 2L9.A1O enable PS3.A0E only for numeric one.
// PS3.A00 0054..00ac samples at progress + 0x38d1b717 and restores
// progress before applying atan2(dy,dx) in place of authored rotation.
fn heading(position: &PositionValue, frame: f32, origin: f32, span: f32) -> Option<f32> {
    let at = |time: f32| {
        let mut p = position.clone();
        resolve(&mut p, time, origin + span)?;
        let PositionValue::Combined(v) = p else {
            return None;
        };
        if v.expression.is_some() {
            return None;
        }
        Some(point(v.keyframes.as_ref()?)?.map(|n| n as f32))
    };
    let [x, y] = at(frame)?;
    let progress = (frame - origin) / span;
    let ahead = origin + (progress + 0.0001) * span;
    let [u, v] = at(ahead)?;
    if x == u && y == v {
        return Some(0.);
    }
    Some((v - y).atan2(u - x).to_degrees())
}

pub(super) fn freeze(
    layers: &mut [Layer],
    raw: &Value,
    frame: f32,
    origin: f32,
    span: f32,
) -> Option<()> {
    let end = origin + span;
    let apply = |position: &mut Option<PositionValue>| -> Option<()> {
        if let Some(p) = position {
            resolve(p, frame, end)?;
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
    for (index, layer) in layers.iter_mut().enumerate() {
        if let Some(t) = &mut layer.transform {
            if raw[index]["ao"].as_f64() == Some(1.) {
                let angle = match &t.position {
                    Some(position) => heading(position, frame, origin, span)?,
                    None => 0.,
                };
                t.rotation = Some(rasterlottie::AnimatedValue {
                    animated: Some(0),
                    keyframes: Some(json!(angle)),
                    expression: None,
                });
            }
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
    fn heading_follows_curve_and_independent_axes() {
        let track: PositionValue = serde_json::from_value(json!({"a":1,"k":[
           {"t":0,"s":[0,0],"e":[40,0],"to":[0,40],"ti":[0,40]},{"t":10}
        ]}))
        .unwrap();
        for (t, expected) in [(0., 90.), (5., 0.), (10., 0.)] {
            assert!((heading(&track, t, 0., 10.).unwrap() - expected).abs() < 0.1);
        }
        let split: PositionValue = serde_json::from_value(json!({"s":1,
            "x":{"a":1,"k":[{"t":0,"s":[10],"e":[20]},{"t":10}]},
            "y":{"a":1,"k":[{"t":0,"s":[20],"e":[0]},{"t":20}]}
        }))
        .unwrap();
        assert!((heading(&split, 5., 0., 20.).unwrap() + 45.).abs() < 0.1);
    }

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
