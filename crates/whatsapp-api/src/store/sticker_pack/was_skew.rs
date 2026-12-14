//! Lower Android 2.26.43.72 PS3.A00 skew to ordinary layer transforms.
use rasterlottie::{AnimatedValue, Layer, ShapeItem};
use serde_json::json;

fn degrees(property: Option<&AnimatedValue>) -> Option<f64> {
    let Some(property) = property else {
        return Some(0.);
    };
    if property.expression.is_some() || property.animated == Some(1) {
        return None;
    }
    let value = property.keyframes.as_ref()?;
    value.as_f64().or_else(|| value.get(0)?.as_f64())
}

// PS3.A00 00ac..0196 inserts R(theta) * shear_y(tan(sk)) * R(-theta)
// after rotation and before scale. For shear_y(k) = R(u) D R(v),
// u+v=atan2(k,2), u-v=sign(k)*90 degrees and det(D)=1.
// A null parent carries position, outer rotation and the diagonal D.
// The original layer retains anchor, scale, opacity and its original index.
pub(super) fn expand(layers: &mut Vec<Layer>, frame: f32, end: f32) -> Option<()> {
    let mut next = layers
        .iter()
        .filter_map(|l| l.index)
        .max()
        .unwrap_or(0)
        .max(0);
    let mut parents = Vec::new();
    for layer in layers.iter_mut() {
        groups(&mut layer.shapes, frame, end)?;
        let Some(t) = layer.transform.as_mut() else {
            continue;
        };
        let Some(skew) = t.skew.take() else { continue };
        let angle = degrees(Some(&skew))?;
        let axis = t.skew_axis.take();
        if angle == 0. {
            continue;
        }
        let (outer, inner, stretch) = factor(
            angle,
            degrees(axis.as_ref())?,
            degrees(t.rotation.as_ref())?,
        )?;
        next = next.checked_add(1)?;
        let mut parent: Layer = serde_json::from_value(json!({
            "ty":3,"ind":next,"ks":{"r":{"a":0,"k":outer},
            "s":{"a":0,"k":[100.*stretch,100./stretch]}}
        }))
        .ok()?;
        parent.parent = layer.parent.replace(next);
        parent.transform.as_mut()?.position = t.position.take();
        t.rotation = Some(serde_json::from_value(json!({"a":0,"k":inner})).ok()?);
        parents.push(parent);
    }
    layers.extend(parents);
    Some(())
}

fn factor(angle: f64, axis: f64, rotation: f64) -> Option<(f64, f64, f64)> {
    let k = angle.to_radians().tan();
    // Keep generated scale percentages inside the tray input budget.
    let stretch = (k.hypot(2.) + k.abs()) * 0.5;
    if stretch > 10_000. {
        return None;
    }
    let theta = 90. - axis;
    let sum = k.atan2(2.).to_degrees();
    let difference = 90.0_f64.copysign(k);
    let outer = rotation + theta + (sum + difference) * 0.5;
    let inner = (sum - difference) * 0.5 - theta;
    Some((outer, inner, stretch))
}

// Android 2.26.43.72 Q5U.AOg 001a..0028 concatenates PS3.A00 on
// the group's matrix. Keep the outer transform inside the same group
// so the change cannot reach siblings or reorder their paints.
fn groups(items: &mut Vec<ShapeItem>, frame: f32, end: f32) -> Option<()> {
    for child in items.iter_mut().filter(|item| item.item_type == "gr") {
        groups(&mut child.items, frame, end)?;
    }
    if !items
        .iter()
        .any(|t| t.item_type == "tr" && t.skew.is_some())
    {
        return Some(());
    }
    let mut transforms = items.iter_mut().filter(|item| item.item_type == "tr");
    let Some(t) = transforms.next() else {
        return Some(());
    };
    if transforms.next().is_some() {
        return None;
    }
    let Some(skew) = t.skew.take() else {
        return Some(());
    };
    let sample = |v: Option<&AnimatedValue>| -> Option<f64> {
        let Some(v) = v else { return Some(0.) };
        if v.expression.is_some() {
            return None;
        }
        let n = super::was_remap::seconds(v.keyframes.as_ref()?, frame, end)?;
        (n.abs() <= 1_000_000.).then_some(f64::from(n))
    };
    let angle = sample(Some(&skew))?;
    let axis = t.skew_axis.take();
    if angle == 0. {
        return Some(());
    }
    let rotation = t.transform_rotation();
    if rotation.is_none() && t.extra.contains_key("r") {
        return None;
    }
    let (outer, inner, stretch) =
        factor(angle, sample(axis.as_ref())?, sample(rotation.as_ref())?)?;
    let mut tr: ShapeItem = serde_json::from_value(
        json!({"ty":"tr","r":{"a":0,"k":outer},"s":{"a":0,"k":[100.*stretch,100./stretch]}}),
    )
    .ok()?;
    tr.position = t.position.take();
    t.extra.insert("r".to_owned(), json!({"a":0,"k":inner}));
    let mut group: ShapeItem = serde_json::from_value(json!({"ty":"gr","it":[]})).ok()?;
    group.items = std::mem::take(items);
    items.extend([group, tr]);
    Some(())
}
