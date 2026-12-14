//! Android 2.26.43.72 ABT.A02 -> A06 -> A00, local vector tray rendering.
use super::{
    PickerTray,
    was_clip::{Basis, intersect},
};
use image::{
    ImageFormat, RgbaImage,
    imageops::{FilterType, resize},
};
use rasterlottie::{Animation, Layer, RenderConfig, Renderer};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, io::Cursor};

impl PickerTray {
    /// Prepare trusted local vector artwork for repeated seeking outside a store transaction.
    pub fn playback(&self) -> Option<TrayPlayback> {
        let Self::Animation(source) = self else {
            return None;
        };
        TrayPlayback::parse(&source.animation_json)
    }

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

// Local workload limits, independent of Android. Reject external
// resources and effects. Layer references are checked after typed parsing.
pub(super) fn bounded(value: &Value, depth: u8, remaining: &mut usize) -> bool {
    if depth == 0 || *remaining == 0 {
        return false;
    }
    *remaining -= 1;
    match value {
        Value::Object(obj) => {
            !obj.contains_key("ef")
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

// Android 2.26.43.72 Nj9.A00 creates the root. NqO.<init> 0136..0150
// resolves each precomposition through PRg.A0B, then 01bc..01d8 resolves
// parent indices within the current composition, not across assets.
fn validate_composition(animation: &Animation) -> Option<()> {
    let mut assets = HashMap::new();
    let mut total = animation.layers.len();
    for asset in &animation.assets {
        total = total.checked_add(asset.layers.len())?;
        if asset.id.is_empty()
            || asset.path.is_some()
            || asset.base_path.is_some()
            || asset.embedded.unwrap_or_default() != 0
            || asset.layers.is_empty()
            || asset.width.is_some_and(|w| w > 512)
            || asset.height.is_some_and(|h| h > 512)
            || assets
                .insert(asset.id.as_str(), asset.layers.as_slice())
                .is_some()
        {
            return None;
        }
    }
    if total > 128 {
        return None;
    }
    for layers in std::iter::once(animation.layers.as_slice()).chain(assets.values().copied()) {
        let mut indices = HashMap::new();
        for layer in layers {
            match (layer.layer_type.0, layer.ref_id.as_deref()) {
                (0, Some(id)) if assets.contains_key(id) => {}
                (1 | 3 | 4, None) => {}
                _ => return None,
            }
            if let Some(index) = layer.index
                && indices.insert(index, layer.parent).is_some()
            {
                return None;
            }
        }
        for layer in layers {
            let mut parent = layer.parent;
            for _ in 0..32 {
                let Some(index) = parent else { break };
                parent = *indices.get(&index)?;
            }
            if parent.is_some() {
                return None;
            }
        }
    }
    // Charge repeated references each time. Never recurse past eight child
    // levels, even for disconnected or cyclic graphs.
    fn charge(
        layers: &[Layer],
        assets: &HashMap<&str, &[Layer]>,
        depth: u8,
        left: &mut usize,
    ) -> Option<()> {
        *left = left.checked_sub(layers.len())?;
        for layer in layers {
            if let Some(id) = layer.ref_id.as_deref() {
                charge(assets.get(id)?, assets, depth.checked_sub(1)?, left)?;
            }
        }
        Some(())
    }
    for layers in std::iter::once(animation.layers.as_slice()).chain(assets.values().copied()) {
        let mut left = 128;
        charge(layers, &assets, 8, &mut left)?;
    }
    Some(())
}

// NqO.A0A 0052..0094 subtracts the offset from normalized progress
// BEFORE dividing by stretch. rasterlottie 0.3 instead computes frame/sr-st.
// For this single thumbnail, specialize each child to the selected instant.
// Two references to the same asset can require different child times.
type Instance<'a> = (&'a str, u32, Option<[u64; 4]>);
struct TrayClock<'a> {
    origin: f32,
    rate: f32,
    span: f32,
    source: HashMap<&'a str, (&'a rasterlottie::Asset, &'a Value)>,
    output: Vec<rasterlottie::Asset>,
    repeat_budget: usize,
    instances: HashMap<Instance<'a>, String>,
}
impl TrayClock<'_> {
    fn children(
        &mut self,
        layers: &mut Vec<Layer>,
        frame: f32,
        raw: &Value,
        parent: Option<Basis>,
    ) -> Option<()> {
        for (i, layer) in layers.iter_mut().enumerate() {
            super::was_repeat::expand(
                layer,
                raw.get(i)?,
                frame,
                self.origin + self.span,
                &mut self.repeat_budget,
            )?;
        }
        for layer in layers.iter_mut() {
            super::was_paint::freeze(&mut layer.shapes, frame, self.origin + self.span)?;
        }
        super::was_motion::freeze(layers, raw, frame, self.origin, self.span)?;
        super::was_remap::freeze(layers, frame, self.origin + self.span);
        super::was_skew::expand(layers, frame, self.origin + self.span)?;
        let bases: Vec<_> = layers
            .iter()
            .map(|layer| parent.and_then(|p| p.resolve(layers, layer)))
            .collect();
        for (i, (layer, basis)) in layers.iter_mut().zip(bases).enumerate() {
            let Some(reference) = layer.ref_id.as_deref() else {
                continue;
            };
            let (asset, child_raw) = *self.source.get(reference)?;
            intersect(layer, raw.get(i)?, basis)?;
            let stretch = if layer.stretch == 0.0 || layer.name == "__container" {
                1.0
            } else {
                layer.stretch
            };
            let offset = if let Some(remap) = layer.time_remap.take() {
                // 0012..0048 uses seconds and skips st. 0x3c23d70a is
                // 0.01f, compensating for Android's shortened out-point.
                if remap.expression.is_some() {
                    return None;
                }
                let key = remap.keyframes?;
                let seconds = super::was_remap::seconds(&key, frame, self.origin + self.span)?;
                (seconds * self.rate - self.origin) / (self.span + 0.01) * self.span
            } else {
                frame - self.origin - layer.start_time
            };
            let child = self.origin + offset / stretch;
            if !child.is_finite() || child.abs() > 1_000_000.0 {
                return None;
            }
            layer.stretch = 1.0;
            layer.start_time = frame - child;
            // Use the frame that survives f32 subtraction in the backend.
            let actual = frame - layer.start_time;
            let key = (asset.id.as_str(), actual.to_bits(), basis.map(Basis::bits));
            let id = if let Some(id) = self.instances.get(&key) {
                id.clone()
            } else {
                let mut instance = asset.clone();
                self.children(&mut instance.layers, actual, child_raw, basis)?;
                let id = format!("tray-{}", self.output.len());
                instance.id.clone_from(&id);
                self.output.push(instance);
                self.instances.insert(key, id.clone());
                id
            };
            layer.ref_id = Some(id);
        }
        Some(())
    }
}

// Call only after validating depth, cycles and total expanded layer count.
fn select_frame(animation: &mut Animation, raw: &Value, frame: f32) -> Option<()> {
    let mut clock = TrayClock {
        origin: animation.in_point,
        rate: animation.frame_rate,
        span: (animation.out_point - 0.01) - animation.in_point,
        source: animation
            .assets
            .iter()
            .enumerate()
            .map(|(i, a)| (a.id.as_str(), (a, &raw["assets"][i]["layers"])))
            .collect(),
        output: Vec::new(),
        repeat_budget: 32768,
        instances: HashMap::new(),
    };
    if clock.span <= 0.0 {
        return None;
    }
    clock.children(
        &mut animation.layers,
        frame,
        &raw["layers"],
        Some(Basis::IDENTITY),
    )?;
    animation.assets = clock.output;
    Some(())
}

fn render(json: &str) -> Option<Vec<u8>> {
    TrayPlayback::parse(json)?.png_at(0.0)
}

/// Parsed local WAS composition. Each sample starts from the original layer graph.
pub struct TrayPlayback {
    animation: Animation,
    raw: Value,
    span: f32,
}

impl std::fmt::Debug for TrayPlayback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayPlayback")
            .field("duration_ms", &self.duration_ms())
            .finish_non_exhaustive()
    }
}

impl TrayPlayback {
    fn parse(json: &str) -> Option<Self> {
        if json.len() > 512 * 1024 {
            return None;
        }
        let mut value: Value = serde_json::from_str(json).ok()?;
        let mut budget = 32768;
        if !bounded(&value, 32, &mut budget) {
            return None;
        }
        super::was_motion::normalize(&mut value);
        let animation = Animation::deserialize(&value).ok()?;
        if !(1..=512).contains(&animation.width)
            || !(1..=512).contains(&animation.height)
            || animation.layers.is_empty()
            || animation.assets.len() > 64
            || animation.frame_rate <= 0.0
            || animation.out_point <= animation.in_point
        {
            return None;
        }
        validate_composition(&animation)?;
        let span = (animation.out_point - 0.01) - animation.in_point;
        if !span.is_finite() || span <= 0.0 || !animation.frame_rate.is_finite() {
            return None;
        }
        Some(Self {
            animation,
            raw: value,
            span,
        })
    }

    /// One pass in whole milliseconds, truncated as in Android 2.26.43.72 PRg.A00.
    pub fn duration_ms(&self) -> u64 {
        (self.span / self.animation.frame_rate * 1000.0) as i64 as u64
    }

    /// Sample a 64x64 transparent PNG at normalized progress in 0..=1.
    /// Returns None for invalid progress or unsupported artwork.
    pub fn png_at(&self, progress: f32) -> Option<Vec<u8>> {
        if !(0.0..=1.0).contains(&progress) {
            return None;
        }
        // Nj9.A0D passes IWS.A01's fractional result directly to NiQ.A07.
        let selected = self.animation.in_point + self.span * progress;
        self.png_frame(selected)
    }

    /// Authored marker names in source order, including duplicates and terminal CRs.
    pub fn marker_names(&self) -> impl Iterator<Item = &str> {
        self.markers().filter_map(|m| m["cm"].as_str())
    }

    pub(super) fn markers(&self) -> impl Iterator<Item = &Value> {
        self.raw["markers"].as_array().into_iter().flatten()
    }

    pub(super) fn timing(&self) -> (f32, f32, f32) {
        (
            self.animation.in_point,
            self.animation.out_point - 0.01,
            self.animation.frame_rate,
        )
    }

    pub(super) fn png_frame(&self, selected: f32) -> Option<Vec<u8>> {
        let mut animation = self.animation.clone();
        select_frame(&mut animation, &self.raw, selected)?;
        validate_composition(&animation)?;
        // ABT.A00 uses independent scale factors on a transparent background.
        let frame = Renderer::default()
            .render_frame(&animation, selected, RenderConfig::default())
            .ok()?;
        let image = RgbaImage::from_raw(frame.width, frame.height, frame.pixels)?;
        let mut png = Cursor::new(Vec::new());
        resize(&image, 64, 64, FilterType::Triangle)
            .write_to(&mut png, ImageFormat::Png)
            .ok()?;
        Some(png.into_inner())
    }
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
    fn seeking_preserves_source_and_fractional_boundaries() {
        let source = tray(VECTOR);
        let player = source.playback().unwrap();
        assert_eq!(player.duration_ms(), 766);
        let first = player.png_at(0.0).unwrap();
        let last = player.png_at(1.0).unwrap();
        assert_ne!(first, last);
        assert_eq!(player.png_at(0.044).unwrap(), last);
        assert_eq!(player.png_at(0.043).unwrap(), first);
        assert_eq!(source.playback().unwrap().png_at(0.0).unwrap(), first);
        for invalid in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
            assert!(player.png_at(invalid).is_none());
        }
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

    #[test]
    fn translated_child_is_clipped_to_layer_dimensions() {
        let mut root = nested();
        let layer = &mut root["layers"][0];
        layer["w"] = 64.into();
        layer["h"] = 32.into();
        layer["ks"]["p"]["k"] = serde_json::json!([16, 8]);
        let png = render(&root.to_string()).unwrap();
        let pixels = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(pixels.get_pixel(36, 34)[3], 255);
        assert_eq!(pixels.get_pixel(44, 34)[3], 0);
        assert_eq!(pixels.get_pixel(36, 44)[3], 0);
    }

    #[test]
    fn empty_rect_skips_clip_and_existing_mask_intersects() {
        let mut root = nested();
        root["layers"][0]["w"] = 0.into();
        assert_eq!(render(&root.to_string()), render(VECTOR));
        let layer = &mut root["layers"][0];
        layer["w"] = 64.into();
        let zero = [[0, 0]; 4];
        layer["masksProperties"] = serde_json::json!([{"mode":"a","inv":false,"o":{"a":0,"k":100},"pt":{"a":0,"k":{
            "c":true,"v":[[0,0],[128,0],[128,32],[0,32]],"i":zero,"o":zero
        }}}]);
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(pixels.get_pixel(28, 26)[3], 255);
        assert_eq!(pixels.get_pixel(36, 26)[3], 0);
        assert_eq!(pixels.get_pixel(28, 38)[3], 0);
    }

    #[test]
    fn rotated_clip_keeps_canvas_box_corners() {
        let mut root = nested();
        let layer = &mut root["layers"][0];
        layer["w"] = 16.into();
        layer["h"] = 16.into();
        layer["ks"] =
            serde_json::json!({"p":{"k":[64,32]},"a":{"k":[8,8]},"r":{"k":45},"o":{"k":100}});
        let shape = &mut root["assets"][0]["layers"][0]["shapes"][0];
        shape["p"]["k"] = serde_json::json!([8, 8]);
        shape["s"]["k"] = serde_json::json!([64, 64]);
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(pixels.get_pixel(36, 40)[3], 255);
        assert_eq!(pixels.get_pixel(39, 32)[3], 0);
    }

    #[test]
    fn same_frame_shared_asset_clips_per_parent_basis() {
        let mut root = nested();
        let shape = &mut root["assets"][0]["layers"][0]["shapes"][0];
        shape["p"]["k"] = serde_json::json!([0, 0]);
        shape["s"]["k"] = serde_json::json!([96, 96]);
        let mut inner = root["layers"][0].take();
        inner["w"] = 16.into();
        inner["h"] = 16.into();
        inner["ks"]["p"]["k"] = serde_json::json!([-8, -8]);
        root["assets"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"id":"shared","layers":[inner]}));
        root["layers"] = serde_json::json!([
            {"ind":1,"ty":0,"refId":"shared","ip":7,"op":30,"ks":{"p":{"k":[32,32]}}},
            {"ind":2,"ty":0,"refId":"shared","parent":3,"ip":7,"op":30,"ks":{"s":{"k":[150,100]}}},
            {"ind":3,"ty":3,"ip":7,"op":30,"ks":{"p":{"k":[96,32]},"r":{"k":45}}}
        ]);
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        // Left half-extent 8, right (12 + 8) / sqrt(2).
        assert_eq!(pixels.get_pixel(16, 32)[3], 255);
        assert_eq!(pixels.get_pixel(16, 43)[3], 0);
        assert_eq!(pixels.get_pixel(53, 43)[3], 255);
        assert_eq!(pixels.get_pixel(48, 48)[3], 0);
    }

    #[test]
    fn animated_parent_and_child_match_frozen_frame() {
        let mut root = nested();
        let inner = &mut root["layers"][0];
        inner["parent"] = 2.into();
        inner["w"] = 16.into();
        inner["h"] = 12.into();
        inner["ks"] = serde_json::json!({"a":{"k":[8,6]},"s":{"a":1,"k":[{"t":2,"s":[100,100,100],"e":[200,50,100]},{"t":12}]}});
        root["layers"].as_array_mut().unwrap().push(serde_json::json!({"ty":3,"ind":2,"ip":7,"op":30,"ks":{"p":{"k":[64,32]},"r":{"a":1,"k":[{"t":2,"s":[0],"e":[90]},{"t":12}]}}}));
        let shape = &mut root["assets"][0]["layers"][0]["shapes"][0];
        shape["p"]["k"] = serde_json::json!([8, 6]);
        shape["s"]["k"] = serde_json::json!([80, 80]);
        let animated = render(&root.to_string()).unwrap();
        root["layers"][0]["ks"]["s"] = serde_json::json!({"a":0,"k":[150,75]});
        root["layers"][1]["ks"]["r"] = serde_json::json!({"a":0,"k":45});
        assert!(animated == render(&root.to_string()).unwrap());
    }

    #[test]
    fn skew_about_anchor_selects_the_correct_axis() {
        for (axis, inside, outside) in [(0, (24, 42), (38, 42)), (90, (37, 46), (37, 22))] {
            let mut root: Value = serde_json::from_str(VECTOR).unwrap();
            let layer = &mut root["layers"][0];
            layer["shapes"][0]["s"]["k"] = serde_json::json!([32, 32]);
            layer["ks"] = serde_json::json!({"a":{"k":[64,32]},"p":{"k":[64,32]},"sk":{"k":45},"sa":{"k":axis}});
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            assert_eq!(pixels.get_pixel(inside.0, inside.1)[3], 255);
            assert_eq!(pixels.get_pixel(outside.0, outside.1)[3], 0);
        }
    }

    #[test]
    fn animated_skew_and_axis_preserve_parent_clip() {
        let mut root = nested();
        let layer = &mut root["layers"][0];
        layer["w"] = 16.into();
        layer["h"] = 16.into();
        layer["ks"] = serde_json::json!({"p":{"k":[64,32]},"a":{"k":[8,8]},
            "sk":{"a":1,"k":[{"t":2,"s":[0],"e":[90]},{"t":12}]},
            "sa":{"a":1,"k":[{"t":2,"s":[-30],"e":[30]},{"t":12}]}});
        let shape = &mut root["assets"][0]["layers"][0]["shapes"][0];
        shape["p"]["k"] = serde_json::json!([8, 8]);
        shape["s"]["k"] = serde_json::json!([80, 80]);
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        // At frame 7 the horizontal shear doubles the canvas clip width.
        assert_eq!(pixels.get_pixel(38, 38)[3], 255);
        assert_eq!(pixels.get_pixel(42, 32)[3], 0);
        assert_eq!(pixels.get_pixel(32, 42)[3], 0);
        root["layers"][0]["ks"]["sk"] = serde_json::json!({"k":90});
        assert!(render(&root.to_string()).is_none());
    }

    #[test]
    fn nested_group_skew_matches_layer_without_moving_sibling() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let mut items = root["layers"][0]["shapes"].take();
        items[0]["s"]["k"] = serde_json::json!([32, 32]);
        let mut sibling = items.clone();
        sibling[0]["p"]["k"] = serde_json::json!([12, 12]);
        sibling[0]["s"]["k"] = serde_json::json!([8, 8]);
        let tr = serde_json::json!({"ty":"tr","a":{"k":[64,32]},"p":{"k":[64,32]},"o":{"k":60},
            "sk":{"a":1,"k":[{"t":2,"s":[30],"e":[60]},{"t":12}]},"sa":{"k":0}});
        items.as_array_mut().unwrap().push(tr);
        root["layers"][0]["shapes"] = serde_json::json!([
            {"ty":"gr","it":[{"ty":"gr","it":items}]},{"ty":"gr","it":sibling}
        ]);
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        assert!(pixels.get_pixel(24, 42)[3].abs_diff(153) <= 1);
        assert_eq!(pixels.get_pixel(38, 42)[3], 0);
        assert_eq!(pixels.get_pixel(6, 12)[3], 255);
    }

    #[test]
    fn group_skew_preserves_overlap_order_and_declines_singular_input() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let front = root["layers"][0]["shapes"].take();
        let mut back = front.clone();
        back[1]["c"]["k"] = serde_json::json!([0, 0, 1, 1]);
        root["layers"][0]["shapes"] = serde_json::json!([
          {"ty":"gr","it":[front[0],front[1],{"ty":"tr","a":{"k":[64,32]},"p":{"k":[64,32]},"sk":{"k":0}}]},
          {"ty":"gr","it":back}
        ]);
        let center = |root: &Value| {
            *image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8()
                .get_pixel(32, 32)
        };
        let before = center(&root);
        assert_eq!(before[3], 255);
        root["layers"][0]["shapes"][0]["it"][2]["sk"]["k"] = 35.into();
        assert_eq!(center(&root), before);
        root["layers"][0]["shapes"][0]["it"][2]["sk"]["k"] = 90.into();
        assert!(render(&root.to_string()).is_none());
    }

    fn repeated() -> Value {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let items = root["layers"][0]["shapes"].as_array_mut().unwrap();
        items[0]["p"]["k"] = serde_json::json!([40, 32]);
        items[0]["s"]["k"] = serde_json::json!([12, 12]);
        items.push(serde_json::json!({"ty":"rp","c":{"k":3.5},"o":{"k":-1},"tr":{"p":{"k":[24,0]},"so":{"k":100},"eo":{"k":30}}}));
        root
    }

    #[test]
    fn repeater_truncates_count_but_interpolates_over_original_range() {
        let pixels = image::load_from_memory(&render(&repeated().to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        for (x, a) in [(8, 255), (20, 204), (32, 153), (44, 0)] {
            assert!(
                pixels.get_pixel(x, 32)[3].abs_diff(a) <= 1,
                "{x} {:?}",
                pixels.get_pixel(x, 32)
            );
        }
    }

    #[test]
    fn repeater_limits_apply_before_nested_cloning() {
        let mut root = repeated();
        root["layers"][0]["shapes"][2]["c"]["k"] = 65.into();
        assert!(render(&root.to_string()).is_none());
        root["layers"][0]["shapes"][2]["c"]["k"] = 32.into();
        let items = root["layers"][0]["shapes"].as_array_mut().unwrap();
        items.push(items[2].clone());
        assert!(render(&root.to_string()).is_none());
    }

    #[test]
    fn animated_repeater_composes_scale_rotation_then_translation() {
        let mut root = repeated();
        let items = &mut root["layers"][0]["shapes"];
        items[0]["p"]["k"] = serde_json::json!([20, 12]);
        items[2] = serde_json::json!({"ty":"rp","c":{"a":1,"k":[{"t":2,"s":[1],"e":[3]},{"t":12}]},"o":{"k":0},
            "tr":{"p":{"k":[40,16]},"a":{"k":[12,12]},"s":{"k":[200,100]},"r":{"k":90}}});
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        // (20,12) rotates to (12,20), scales to (24,20), then translates.
        assert_eq!(pixels.get_pixel(10, 12)[3], 255);
        assert_eq!(pixels.get_pixel(32, 36)[3], 255);
        assert_eq!(pixels.get_pixel(44, 36)[3], 0);
    }

    #[test]
    fn nested_repeaters_form_a_grid() {
        let mut root = repeated();
        let items = root["layers"][0]["shapes"].as_array_mut().unwrap();
        items.push(
            serde_json::json!({"ty":"rp","c":{"k":2},"o":{"k":-0.5},"tr":{"p":{"k":[0,24]}}}),
        );
        let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
            .unwrap()
            .to_rgba8();
        for y in [20, 44] {
            for x in [8, 20, 32] {
                assert!(pixels.get_pixel(x, y)[3] > 140);
            }
        }
        assert_eq!(pixels.get_pixel(20, 32)[3], 0);
    }

    #[test]
    fn animated_polygons_and_stars_expand_before_repeating() {
        let mut root = repeated();
        let items = &mut root["layers"][0]["shapes"];
        items[0] = serde_json::json!({"ty":"sr","sy":2,"pt":{"a":1,"k":[{"t":2,"s":[3],"e":[5]},{"t":12}]},"p":{"k":[40,32]},"or":{"k":10}});
        for kind in [2, 1] {
            root["layers"][0]["shapes"][0]["sy"] = kind.into();
            root["layers"][0]["shapes"][0]["ir"] = serde_json::json!({"k":5});
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            for x in [8, 20, 32] {
                assert!(pixels.get_pixel(x, 32)[3] > 140);
            }
            assert_eq!(pixels.get_pixel(8, 20)[3], 0);
        }
        root["layers"][0]["shapes"][0]["pt"] = serde_json::json!({"k":100000});
        assert!(render(&root.to_string()).is_none());
    }

    #[test]
    fn spatial_shape_and_layer_freeze_at_same_arch_midpoint() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let motion = serde_json::json!({"a":1,"k":[{"t":2,"s":[44,8],"e":[84,8],"to":[0,32],"ti":[0,32]},{"t":12}]});
        let expected = render(VECTOR).unwrap();
        root["layers"][0]["shapes"][0]["p"] = motion.clone();
        assert!(render(&root.to_string()).unwrap() == expected);
        root["layers"][0]["shapes"][0]["p"] = serde_json::json!({"k":[0,0]});
        root["layers"][0]["ks"]["p"] = motion;
        assert!(render(&root.to_string()).unwrap() == expected);
    }

    #[test]
    fn spatial_repeater_and_star_share_current_frame() {
        let mut root = repeated();
        let items = &mut root["layers"][0]["shapes"];
        items[0] = serde_json::json!({"ty":"sr","sy":2,"pt":{"k":4},"p":{"a":1,"k":[{"t":2,"s":[20,8],"e":[60,8],"to":[0,32],"ti":[0,32]},{"t":12}]},"or":{"k":10}});
        items[2]["tr"]["p"] = serde_json::json!({"a":1,"k":[{"t":2,"s":[12,-6],"e":[36,-6],"to":[0,8],"ti":[0,8]},{"t":12}]});
        let animated = render(&root.to_string()).unwrap();
        root["layers"][0]["shapes"][0]["p"] = serde_json::json!({"k":[40,32]});
        root["layers"][0]["shapes"][2]["tr"]["p"] = serde_json::json!({"k":[24,0]});
        assert!(render(&root.to_string()).unwrap() == animated);
    }

    #[test]
    fn split_position_tracks_have_independent_intervals() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let expected = render(VECTOR).unwrap();
        for flag in [serde_json::json!(true), serde_json::json!(1)] {
            root["layers"][0]["shapes"][0]["p"] = serde_json::json!({"s":flag,
                "x":{"a":1,"k":[{"t":3,"s":[48],"e":[80]},{"t":11}]},
                "y":{"a":1,"k":[{"t":5,"s":[24],"e":[64]},{"t":15}]}});
            assert!(render(&root.to_string()).unwrap() == expected);
        }
    }

    #[test]
    fn position_eases_coordinates_independently() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let expected = render(VECTOR).unwrap();
        root["layers"][0]["shapes"][0]["p"] = serde_json::json!({"k":[0,0]});
        root["layers"][0]["ks"]["p"] = serde_json::json!({"a":1,"k":[
            {"t":-8,"s":[20,4],"to":[0,20],"ti":[0,20]},
            {"t":2,"s":[60,4],"e":[92,36],"o":{"x":[0.5,0.5],"y":[0,1]},"i":{"x":[0.5,0.5],"y":[0,1]}},{"t":12}]});
        assert!(render(&root.to_string()).unwrap() == expected);
    }

    #[test]
    fn split_repeater_offset_and_star_preserve_fixed_reference() {
        let mut root = repeated();
        root["layers"][0]["shapes"][0] = serde_json::json!({"ty":"sr","sy":1,"pt":{"k":5},"p":{"k":[40,32]},"or":{"k":10},"ir":{"k":5}});
        let expected = render(&root.to_string()).unwrap();
        root["layers"][0]["shapes"][0]["p"] =
            serde_json::json!({"s":true,"x":{"k":40},"y":{"k":32}});
        root["layers"][0]["shapes"][2]["tr"]["p"] =
            serde_json::json!({"s":true,"x":{"k":[{"t":2,"s":[24],"h":1},{"t":12}]},"y":{"k":0}});
        assert!(render(&root.to_string()).unwrap() == expected);
    }

    #[test]
    fn auto_orientation_replaces_rotation_only_for_flag_one() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let layer = &mut root["layers"][0];
        layer["ks"]["a"]["k"] = serde_json::json!([64, 32]);
        layer["ks"]["p"] =
            serde_json::json!({"a":1,"k":[{"t":2,"s":[64,12],"e":[64,52]},{"t":12}]});
        let horizontal = render(&root.to_string()).unwrap();
        root["layers"][0]["ks"]["r"]["k"] = 90.into();
        let vertical = render(&root.to_string()).unwrap();
        assert!(horizontal != vertical);
        root["layers"][0]["ks"]["r"]["k"] = 0.into();
        for (flag, expected) in [(0, &horizontal), (2, &horizontal), (1, &vertical)] {
            root["layers"][0]["ao"] = flag.into();
            assert!(
                render(&root.to_string()).unwrap() == *expected,
                "flag {flag}"
            );
        }
        root["layers"][0]["ks"]["p"] = serde_json::json!({"k":[64,32]});
        root["layers"][0]["ks"]["r"]["k"] = 90.into();
        assert!(render(&root.to_string()).unwrap() == horizontal);
    }

    #[test]
    fn child_heading_uses_local_frame_and_outgoing_segment() {
        let mut root = nested();
        root["layers"][0]["st"] = 3.into();
        let child = &mut root["assets"][0]["layers"][0];
        child["ip"] = 0.into();
        child["ao"] = 1.into();
        child["ks"]["a"]["k"] = serde_json::json!([64, 32]);
        child["ks"]["p"] = serde_json::json!({"a":1,"k":[
            {"t":0,"s":[44,32]},{"t":4,"s":[64,32]},{"t":6,"s":[64,52]},{"t":10,"s":[84,52]}]});
        let rotated = render(&root.to_string()).unwrap();
        let child = &mut root["assets"][0]["layers"][0];
        child["ao"] = 0.into();
        child["ks"]["p"] = serde_json::json!({"k":[64,32]});
        child["ks"]["r"]["k"] = 90.into();
        assert!(render(&root.to_string()).unwrap() == rotated);
    }

    #[test]
    fn solid_paints_blend_in_linear_light() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        for (kind, x) in [("fl", 32), ("st", 16)] {
            root["layers"][0]["shapes"][1] = serde_json::json!({"ty":kind,"w":{"k":12},"o":{"k":100},
                "c":{"a":1,"k":[{"t":2,"s":[0,0,0,1],"e":[1,1,1,1]},{"t":12,"s":[1,1,1,1]}]}});
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            assert_eq!(pixels.get_pixel(x, 32).0, [188, 188, 188, 255], "{kind}");
        }
    }

    #[test]
    fn gradient_midpoint_uses_linear_light_and_trailing_time_marker() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        for (kind, x) in [("gf", 32), ("gs", 16)] {
            root["layers"][0]["shapes"][1] = serde_json::json!({"ty":kind,"t":1,"w":{"k":12},"s":{"k":[32,32]},"e":{"k":[96,32]},"o":{"k":100},
                "g":{"p":2,"k":{"a":1,"k":[{"t":2,"s":[0,0,0,0,1,0,0,0],"e":[0,1,1,1,1,1,1,1]},{"t":12}]}}});
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            assert_eq!(pixels.get_pixel(x, 32).0, [188, 188, 188, 255], "{kind}");
        }
    }

    #[test]
    fn solid_paint_uses_opacity_and_accepts_byte_channels() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        for c in [
            serde_json::json!([1, 0.5, 0, 0]),
            serde_json::json!([255, 127, 0, 0]),
        ] {
            root["layers"][0]["shapes"][1]["c"]["k"] = c;
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            assert_eq!(pixels.get_pixel(32, 32).0, [255, 127, 0, 255]);
        }
    }

    #[test]
    fn opacity_only_stops_survive_static_and_unequal_gradient_frames() {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let base = serde_json::json!([0, 1, 0, 0, 1, 1, 0, 0]);
        let notch = serde_json::json!([0, 1, 0, 0, 1, 1, 0, 0, 0, 1, 0.5, 0, 1, 1]);
        for (colors, expected) in [
            (serde_json::json!({"a":0,"k":notch}), 0),
            (
                serde_json::json!({"a":1,"k":[{"t":2,"s":base,"e":notch},{"t":12}]}),
                128,
            ),
        ] {
            root["layers"][0]["shapes"][1] = serde_json::json!({"ty":"gf","t":1,"o":{"k":100},
               "s":{"k":[32,32]},"e":{"k":[96,32]},"g":{"p":2,"k":colors}});
            let pixels = image::load_from_memory(&render(&root.to_string()).unwrap())
                .unwrap()
                .to_rgba8();
            let alpha = pixels.get_pixel(32, 32)[3];
            assert!(
                alpha.abs_diff(expected) < 12,
                "got {alpha}, expected near {expected}"
            );
            assert!(pixels.get_pixel(18, 32)[3] > 200);
        }
    }

    fn nested() -> Value {
        let mut root: Value = serde_json::from_str(VECTOR).unwrap();
        let shapes = root["layers"].take();
        root["assets"] = serde_json::json!([{"id":"part","w":128,"h":64,"layers":shapes}]);
        root["layers"] = serde_json::json!([{"ind":1,"ty":0,"refId":"part","w":128,"h":64,"ip":7,"op":30,"st":0,"sr":1,"ks":{"p":{"a":0,"k":[0,0]},"o":{"a":0,"k":100}}}]);
        root
    }

    #[test]
    fn nested_vector_uses_local_indices_and_shared_children() {
        let mut root = nested();
        let expected = render(VECTOR).unwrap();
        assert_eq!(render(&root.to_string()).unwrap(), expected);
        let mut second = root["layers"][0].clone();
        second["ind"] = 2.into();
        second["ks"]["p"]["k"] = serde_json::json!([56, 0]);
        root["layers"].as_array_mut().unwrap().push(second);
        let png = render(&root.to_string()).unwrap();
        let image = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(image.get_pixel(60, 32).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(24, 32).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(4, 32).0[3], 0);
    }

    #[test]
    fn reject_unresolved_cyclic_external_and_overexpanded_graphs() {
        let mut root = nested();
        root["assets"][0]["id"] = "other".into();
        assert!(render(&root.to_string()).is_none());
        let mut root = nested();
        root["assets"][0]["p"] = "file.png".into();
        assert!(render(&root.to_string()).is_none());
        let mut root = nested();
        root["assets"][0]["layers"] = root["layers"].clone();
        assert!(render(&root.to_string()).is_none());
        let mut root = nested();
        root["assets"][0]["layers"][0]["parent"] = 2.into();
        assert!(render(&root.to_string()).is_none());
        let mut root = nested();
        let duplicate = root["assets"][0].clone();
        root["assets"].as_array_mut().unwrap().push(duplicate);
        assert!(render(&root.to_string()).is_none());
        let mut root = nested();
        let layer = root["layers"][0].clone();
        root["layers"] = Value::Array(
            (0..65)
                .map(|i| {
                    let mut item = layer.clone();
                    item["ind"] = i.into();
                    item
                })
                .collect(),
        );
        assert!(render(&root.to_string()).is_none());
    }
    #[test]
    fn composition_depth_and_start_offset() {
        let mut root = nested();
        root["layers"][0]["st"] = 7.into();
        root["assets"][0]["layers"][0]["ip"] = 0.into();
        root["assets"][0]["layers"][0]["op"] = 1.into();
        assert_eq!(render(&root.to_string()).unwrap(), render(VECTOR).unwrap());
        root["layers"][0]["st"] = 0.into();
        let png = render(&root.to_string()).unwrap();
        let frame = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert!(frame.pixels().all(|p| p.0[3] == 0));
        let mut root = nested();
        for level in 2..=9 {
            let id = format!("level-{level}");
            let layers = root["layers"].clone();
            root["assets"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"id":id,"layers":layers,"w":128,"h":64}));
            root["layers"][0]["refId"] = id.into();
            assert_eq!(render(&root.to_string()).is_some(), level <= 8);
        }
    }
    #[test]
    fn stretch_applies_after_offset_at_composition_origin() {
        let mut root = nested();
        root["layers"][0]["st"] = 4.into();
        root["layers"][0]["sr"] = 2.into();
        root["layers"][0]["op"] = 30.into();
        // At the root in-point of 7, the child sees 7 + (7 - 7 - 4)/2 = 5.
        root["assets"][0]["layers"][0]["ip"] = 5.into();
        root["assets"][0]["layers"][0]["op"] = 6.into();
        let png = render(&root.to_string()).unwrap();
        let player = tray(&root.to_string()).playback().unwrap();
        assert_ne!(player.png_at(0.10).unwrap(), png);
        assert_eq!(player.png_at(0.08).unwrap(), png);
        let image = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(image.get_pixel(32, 32).0, [255, 0, 0, 255]);
    }
    #[test]
    fn reverse_zero_container_and_shared_child_timing() {
        for (stretch, name, expected) in [(-2, "layer", 9), (0, "layer", 3), (2, "__container", 3)]
        {
            let mut root = nested();
            root["layers"][0]["nm"] = name.into();
            root["layers"][0]["sr"] = stretch.into();
            root["layers"][0]["st"] = 4.into();
            root["assets"][0]["layers"][0]["ip"] = expected.into();
            root["assets"][0]["layers"][0]["op"] = (expected + 1).into();
            assert_eq!(render(&root.to_string()).unwrap(), render(VECTOR).unwrap());
        }
        let mut root = nested();
        let mut later = root["layers"][0].clone();
        later["ind"] = 2.into();
        later["st"] = 4.into();
        later["ks"]["p"]["k"] = serde_json::json!([56, 0]);
        root["layers"].as_array_mut().unwrap().push(later);
        assert_eq!(render(&root.to_string()).unwrap(), render(VECTOR).unwrap());
    }

    #[test]
    fn constant_remap_ignores_start_and_applies_stretch() {
        let mut root = nested();
        root["layers"][0]["tm"] = serde_json::json!({"a":0,"k":0.5});
        root["layers"][0]["st"] = 99.into();
        root["layers"][0]["sr"] = 2.into();
        root["assets"][0]["layers"][0]["ip"] = 10.into();
        root["assets"][0]["layers"][0]["op"] = 11.into();
        assert_eq!(render(&root.to_string()).unwrap(), render(VECTOR).unwrap());
    }
    #[test]
    fn keyframed_remap_uses_parent_frame_before_child_stretch() {
        let mut root = nested();
        root["layers"][0]["tm"] = serde_json::json!({"a":1,"k":[{"t":0,"s":[0]},{"t":14,"s":[1]}]});
        root["layers"][0]["st"] = 99.into();
        root["layers"][0]["sr"] = 2.into();
        root["assets"][0]["layers"][0]["ip"] = 10.into();
        root["assets"][0]["layers"][0]["op"] = 11.into();
        assert_eq!(render(&root.to_string()).unwrap(), render(VECTOR).unwrap());
        root["layers"][0]["tm"]["x"] = "expression".into();
        assert!(render(&root.to_string()).is_none());
    }
}
