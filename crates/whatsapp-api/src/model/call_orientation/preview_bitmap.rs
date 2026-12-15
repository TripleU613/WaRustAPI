//! Rjh.B0d and Sqv.onPixelCopyFinished, Android 2.26.43.72.
use super::{Call, Source, State, View};
use serde::{Deserialize, Serialize};

/// Platform observations at request time. No pixels are read.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Request {
    /// Android SDK_INT for the Surface path.
    pub sdk: u32,
    /// Current TextureView dimensions, independent of the wrapper.
    pub view_size: [i32; 2],
    /// Non-null getBitmap or successful PixelCopy submission.
    pub acquired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Event {
    GetBitmap(u32, [i32; 2]),
    Missing,
    Unsupported,
    Failed,
    PixelCopy(usize, Source, [i32; 2]),
    EraseColor(usize, u32),
    Delivered(Option<usize>, [i32; 2]),
}

impl State {
    fn record(&mut self, event: Event) {
        self.calls.push(Call::Bitmap(event));
        self.controller.receive(event, &mut self.calls);
    }

    pub(super) fn bitmap(&mut self, request: Request) {
        if let Some(View::Texture(id)) = self.view {
            self.record(Event::GetBitmap(id, request.view_size));
            self.record(if request.acquired {
                Event::Delivered(None, request.view_size)
            } else {
                Event::Failed
            });
            return;
        }
        // B0d calls MSu.A00 before checking SDK_INT against 0x18.
        self.resolve();
        let Some(source) = self.source else {
            self.record(Event::Missing);
            return;
        };
        if request.sdk < 24 {
            self.record(Event::Unsupported);
        } else if !request.acquired || self.size.iter().any(|&dim| dim <= 0) {
            // 3q1.A0H creates an ARGB_8888 bitmap with the cached size.
            self.record(Event::Failed);
        } else {
            let index = self.copies.len();
            self.copies.push(Some(self.size));
            self.record(Event::PixelCopy(index, source, self.size));
        }
    }

    pub(super) fn copied(&mut self, index: usize, status: i32) {
        // Sqv retains its original target independently of the current view.
        let Some(size) = self.copies.get_mut(index).and_then(Option::take) else {
            return;
        };
        if status != 0 {
            // Sqv.onPixelCopyFinished offset 000c, before SuL.A00.
            self.record(Event::EraseColor(
                index,
                crate::model::call_orientation::photo_pixels::FALLBACK,
            ));
        }
        self.record(Event::Delivered(Some(index), size));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Call::Bitmap, Source::Surface, State, View};
    use super::{Event::*, Request};

    const REQUEST: Request = Request {
        sdk: 24,
        view_size: [10, 20],
        acquired: true,
    };

    #[test]
    fn completion_keeps_its_target_after_removal() {
        let mut p = State::default();
        p.resize(Surface(1), [2, 3]);
        p.bitmap(REQUEST);
        p.resize(Surface(1), [5, 6]);
        p.bitmap(REQUEST);
        p.clear();
        let start = p.calls.len();
        p.copied(1, -1);
        p.copied(1, 0);
        p.copied(0, 0);
        assert_eq!(
            p.calls[start..],
            [
                Bitmap(EraseColor(1, 0xff44_4444)),
                Bitmap(Delivered(Some(1), [5, 6])),
                Bitmap(Delivered(Some(0), [2, 3]))
            ]
        );
    }

    #[test]
    fn texture_view_precedes_wrapper_and_sdk_check() {
        let mut p = State::default();
        let old = Request { sdk: 23, ..REQUEST };
        p.bitmap(old);
        p.resize(Surface(2), [3, 4]);
        p.bitmap(old);
        p.apply(Action::View(Some(View::Texture(5)), None, [0, 0]));
        p.bitmap(old);
        p.bitmap(Request {
            acquired: false,
            ..old
        });
        assert!(p.calls.starts_with(&[Bitmap(Missing), Bitmap(Unsupported)]));
        assert!(p.calls.ends_with(&[
            Bitmap(GetBitmap(5, [10, 20])),
            Bitmap(Delivered(None, [10, 20])),
            Bitmap(GetBitmap(5, [10, 20])),
            Bitmap(Failed)
        ]));
    }
}
