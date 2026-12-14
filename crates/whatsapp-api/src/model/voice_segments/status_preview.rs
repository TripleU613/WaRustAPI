//! Voice status visualization jobs and saved draft restoration (Android 2.26.43.72).

use super::{StoredVoice, level::file_levels, resample};

/// Local waveform data. Audio playback and view scheduling belong to the host.
pub struct StatusPreview {
    levels: Option<Vec<f32>>,
    saved: Vec<u8>,
}

impl std::fmt::Debug for StatusPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatusPreview")
            .field("saved_len", &self.saved.len())
            .finish_non_exhaustive()
    }
}

impl StatusPreview {
    /// Read a snapshot of the visualization file. None represents a null file
    /// argument, distinct from a successfully opened file with no samples.
    pub fn recorded(file: Option<&[u8]>) -> Self {
        let levels = file.map(|bytes| file_levels(bytes).collect::<Vec<_>>());
        // AeJ.A07 dispatches a separate 0xc0 job. AJK.accept case 3
        // truncates float to int before narrowing to a signed Java byte.
        let saved = levels
            .as_deref()
            .map(|values| {
                resample(values, 192)
                    .into_iter()
                    .map(|v| (v * 100.) as i32 as u8)
                    .collect()
            })
            .unwrap_or_default();
        Self { levels, saved }
    }

    /// Restore optional saved bytes, retaining even signed -1 as a sample.
    pub fn restored(bytes: Option<&[u8]>) -> Self {
        // AeJ.A08 decodes the array directly, without A9K.A01 file semantics.
        let levels = Some(
            bytes
                .unwrap_or_default()
                .iter()
                .map(|&v| f32::from(v as i8) / 100.)
                .collect(),
        );
        Self {
            levels,
            saved: bytes.unwrap_or_default().to_vec(),
        }
    }

    /// Private draft waveform. Keep this out of logs and the event journal.
    pub fn saved(&self) -> &[u8] {
        &self.saved
    }

    /// Prepare playback at position zero. Retry after layout if there are no
    /// whole segments yet. Reject invalid geometry and over 100,000 segments.
    pub fn layout(&self, width: i32, spacing: f32) -> Option<StoredVoice> {
        let levels = self.levels.as_deref()?;
        if width <= 0 || !spacing.is_finite() || spacing <= 0. {
            return None;
        }
        // 8zA.getPreviewSegmentsCount and AIp.onGlobalLayout use full width.
        let count = (width as f32 / spacing).floor() as usize;
        (1..=100_000)
            .contains(&count)
            .then(|| StoredVoice::from_levels(resample(levels, count)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_jobs_keep_display_precision() {
        let draft = StatusPreview::recorded(Some(&[0, 100, 255, 75]));
        assert_eq!(draft.saved().len(), 192);
        assert_eq!(&draft.saved()[..3], &[0, 0, 1]);
        assert_eq!(draft.saved()[191], 99);
        assert_eq!(draft.layout(11, 3.).unwrap().source, [0., 0.495, 0.99]);
        assert!(!format!("{draft:?}").contains("99"));
    }

    #[test]
    fn restore_defers_until_layout_and_keeps_signed_values() {
        let draft = StatusPreview::restored(Some(&[255, 100, 128]));
        for (w, s) in [(0, 2.), (1, 2.), (5, f32::NAN), (1, 0.), (100001, 1.)] {
            assert!(draft.layout(w, s).is_none());
        }
        let view = draft.layout(12, 4.).unwrap();
        assert_eq!(view.display, [-0.01, 1., -1.28]);
        assert_eq!(view.fraction, 0.);
        assert_eq!(draft.saved(), &[255, 100, 128]);
    }

    #[test]
    fn null_and_empty_are_distinct() {
        let missing = StatusPreview::recorded(None);
        assert!(missing.saved().is_empty());
        assert!(missing.layout(4, 2.).is_none());
        assert_eq!(
            StatusPreview::restored(None).layout(4, 2.).unwrap().display,
            [0.; 2]
        );
        let empty = StatusPreview::recorded(Some(&[]));
        assert_eq!(empty.saved(), [0; 192]);
        assert_eq!(empty.layout(4, 2.).unwrap().display, [0.; 2]);
    }
}
