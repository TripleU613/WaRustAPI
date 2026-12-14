//! Android 2.26.43.72 Q5Q repeater drawing, sampled at one local frame.
use super::{was_remap, was_tray::bounded};
use rasterlottie::Layer;
use serde_json::{Value, json};

pub(super) struct Frame {
    time: f32,
    end: f32,
}
impl Frame {
    pub(super) fn scalar(&self, p: Option<&Value>, default: f32) -> Option<f32> {
        let Some(p) = p else { return Some(default) };
        if p.get("x").is_some() {
            return None;
        }
        was_remap::seconds(p.get("k")?, self.time, self.end)
    }
    pub(super) fn position(&self, p: Option<&Value>) -> Option<[f32; 2]> {
        let Some(p) = p else { return Some([0.; 2]) };
        let mut position: rasterlottie::PositionValue = serde_json::from_value(p.clone()).ok()?;
        super::was_motion::resolve(&mut position, self.time, self.end)?;
        let rasterlottie::PositionValue::Combined(v) = position else {
            return None;
        };
        if v.expression.is_some() {
            return None;
        }
        let k = v.keyframes?;
        Some([k.get(0)?.as_f64()? as f32, k.get(1)?.as_f64()? as f32])
    }
    pub(super) fn pair(&self, p: Option<&Value>, default: f32) -> Option<[f32; 2]> {
        let Some(p) = p else {
            return Some([default; 2]);
        };
        if p.get("x").is_some() {
            return None;
        }
        let k = p.get("k")?;
        let (a, b, t) = if k.get(0)?.is_object() {
            if k.as_array()?
                .iter()
                .any(|key| key.get("to").is_some() || key.get("ti").is_some())
            {
                return None;
            }
            was_remap::interval(k, self.time, self.end)?
        } else {
            (k, k, 0.)
        };
        let axis = |i: usize| -> Option<f32> {
            let start = a.get(i)?.as_f64()? as f32;
            Some(start + (b.get(i)?.as_f64()? as f32 - start) * t)
        };
        Some([axis(0)?, axis(1)?])
    }

    fn repeat(&self, items: &mut Vec<Value>, rp: &Value, left: &mut usize) -> Option<()> {
        // Q5Q.A7p removes all preceding siblings, then restores their order.
        let prefix = Value::Array(std::mem::take(items));
        if rp["hd"] == true {
            return Some(());
        }
        let count = self.scalar(Some(rp.get("c")?), 0.)?;
        if !(0.0..=64.).contains(&count) {
            return None;
        }
        let offset = self.scalar(rp.get("o"), 0.)?;
        let tr = rp.get("tr")?.as_object()?;
        let [x, y] = self.position(tr.get("p"))?;
        let [sx, sy] = self.pair(tr.get("s"), 100.)?;
        let anchor = self.pair(tr.get("a"), 0.)?;
        let rotation = self.scalar(tr.get("r"), 0.)?;
        let start = self.scalar(tr.get("so"), 100.)?;
        let end = self.scalar(tr.get("eo"), 100.)?;
        // Charge the whole prefix before cloning, including nested copies,
        // long strings and the two generated transforms. Local limits only.
        let mut remaining = 32768;
        if !bounded(&prefix, 28, &mut remaining) {
            return None;
        }
        let cost = 32768 - remaining + 80 + serde_json::to_vec(&prefix).ok()?.len() / 16;
        *left = left.checked_sub(cost.checked_mul(count as usize)?)?;
        // Q5Q.AOg 003c..0084 draws down to zero. Lottie groups paint
        // in reverse array order. Offset affects geometry only.
        for i in 0..count as usize {
            let n = i as f32 + offset;
            let opacity = start + (end - start) * (i as f32 / count);
            // PS3.A01 translates, raises each scale axis to n, then rotates
            // about the anchor. Two transforms preserve that matrix order.
            let scale = |v: f32| 100. * (f64::from(v / 100.)).powf(f64::from(n));
            let values = [
                scale(sx),
                scale(sy),
                f64::from(x * n),
                f64::from(y * n),
                f64::from(rotation * n),
                f64::from(opacity),
            ];
            if !values.iter().all(|v| v.abs() <= 1_000_000.) {
                return None;
            }
            let mut inner = prefix.clone();
            inner
                .as_array_mut()?
                .push(json!({"ty":"tr","p":{"k":anchor},"a":{"k":anchor},"r":{"k":rotation*n}}));
            items.push(json!({"ty":"gr","it":[{"ty":"gr","it":inner},{"ty":"tr",
            "p":{"k":[x*n,y*n]},"s":{"k":[values[0],values[1]]},"o":{"k":opacity}}]}));
        }
        Some(())
    }
    fn walk(&self, items: &mut Vec<Value>, left: &mut usize) -> Option<()> {
        for mut item in std::mem::take(items) {
            if item["ty"] == "sr" {
                if item["hd"] == true {
                    continue;
                }
                item = super::was_star::path(self, &item, left)?;
            }
            if item["ty"] == "rp" {
                self.repeat(items, &item, left)?;
                continue;
            }
            if let Some(children) = item.get_mut("it") {
                self.walk(children.as_array_mut()?, left)?;
            }
            items.push(item);
        }
        Some(())
    }
}

fn contains(items: &[rasterlottie::ShapeItem]) -> bool {
    items
        .iter()
        .any(|s| matches!(s.item_type.as_str(), "rp" | "sr") || contains(&s.items))
}

pub(super) fn expand(
    layer: &mut Layer,
    raw: &Value,
    time: f32,
    end: f32,
    left: &mut usize,
) -> Option<()> {
    if !contains(&layer.shapes) {
        return Some(());
    }
    let mut shapes = raw.get("shapes")?.clone();
    Frame { time, end }.walk(shapes.as_array_mut()?, left)?;
    if !bounded(&shapes, 32, &mut 32768) {
        return None;
    }
    layer.shapes = serde_json::from_value(shapes).ok()?;
    (!contains(&layer.shapes)).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_tip_and_polygon_handle() {
        let frame = Frame { time: 7., end: 30. };
        let mut src =
            json!({"sy":1,"pt":{"k":4.5},"or":{"k":20},"ir":{"k":10},"os":{"k":50},"r":{"k":90}});
        let shape = super::super::was_star::path(&frame, &src, &mut 1024).unwrap();
        let k = &shape["ks"]["k"];
        assert_eq!(k["v"].as_array().unwrap().len(), 10);
        let pair = |v: &Value| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()];
        let [x, y] = pair(&k["v"][0]);
        assert!((x.hypot(y) - 15.).abs() < 0.001);
        assert!((y.atan2(x).to_degrees() - 20.).abs() < 0.001);
        let [x, y] = pair(&k["o"][0]);
        assert!((x.hypot(y) - 2.39145).abs() < 0.001);
        src["sy"] = 2.into();
        let poly = super::super::was_star::path(&frame, &src, &mut 1024).unwrap();
        assert_eq!(poly["ks"]["k"]["v"].as_array().unwrap().len(), 4);
        assert_eq!(pair(&poly["ks"]["k"]["o"][0]), [0., 2.5]);
    }
}
