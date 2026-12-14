//! Scalar WAS composition time remaps, Android 2.26.43.72.
use serde_json::Value;

fn scalar(value: &Value) -> Option<f32> {
    let value = match value.as_array().map(Vec::as_slice) {
        Some([x]) => x,
        Some(_) => return None,
        None => value,
    };
    value.as_f64().map(|n| n as f32)
}

fn cubic(t: f32, a: f32, b: f32) -> f32 {
    let inv = 1.0 - t;
    3.0 * inv * t * (inv * a + t * b) + t * t * t
}

// PgR.A00 passes clamped XY controls to 1GA.A00. Approximate Android's
// path interpolation by solving x(u)=t, then evaluating y(u).
fn ease(key: &Value, t: f32, axis: Option<usize>) -> Option<f32> {
    let (Some(out), Some(input)) = (key.get("o"), key.get("i")) else {
        return Some(t);
    };
    // A duplicated control across axes still defines one shared curve.
    let control = |v: &Value| {
        if let Some(values) = v.as_array() {
            if let Some(index) = axis
                && values.len() > 1
            {
                return scalar(values.get(index)?);
            }
            let first = values.first()?;
            if !values.iter().all(|x| x == first) {
                return None;
            }
            return scalar(first);
        }
        scalar(v)
    };
    let point = |p: &Value| {
        Some((
            control(p.get("x")?)?.clamp(-1.0, 1.0),
            control(p.get("y")?)?.clamp(-100.0, 100.0),
        ))
    };
    let (x1, y1) = point(out)?;
    let (mut x2, y2) = point(input)?;
    // PgR.A00, 0074..00b8 retries a loop with min(x1,1), max(x2,0).
    // A negative first control still runs backwards after that retry.
    if x1 < 0.0 {
        return None;
    }
    if x2 < 0.0 {
        // x'(u)/3 has Bernstein coefficients x1, x2-x1, 1-x2.
        // It dips below zero iff the negative middle coefficient exceeds
        // the geometric mean of the endpoints in magnitude.
        let (a, b) = (f64::from(x1), f64::from(x2));
        if (a - b).powi(2) > a * (1.0 - b) {
            x2 = 0.0;
        }
    }
    if t == 0.0 || t == 1.0 || (x1 == y1 && x2 == y2) {
        return Some(t);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let u = (lo + hi) * 0.5;
        let x = cubic(u, x1, x2);
        if x == t {
            return Some(cubic(u, y1, y2));
        }
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    Some(cubic((lo + hi) * 0.5, y1, y2))
}

/// Sample the parent time before applying the child start or stretch.
/// Pfj.A01 links consecutive keyframes and drops a trailing marker after
/// using its time. PjH.A04 normalizes the interval and Nq7.A0C interpolates.
pub(super) fn seconds(payload: &Value, frame: f32, composition_end: f32) -> Option<f32> {
    if let Some(value) = scalar(payload) {
        return Some(value);
    }
    let (a, b, t) = interval(payload, frame, composition_end)?;
    let start = scalar(a)?;
    Some(start + (scalar(b)? - start) * t)
}

// Android 2.26.43.72 PS3.A00 reads both rotation and scale before
// concatenating the layer matrix. PjH.A06 00ee..011e uses the same eased
// fraction for both PLf axes. Freeze the renderer and clip together.
pub(super) fn freeze(layers: &mut [rasterlottie::Layer], frame: f32, end: f32) {
    for layer in layers {
        let Some(transform) = layer.transform.as_mut() else {
            continue;
        };
        for (value, scale) in [
            (&mut transform.rotation, false),
            (&mut transform.skew, false),
            (&mut transform.skew_axis, false),
            (&mut transform.scale, true),
        ] {
            let Some(value) = value else { continue };
            if value.expression.is_some() {
                continue;
            }
            let Some(payload) = value.keyframes.as_ref() else {
                continue;
            };
            if !payload.get(0).is_some_and(Value::is_object) {
                continue;
            }
            let Some((a, b, t)) = interval(payload, frame, end) else {
                continue;
            };
            let mix = |a: f32, b: f32| {
                let n = a + (b - a) * t;
                (n.abs() <= 1_000_000.).then_some(n)
            };
            let component = |index: usize| mix(scalar(a.get(index)?)?, scalar(b.get(index)?)?);
            let sample = if scale {
                let (Some(x), Some(y)) = (component(0), component(1)) else {
                    continue;
                };
                serde_json::json!([x, y])
            } else {
                let (Some(a), Some(b)) = (scalar(a), scalar(b)) else {
                    continue;
                };
                let Some(angle) = mix(a, b) else { continue };
                serde_json::json!(angle)
            };
            value.keyframes = Some(sample);
            value.animated = Some(0);
        }
    }
}

pub(super) fn interval(payload: &Value, frame: f32, end: f32) -> Option<(&Value, &Value, f32)> {
    let (_, a, b, t) = segment(payload, frame, end, None)?;
    Some((a, b, t))
}

pub(super) fn segment(
    payload: &Value,
    frame: f32,
    composition_end: f32,
    axis: Option<usize>,
) -> Option<(&Value, &Value, &Value, f32)> {
    let keys = payload.as_array()?;
    let mut last = None;
    let mut selected = 0;
    for (i, key) in keys.iter().enumerate() {
        let time = scalar(key.get("t")?)?;
        if last.is_some_and(|old| old >= time) {
            return None;
        }
        last = Some(time);
        if i + 1 < keys.len() && key.get("s").is_none() {
            return None;
        }
        if time <= frame {
            selected = i;
        }
    }
    let key = keys.get(selected)?;
    // A final start-only marker supplies a previous segment's missing end.
    if selected > 0
        && selected + 1 == keys.len()
        && (key.get("s").is_none()
            || (key.get("e").is_none() && key.get("h").and_then(Value::as_i64) != Some(1)))
    {
        selected -= 1;
    }
    let key = keys.get(selected)?;
    let start = key.get("s")?;
    if key.get("h").and_then(Value::as_i64) == Some(1) {
        return Some((key, start, start, 0.));
    }
    let next = keys.get(selected + 1);
    let stop = key.get("e").or_else(|| next?.get("s"))?;
    let begin = scalar(key.get("t")?)?;
    let end = match next {
        Some(n) => scalar(n.get("t")?)?,
        None => composition_end,
    };
    if end <= begin {
        return None;
    }
    let fraction = ((frame - begin) / (end - begin)).clamp(0.0, 1.0);
    Some((key, start, stop, ease(key, fraction, axis)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn cubic_scale_and_held_rotation_use_the_selected_frame() {
        let mut layers:Vec<rasterlottie::Layer>=serde_json::from_value(json!([{"ty":3,"ks":{
          "s":{"a":1,"k":[{"t":0,"s":[100,100],"o":{"x":[0.5,0.5],"y":[0,0]},"i":{"x":[0.5,0.5],"y":[0,0]}},{"t":10,"s":[180,20]}]},
          "r":{"a":1,"k":[{"t":0,"s":[-35],"h":1},{"t":10,"s":[35]}]}
        }}])).unwrap();
        freeze(&mut layers, 5., 25.);
        let t = layers[0].transform.as_ref().unwrap();
        assert_eq!(
            t.scale.as_ref().unwrap().keyframes,
            Some(json!([110., 90.]))
        );
        assert_eq!(t.rotation.as_ref().unwrap().keyframes, Some(json!(-35.)));
    }
    #[test]
    fn links_holds_and_terminal_marker() {
        let keys = json!([{"t":0,"s":[0]},{"t":10,"s":[2],"h":1},{"t":15,"s":5,"e":7},{"t":20}]);
        for (frame, expected) in [
            (-1., 0.),
            (5., 1.),
            (10., 2.),
            (14., 2.),
            (15., 5.),
            (17.5, 6.),
            (20., 7.),
            (100., 7.),
        ] {
            assert_eq!(seconds(&keys, frame, 30.), Some(expected));
        }
        assert_eq!(
            seconds(&json!([{"t":1,"s":1},{"t":3,"s":3}]), 5., 6.),
            Some(3.)
        );
    }
    #[test]
    fn incoming_control_is_repaired_only_for_backwards_motion() {
        // At u=1/2, y=1/8. Pick the parent frame from x(1/2).
        for (outgoing, incoming, frame) in [
            (0.25, -0.125, 11.), // monotone despite negative control
            (0.5, -0.25, 14.),   // near the turning threshold
            (0.5, -0.3125, 20.), // just beyond the threshold
            (0.75, -1., 26.),    // loop repaired to x2=0
            (0.0, -0.01, 8.),
        ] {
            let keys = json!([{"t":0,"s":0,"e":8,"o":{"x":outgoing,"y":0},"i":{"x":incoming,"y":0}},{"t":64}]);
            assert_eq!(seconds(&keys, frame, 64.), Some(1.));
        }
        let invalid = json!({"o":{"x":-0.1,"y":0},"i":{"x":-1,"y":0}});
        assert_eq!(ease(&invalid, 0.5, None), None);
    }
    #[test]
    fn cubic_and_malformed_segments() {
        let k =
            json!([{"t":0,"s":[0],"e":[8],"o":{"x":[0.5],"y":[0]},"i":{"x":0.5,"y":0}},{"t":10}]);
        assert_eq!(seconds(&k, 5., 12.), Some(1.));
        for bad in [
            json!([]),
            json!([{"t":2,"s":1},{"t":2,"s":3}]),
            json!([{"t":1,"s":1},{"t":3}]),
            json!([{"s":2}]),
        ] {
            assert!(seconds(&bad, 2., 10.).is_none());
        }
    }
}
