//! Voice status recorder view reconstruction for Android 2.26.43.72.
//! Resource mappings and extraction commands are in docs/protocol/media-display.md.

use super::{Layout, StoredVoice, Style, status_preview::StatusPreview, status_seek::Effect};

/// Density and current resource configuration.
#[derive(Debug, Clone, Copy)]
pub struct Display {
    density: f32,
    landscape: bool,
}

impl Display {
    /// Reject invalid scales before converting the largest margin to pixels.
    pub fn new(density: f32, landscape: bool) -> Option<Self> {
        (density.is_finite() && density > 0. && density * 140. < i32::MAX as f32)
            .then_some(Self { density, landscape })
    }

    // Android positive getDimensionPixelSize rounds with a minimum of one.
    fn size(self, dp: f32) -> i32 {
        ((dp * self.density + 0.5) as i32).max(1)
    }

    fn margin(self) -> i32 {
        // VoiceStatusComposerFragment.A07, dimen 0x7f070fc7.
        self.size(if self.landscape { 140. } else { 36. })
    }
}

/// Host layout parameters for the centered match-parent recorder.
#[derive(Debug, Clone, Copy)]
pub struct Recorder {
    /// Fixed height in pixels.
    pub height: i32,
    /// Physical left, top, right and bottom margins. Start and end match the sides.
    pub margins: [i32; 4],
    /// Same content padding on all four edges.
    pub padding: i32,
    /// Corner radius in pixels.
    pub radius: f32,
    /// Shared recorder background and microphone outline ARGB.
    pub tint: u32,
    /// Square profile photograph side in pixels.
    pub avatar: i32,
    /// Microphone overlay's physical left margin in pixels.
    pub microphone_left: i32,
    /// Initial or actively tracked preview dimensions.
    pub style: Style,
    preview_padding: [i32; 4],
}

/// Blend the selected ARGB color 20% toward opaque black, including alpha.
/// VoiceStatusComposerFragment.A0D and 1AO.A03 truncate each channel.
pub fn tint(argb: u32) -> u32 {
    let mut channels = argb.to_be_bytes();
    for (channel, target) in channels.iter_mut().zip([255u8, 0, 0, 0]) {
        *channel = (f32::from(*channel) * 0.8 + f32::from(target) * 0.2) as u8;
    }
    u32::from_be_bytes(channels)
}

/// Bound preview with separate drawing and pointer coordinates.
#[derive(Debug)]
pub struct Preview {
    /// Stored waveform.
    pub waveform: StoredVoice,
    /// Padded drawing bounds.
    pub drawing: Layout,
    /// Touch bounds aligned to the overlay.
    pub touch: Layout,
}

impl Recorder {
    /// Parent and child view IDs for A0D replacement.
    pub const IDS: [u32; 2] = [0x7f0b3d76, 0x7f0b4261];
    /// 8zA constructor background and mutated microphone background.
    pub const BACKGROUNDS: [u32; 2] = [0x7f080ef9, 0x7f0809fe];

    /// Resolve the rebuilt view after discard::Action::Rebuild. Use false
    /// for a missing container. A0D then only updates margins and tint.
    pub fn rebuild(slot: &mut Option<Self>, container: bool, display: Display, argb: u32) {
        if container {
            let px = |dp| display.size(dp);
            // A0D height fc6, 8zA padding fc8, res/f68.xml corners.
            // Avatar.A00 inflates kjf.xml (fca profile, fc9 mic inset).
            // kjg.xml maps fd1/fd2 to TypedArray pixel offsets, without rounding.
            *slot = Some(Self {
                height: px(68.),
                margins: [0; 4],
                padding: px(10.),
                radius: 12. * display.density,
                tint: 0,
                avatar: px(48.),
                microphone_left: px(38.),
                preview_padding: [px(9.), px(8.), px(9.), px(8.)],
                style: Style {
                    spacing: (4.299_988 * display.density).trunc(),
                    stroke: (2.5 * display.density).trunc(),
                    bubble: (6. * display.density).trunc(),
                    outline: px(1.) as f32,
                },
            });
        }
        if let Some(view) = slot {
            view.configuration_changed(display);
            view.tint = tint(argb);
        }
    }

    /// A07 reapplies only the horizontal margins on configuration change.
    pub fn configuration_changed(&mut self, display: Display) {
        let side = display.margin();
        self.margins[0] = side;
        self.margins[2] = side;
    }

    /// Resolve setupPreviewProgressIndicatorSizes using the current resources.
    pub fn indicator(&mut self, display: Display, effect: Effect) {
        let (radius, outline) = match effect {
            Effect::Indicator(0x7f070fce, 0x7f070fd0) => (9., 1.5),
            Effect::Indicator(0x7f070fcd, 0x7f070fcf) => (6., 1.),
            _ => return,
        };
        self.style.bubble = display.size(radius) as f32;
        self.style.outline = display.size(outline) as f32;
    }

    /// Resolve the waveform at its measured width and height. The transparent
    /// seek overlay shares its bounds and uses the separate unpadded touch layout.
    pub fn preview(
        &self,
        draft: &StatusPreview,
        width: i32,
        height: i32,
        slop: i32,
    ) -> Option<Preview> {
        if slop < 0 || height < self.preview_padding[1].checked_add(self.preview_padding[3])? {
            return None;
        }
        let view = draft.layout(width, self.style.spacing)?;
        // 8zA constructor sets A05 and maximum 0x3e8. kjg.xml zeroes thumb and track.
        let touch = Layout {
            width,
            height,
            padding: [0; 4],
            thumb_size: 0,
            track_width: 0,
            touch_slop: slop,
            maximum: 1000,
            hide_bar: true,
            hide_at_start: false,
        };
        Some(Preview {
            waveform: view,
            drawing: Layout {
                padding: self.preview_padding,
                ..touch
            },
            touch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{SeekBar, Width};
    use super::*;
    #[test]
    fn reuse_and_replacement() {
        let portrait = Display::new(2., false).unwrap();
        let landscape = Display::new(2., true).unwrap();
        let mut slot = None;
        Recorder::rebuild(&mut slot, false, portrait, 0);
        assert!(slot.is_none());
        Recorder::rebuild(&mut slot, true, portrait, 0xffaa5500);
        let view = slot.as_mut().unwrap();
        assert_eq!(view.margins, [72, 0, 72, 0]);
        assert_eq!(
            (view.height, view.padding, view.avatar, view.microphone_left),
            (136, 20, 96, 76)
        );
        assert_eq!(view.tint, 0xff884400);
        view.margins[1] = 5;
        view.margins[3] = 13;
        view.configuration_changed(landscape);
        assert_eq!(view.margins, [280, 5, 280, 13]);
        Recorder::rebuild(&mut slot, false, portrait, 0x00ffffff);
        assert_eq!(slot.unwrap().margins, [72, 5, 72, 13]);
        assert_eq!(slot.unwrap().tint, 0x33cccccc);
        Recorder::rebuild(&mut slot, true, landscape, 0xffffffff);
        assert_eq!(slot.unwrap().margins, [280, 0, 280, 0]);
    }

    #[test]
    fn fractional_density_and_drag_indicator() {
        let d = Display::new(2.625, false).unwrap();
        let mut slot = None;
        Recorder::rebuild(&mut slot, true, d, 0);
        let mut view = slot.unwrap();
        assert_eq!(view.margins[0], 95);
        assert_eq!(view.style.spacing, 11.);
        assert_eq!(view.style.stroke, 6.);
        assert_eq!(view.style.bubble, 15.);
        view.indicator(d, Effect::Indicator(0x7f070fce, 0x7f070fd0));
        assert_eq!((view.style.bubble, view.style.outline), (24., 4.));
        view.indicator(d, Effect::Indicator(0x7f070fcd, 0x7f070fcf));
        assert_eq!((view.style.bubble, view.style.outline), (16., 3.));
    }

    #[test]
    fn measured_preview_feeds_renderer() {
        let mut slot = None;
        Recorder::rebuild(&mut slot, true, Display::new(1., false).unwrap(), 0);
        let view = slot.unwrap();
        let draft = StatusPreview::recorded(Some(&[15, 65, 80]));
        assert!(view.preview(&draft, 0, 48, 4).is_none());
        assert!(view.preview(&draft, 120, 15, 4).is_none());
        let mut p = view.preview(&draft, 120, 48, 4).unwrap();
        assert_eq!(p.touch.maximum, 1000);
        assert_eq!(p.touch.padding, [0; 4]);
        assert_eq!(p.drawing.padding, [9, 8, 9, 8]);
        p.waveform.set_playback(0.5);
        let frame = p
            .waveform
            .current_frame(&SeekBar::default(), p.drawing, Width::Exact, view.style)
            .unwrap();
        assert_eq!(frame.played.unwrap()[2], 60.);
        assert_eq!(frame.bubble.unwrap()[2], 6.);
        for bad in [0., -2., f32::NAN, f32::INFINITY, f32::MAX] {
            assert!(Display::new(bad, false).is_none());
        }
    }
}
