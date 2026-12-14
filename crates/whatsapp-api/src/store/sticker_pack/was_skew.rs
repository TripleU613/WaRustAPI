//! Lower Android 2.26.43.72 PS3.A00 skew to ordinary layer transforms.
use rasterlottie::{AnimatedValue, Layer};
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
pub(super) fn expand(layers: &mut Vec<Layer>) -> Option<()> {
    let mut next = layers
        .iter()
        .filter_map(|l| l.index)
        .max()
        .unwrap_or(0)
        .max(0);
    let mut parents = Vec::new();
    for layer in layers.iter_mut() {
        let Some(t) = layer.transform.as_mut() else {
            continue;
        };
        let Some(skew) = t.skew.take() else { continue };
        let angle = degrees(Some(&skew))?;
        let axis = t.skew_axis.take();
        if angle == 0. {
            continue;
        }
        let k = angle.to_radians().tan();
        // Keep generated scale percentages inside the tray input budget.
        let stretch = (k.hypot(2.) + k.abs()) * 0.5;
        if stretch > 10_000. {
            return None;
        }
        let theta = 90. - degrees(axis.as_ref())?;
        let sum = k.atan2(2.).to_degrees();
        let difference = 90.0_f64.copysign(k);
        let outer = degrees(t.rotation.as_ref())? + theta + (sum + difference) * 0.5;
        let inner = (sum - difference) * 0.5 - theta;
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
