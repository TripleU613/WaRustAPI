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
fn ease(key: &Value, t: f32) -> Option<f32> {
    let (Some(out), Some(input)) = (key.get("o"), key.get("i")) else {
        return Some(t);
    };
    let point = |p: &Value| {
        Some((
            scalar(p.get("x")?)?.clamp(-1.0, 1.0),
            scalar(p.get("y")?)?.clamp(-100.0, 100.0),
        ))
    };
    let (x1, y1) = point(out)?;
    let (x2, y2) = point(input)?;
    if x1 < 0.0 || x2 < 0.0 {
        return None;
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
    let start = scalar(key.get("s")?)?;
    if key.get("h").and_then(Value::as_i64) == Some(1) {
        return Some(start);
    }
    let next = keys.get(selected + 1);
    let stop = scalar(key.get("e").or_else(|| next?.get("s"))?)?;
    let begin = scalar(key.get("t")?)?;
    let end = match next {
        Some(n) => scalar(n.get("t")?)?,
        None => composition_end,
    };
    if end <= begin {
        return None;
    }
    let fraction = ((frame - begin) / (end - begin)).clamp(0.0, 1.0);
    Some(start + (stop - start) * ease(key, fraction)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
