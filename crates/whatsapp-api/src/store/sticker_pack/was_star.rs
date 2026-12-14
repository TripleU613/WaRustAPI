//! Android 2.26.43.72 P47 shape keys and Q5T.Ay0 path construction.
use super::was_repeat::Frame;
use serde_json::{Value, json};
use std::f32::consts::{PI, TAU};

pub(super) fn path(frame: &Frame, item: &Value, left: &mut usize) -> Option<Value> {
    let star = match item.get("sy")?.as_u64()? {
        1 => true,
        2 => false,
        _ => return None,
    };
    let scalar = |key: &str| frame.scalar(item.get(key), 0.);
    let points = scalar("pt")?;
    let outer = scalar("or")?;
    let inner = if star { scalar("ir")? } else { outer };
    let [x, y] = frame.pair(item.get("p"), 0.)?;
    let start = (scalar("r")? - 90.).to_radians();
    let outer_round = scalar("os")? / 100.;
    let inner_round = scalar("is")? / 100.;
    // Bound both individual paths and the total expansion before allocating.
    if !(2.0..=256.).contains(&points) || (!star && points < 3.) || outer <= 0. || inner <= 0. {
        return None;
    }
    let count = if star {
        points.ceil() as usize * 2
    } else {
        points.floor() as usize
    };
    *left = left.checked_sub(16 + count * 10)?;
    let mut vertices = Vec::with_capacity(count);
    let mut incoming = Vec::with_capacity(count);
    let mut outgoing = Vec::with_capacity(count);
    // 0208..023e reverses only the star step. Fractional points shift
    // the first tip toward the adjacent inner vertex.
    let direction = if item["d"] == 3 { -1. } else { 1. };
    let step = if star {
        direction * PI / points
    } else {
        TAU / count as f32
    };
    let fraction = if star { points.fract() } else { 0. };
    for i in 0..count {
        let partial = i == 0 && fraction != 0.;
        let angle = start + step * if partial { 1. - fraction } else { i as f32 };
        let (sin, cos) = angle.sin_cos();
        // Q5T.Ay0 0174 and 0414 use fixed handle coefficients, independent
        // of the number of sides. 0430..047a shortens the closing handles.
        let (radius, handle) = if !star {
            (outer, outer * outer_round * 0.25)
        } else if i % 2 == 1 {
            (inner, inner * inner_round * 0.47829)
        } else if partial {
            (
                inner + (outer - inner) * fraction,
                outer * outer_round * 0.47829 * fraction,
            )
        } else {
            (outer, outer * outer_round * 0.47829)
        };
        vertices.push([x + radius * cos, y + radius * sin]);
        incoming.push([sin * handle, -cos * handle]);
        outgoing.push([-sin * handle, cos * handle]);
    }
    Some(json!({"ty":"sh","ks":{"a":0,"k":{"c":true,"v":vertices,"i":incoming,"o":outgoing}}}))
}
