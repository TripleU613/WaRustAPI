//! Gradient stop alignment for Android 2.26.43.72.
use super::was_paint::channel;
use serde_json::Value;

#[derive(Clone, Copy)]
struct Stop {
    at: f32,
    rgb: [f32; 3],
    alpha: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Stop {
    fn blend(self, b: Self, t: f32) -> Self {
        Self {
            at: mix(self.at, b.at, t),
            rgb: std::array::from_fn(|i| channel(self.rgb[i], b.rgb[i], t)),
            alpha: (mix(self.alpha, b.alpha, t) * 255.).round() / 255.,
        }
    }
}

// PLe.A00 looks up exact positions, extends endpoints and samples
// missing colors with PfA.A02 in linear light.
fn at(stops: &[Stop], x: f32) -> Stop {
    let i = stops.partition_point(|s| s.at < x);
    let mut result = if i == stops.len() {
        stops[i - 1]
    } else if i == 0 || stops[i].at == x {
        stops[i]
    } else {
        let (a, b) = (stops[i - 1], stops[i]);
        a.blend(b, (x - a.at) / (b.at - a.at))
    };
    result.at = x;
    result
}

fn union(a: &[Stop], b: &[Stop]) -> Vec<f32> {
    let mut xs: Vec<_> = a.iter().chain(b).map(|s| s.at).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    xs
}

fn parse(value: &Value, n: usize) -> Option<Vec<Stop>> {
    let raw = value.as_array()?;
    let split = n.checked_mul(4)?;
    if n == 0 || split > raw.len() || !(raw.len() - split).is_multiple_of(2) {
        return None;
    }
    let number = |i: usize| raw[i].as_f64().map(|x| x as f32);
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).trunc() / 255.;
    let mut colors = Vec::<Stop>::with_capacity(n);
    for i in (0..split).step_by(4) {
        let mut pos = number(i)?;
        // Q5v.CQu 015a..017c adds 0.01 to a non-increasing offset.
        if let Some(prev) = colors.last()
            && prev.at >= pos
        {
            pos += 0.01;
            if prev.at >= pos {
                return None;
            }
        }
        colors.push(Stop {
            at: pos,
            rgb: [
                byte(number(i + 1)?),
                byte(number(i + 2)?),
                byte(number(i + 3)?),
            ],
            alpha: 1.,
        });
    }
    if raw.len() == split {
        return Some(colors);
    }
    let mut opacity = Vec::<Stop>::new();
    for i in (split..raw.len()).step_by(2) {
        let pos = number(i)?;
        if opacity.last().is_some_and(|s| s.at >= pos) {
            return None;
        }
        opacity.push(Stop {
            at: pos,
            rgb: [0.; 3],
            alpha: number(i + 1)?.clamp(0., 1.),
        });
    }
    // Q5v.CQu 020c..039e combines the two position lists. For an
    // opacity-only position reconstruct RGB before temporal interpolation.
    let mut merged = Vec::new();
    for x in union(&colors, &opacity) {
        let mut stop = at(&colors, x);
        let i = opacity.partition_point(|s| s.at < x);
        let alpha = if i == 0 {
            opacity[0].alpha
        } else if i == opacity.len() {
            opacity[i - 1].alpha
        } else if opacity[i].at == x {
            opacity[i].alpha
        } else {
            let (a, b) = (opacity[i - 1], opacity[i]);
            mix(a.alpha, b.alpha, (x - a.at) / (b.at - a.at))
        };
        stop.alpha = byte(alpha);
        merged.push(stop);
    }
    Some(merged)
}

pub(super) fn sample(a: &Value, b: &Value, n: usize, t: f32) -> Option<(usize, Vec<f32>)> {
    let a = parse(a, n)?;
    let b = parse(b, n)?;
    // Pm4.A00 005a..00ba resamples only unequal counts. Equal counts
    // preserve moving stops and interpolate their positions by index.
    let stops: Vec<_> = if a.len() == b.len() {
        a.iter().zip(&b).map(|(x, y)| x.blend(*y, t)).collect()
    } else {
        union(&a, &b)
            .into_iter()
            .map(|x| at(&a, x).blend(at(&b, x), t))
            .collect()
    };
    let mut values = Vec::with_capacity(6 * stops.len());
    for stop in &stops {
        values.push(stop.at);
        values.extend(stop.rgb);
    }
    if stops.iter().any(|s| s.alpha != 1.) {
        for stop in &stops {
            values.extend([stop.at, stop.alpha]);
        }
    }
    Some((stops.len(), values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unequal_counts_merge_positions_and_reconstruct_missing_rgb() {
        let a = json!([0, 0, 0, 0, 1, 1, 1, 1]);
        let b = json!([0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0.5, 0, 1, 1]);
        let (n, values) = sample(&a, &b, 2, 0.5).unwrap();
        assert_eq!(n, 3);
        assert_eq!(values[4], 0.5);
        assert_eq!(values[5..8], [188. / 255.; 3]);
        assert_eq!(values[14..16], [0.5, 128. / 255.]);
    }

    #[test]
    fn moving_stops_keep_index_and_uneven_pairs_are_rejected() {
        let a = json!([0, 1, 0, 0, 1, 0, 1, 0, 0, 1, 0.25, 0, 1, 1]);
        let b = json!([0, 1, 0, 0, 1, 0, 1, 0, 0, 1, 0.75, 0, 1, 1]);
        let (n, values) = sample(&a, &b, 2, 0.5).unwrap();
        assert_eq!(n, 3);
        assert_eq!(values[4], 0.5);
        assert_eq!(values[14..16], [0.5, 0.]);
        assert!(sample(&a, &json!([0, 1, 0, 0, 1, 0, 1, 0, 0.5]), 2, 0.5).is_none());
        assert!(sample(&a, &b, usize::MAX, 0.).is_none());
    }
}
