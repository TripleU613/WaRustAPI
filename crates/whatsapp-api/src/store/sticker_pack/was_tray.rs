//! Android 2.26.43.72 ABT.A02 -> A06 -> A00, local vector tray rendering.
use super::PickerTray;
use image::{
    ImageFormat, RgbaImage,
    imageops::{FilterType, resize},
};
use rasterlottie::{Animation, RenderConfig, Renderer};
use serde_json::Value;
use std::io::Cursor;

impl PickerTray {
    /// Try rendering a trusted local WAS vector animation into a 64x64 PNG.
    /// Call outside the store transaction. Returns true only on conversion.
    /// Unsupported input remains available to the host, without asset I/O.
    pub fn render_animation(&mut self) -> bool {
        let Self::Animation(animation) = self else {
            return false;
        };
        let Some(png) = render(&animation.animation_json) else {
            return false;
        };
        *self = Self::Generated(png);
        true
    }
}

// Local workload limits, independent of Android. Reject repeaters, external
// resources and precompositions rather than expanding an unbounded graph.
fn bounded(value: &Value, depth: u8, remaining: &mut usize) -> bool {
    if depth == 0 || *remaining == 0 {
        return false;
    }
    *remaining -= 1;
    match value {
        Value::Object(obj) => {
            !matches!(obj.get("ty").and_then(Value::as_str), Some("rp" | "sr"))
                && !obj.contains_key("refId")
                && !obj.contains_key("ef")
                && obj
                    .values()
                    .all(|child| bounded(child, depth - 1, remaining))
        }
        Value::Array(items) => items
            .iter()
            .all(|child| bounded(child, depth - 1, remaining)),
        Value::Number(n) => n.as_f64().is_some_and(|v| v.abs() <= 1_000_000.0),
        _ => true,
    }
}

fn render(json: &str) -> Option<Vec<u8>> {
    if json.len() > 512 * 1024 {
        return None;
    }
    let value: Value = serde_json::from_str(json).ok()?;
    let mut budget = 32768;
    if !bounded(&value, 32, &mut budget) {
        return None;
    }
    let animation: Animation = serde_json::from_value(value).ok()?;
    if !(1..=512).contains(&animation.width)
        || !(1..=512).contains(&animation.height)
        || animation.layers.is_empty()
        || animation.layers.len() > 128
        || !animation.assets.is_empty()
        || animation.frame_rate <= 0.0
        || animation.out_point <= animation.in_point
    {
        return None;
    }
    // Reject ambiguous and cyclic parent chains before renderer preparation.
    let mut indices = std::collections::HashMap::new();
    for layer in &animation.layers {
        if !matches!(layer.layer_type.0, 1 | 3 | 4) {
            return None;
        }
        if let Some(index) = layer.index
            && indices.insert(index, layer.parent).is_some()
        {
            return None;
        }
    }
    for layer in &animation.layers {
        let mut parent = layer.parent;
        for _ in 0..32 {
            let Some(index) = parent else { break };
            parent = *indices.get(&index)?;
        }
        if parent.is_some() {
            return None;
        }
    }
    // Nj9.A0N initializes a fresh drawable before any playback. Infer the
    // initial visible frame from its composition in-point. ABT.A00 uses
    // independent scale factors, with a transparent background.
    let frame = Renderer::default()
        .render_frame(&animation, animation.in_point, RenderConfig::default())
        .ok()?;
    let image = RgbaImage::from_raw(frame.width, frame.height, frame.pixels)?;
    let mut png = Cursor::new(Vec::new());
    resize(&image, 64, 64, FilterType::Triangle)
        .write_to(&mut png, ImageFormat::Png)
        .ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sticker_pack::PackAnimation;
    const VECTOR: &str = r#"{"v":"5.7.6","w":128,"h":64,"fr":30,"ip":7,"op":30,"layers":[{"ty":4,"ind":1,"ip":7,"op":8,"ks":{"o":{"a":0,"k":100},"p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},"shapes":[{"ty":"rc","p":{"a":0,"k":[64,32]},"s":{"a":0,"k":[64,32]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1}]}]}"#;
    fn tray(json: &str) -> PickerTray {
        PickerTray::Animation(PackAnimation {
            animation_json: json.into(),
            metadata: None,
            overridden: false,
        })
    }
    #[test]
    fn first_visible_frame_on_transparent_non_square_canvas() {
        let mut value = tray(VECTOR);
        assert!(value.render_animation());
        assert!(!value.render_animation());
        let PickerTray::Generated(png) = value else {
            panic!()
        };
        let image = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(image.dimensions(), (64, 64));
        assert_eq!(image.get_pixel(32, 32).0, [255, 0, 0, 255]);
        for (x, y) in [(3, 32), (32, 3), (60, 32), (32, 60)] {
            assert_eq!(image.get_pixel(x, y).0[3], 0);
        }
    }
    #[test]
    fn unsupported_media_stays_available() {
        for json in [
            "{".to_owned(),
            VECTOR.replace("128", "513"),
            VECTOR.replace("\"ind\":1", "\"ind\":1,\"parent\":1"),
            VECTOR.replace("\"rc\"", "\"rp\""),
            VECTOR.replace("\"ind\":1", "\"refId\":\"external\""),
        ] {
            let mut value = tray(&json);
            assert!(!value.render_animation());
            assert!(matches!(value,PickerTray::Animation(a) if a.animation_json==json));
        }
    }
    #[test]
    fn encrypted_was_to_png_after_transaction_closes() {
        use super::super::{InstalledSticker, PackInstallation, PickerRequest, PickerVisibility};
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        };
        use std::{io::Write, sync::Arc};
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "animation/animation.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(VECTOR.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let pack = PackInstallation::prepare(
            "local".into(),
            vec![InstalledSticker {
                mime_type: Some("application/was".into()),
                ..Default::default()
            }],
            [bytes.as_slice()],
            None,
            |_| None,
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("fixture.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([39; 32]))),
            create: true,
        })
        .unwrap();
        assert!(store.write(|tx| pack.save(tx, None)).unwrap());
        let req = PickerRequest {
            id: "local",
            third_party: false,
            a0x: false,
            visibility: PickerVisibility {
                pack_flag: 0,
                pack_type: "first_party",
                bsy: None,
            },
            tray_target: true,
            was_limit_bytes: 1 << 20,
        };
        let mut snapshot = store.read(|tx| req.read(tx, &Default::default())).unwrap();
        drop(store);
        assert!(snapshot.tray.render_animation());
        assert!(
            matches!(snapshot.tray,PickerTray::Generated(png) if Some(&png)==render(VECTOR).as_ref())
        );
    }
}
