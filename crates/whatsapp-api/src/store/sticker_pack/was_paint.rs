//! Android 2.26.43.72 vector paint colors at one composition frame.
use rasterlottie::{AnimatedValue, ShapeItem};
use serde_json::{Value, json};

// PfA.A00 and A01 transfer between encoded sRGB and linear light.
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        f64::from((v + 0.055) / 1.055).powf(f64::from(2.4_f32)) as f32
    }
}
fn encoded(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        (f64::from(1.055_f32) * f64::from(v).powf(f64::from(1. / 2.4_f32)) - f64::from(0.055_f32))
            as f32
    }
}

fn channel(a: f32, b: f32, t: f32) -> f32 {
    // PfA.A02 linearizes RGB before mixing, then rounds back to bytes.
    if a == b {
        return a;
    }
    let x = linear(a);
    (255. * encoded(x + (linear(b) - x) * t)).round() / 255.
}

fn endpoints(v: &AnimatedValue, frame: f32, end: f32) -> Option<(&Value, &Value, f32)> {
    if v.expression.is_some() {
        return None;
    }
    let k = v.keyframes.as_ref()?;
    if k.get(0)?.is_object() {
        let (a, b, t) = super::was_remap::interval(k, frame, end)?;
        Some((a, b, t.clamp(0., 1.)))
    } else {
        Some((k, k, 0.))
    }
}

fn rgb(src: &Value) -> Option<[f32; 3]> {
    let values = [
        src.get(0)?.as_f64()?,
        src.get(1)?.as_f64()?,
        src.get(2)?.as_f64()?,
    ];
    // Q5w.CQu 0058..0098 chooses the range for the entire triple.
    let factor = if values.iter().all(|n| *n <= 1.) {
        255.
    } else {
        1.
    };
    if values.iter().any(|n| !(0.0..=255.).contains(&(n * factor))) {
        return None;
    }
    Some(values.map(|n| (n * factor).trunc() as f32 / 255.))
}

fn gradient(item: &mut ShapeItem, frame: f32, end: f32) -> Option<()> {
    let data = item.gradient_data()?;
    let (a, b, t) = endpoints(&data.colors, frame, end)?;
    let (a, b) = (a.as_array()?, b.as_array()?);
    let stop_end = data.point_count.checked_mul(4)?;
    if stop_end == 0
        || stop_end > a.len()
        || a.len() != b.len()
        || !(a.len() - stop_end).is_multiple_of(2)
    {
        return None;
    }
    let mut values = Vec::with_capacity(a.len());
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let (x, y) = (a.as_f64()? as f32, b.as_f64()? as f32);
        // Q5v.CQu packs RGB bytes. PjH.A06 0244..0272 interpolates
        // stop positions separately from PfA.A02 colors.
        let v = if i < stop_end && i % 4 != 0 {
            let byte = |n: f32| (n.clamp(0., 1.) * 255.).trunc() / 255.;
            channel(byte(x), byte(y), t)
        } else {
            x + (y - x) * t
        };
        values.push(v);
    }
    item.extra.get_mut("g")?["k"] = json!({"a":0,"k":values});
    Some(())
}

pub(super) fn freeze(items: &mut [ShapeItem], frame: f32, end: f32) -> Option<()> {
    for item in items {
        if item.hidden {
            continue;
        }
        match item.item_type.as_str() {
            "gr" => freeze(&mut item.items, frame, end)?,
            "fl" | "st" => {
                let Some(v) = item.color.as_mut() else {
                    continue;
                };
                let (a, b, t) = endpoints(v, frame, end)?;
                let (a, b) = (rgb(a)?, rgb(b)?);
                // Q5Y.AOg masks out packed alpha. Q5X.AOg sets stroke
                // alpha separately. Leave opacity to the paint transform.
                v.keyframes = Some(json!([
                    channel(a[0], b[0], t),
                    channel(a[1], b[1], t),
                    channel(a[2], b[2], t),
                    1
                ]));
                v.animated = Some(0);
            }
            "gf" | "gs" => gradient(item, frame, end)?,
            _ => {}
        }
    }
    Some(())
}
