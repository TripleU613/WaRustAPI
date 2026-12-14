//! Android 2.26.43.72 T13.renderTexture, RQQ case 6, Seu.A02 and TB2 case 9.
use super::egl_surface::{Request, ResultCode};
use super::native_frame::Counters;
use serde::{Deserialize, Serialize};

/// Holder state at delivery, after any earlier pending message was replaced.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    /// T13.A0E.
    pub ready: bool,
    /// Seu.A00, zero after release.
    pub id: i32,
    /// Seu.A05 and A04.
    pub turns: [i32; 2],
    /// Swap result.
    pub swap: bool,
    /// Main handler accepted TB2(9).
    pub posted: bool,
}

/// Android Matrix operations applied to the SurfaceTexture transform.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Transform {
    /// Rotation around positive Z in degrees.
    pub degrees: i32,
    /// Subsequent translation in the rotated coordinate system.
    pub translate: [i32; 2],
}

impl Transform {
    /// Seu.A02 0032..00a2 uses signed Java remainder and positive-only translations.
    pub fn new([a, b]: [i32; 2]) -> Self {
        let turns = a.wrapping_add(b) % 4;
        Self {
            degrees: turns * 90,
            translate: match turns {
                1 => [0, -1],
                2 => [-1, -1],
                3 => [-1, 0],
                _ => [0, 0],
            },
        }
    }

    /// Postmultiply a column-major texture matrix by the rotation and translation.
    pub fn apply(self, mut matrix: [f32; 16]) -> [f32; 16] {
        let (sin, cos) = (self.degrees as f32).to_radians().sin_cos();
        for row in 0..4 {
            let (x, y) = (matrix[row], matrix[row + 4]);
            matrix[row] = x * cos + y * sin;
            matrix[row + 4] = y * cos - x * sin;
            matrix[row + 12] +=
                matrix[row] * self.translate[0] as f32 + matrix[row + 4] * self.translate[1] as f32;
        }
        matrix
    }
}

#[derive(Default)]
pub(super) struct Queue {
    update: bool,
    pending: Option<[i32; 2]>,
    captured: Option<usize>,
    holders: super::holder::Holders,
    notifications: usize,
}

impl Queue {
    pub(super) fn take_update(&mut self) -> bool {
        std::mem::take(&mut self.update) && self.holders.has_cached()
    }
    pub(super) fn cancel_frame(&mut self) {
        self.pending = None;
        self.captured = None;
    }
    pub(super) fn has_frame(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn release_cached(&mut self, accepted: bool) {
        self.holders.release_cached(accepted);
    }
    pub(super) fn drain_release(&mut self, calls: &mut Vec<Request>) {
        self.holders.drain(calls);
    }

    pub(super) fn holder(
        &mut self,
        action: super::holder::Action,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        use super::holder::Action;
        match action {
            Action::Create(id, d) => self.holders.create(id, d, calls),
            Action::Release(handle, released, accepted) => {
                self.holders.release(handle, released, accepted)
            }
            Action::Drain => self.holders.drain(calls),
            Action::Submit(handle, args, accepted) => {
                if self.holders.name(handle).is_none() {
                    return ResultCode::UnknownHolder;
                }
                let result = self.submit(args, accepted);
                self.captured = accepted.then_some(handle);
                result
            }
        }
    }

    pub(super) fn submit(&mut self, args: [i32; 2], accepted: bool) -> ResultCode {
        // T13 removes message 6 before attempting sendMessage, even on refusal.
        self.captured = None;
        self.pending = accepted.then_some(args);
        if accepted {
            ResultCode::Ok
        } else {
            ResultCode::TextureDiagnostic(-100)
        }
    }

    pub(super) fn deliver(
        &mut self,
        mut input: Delivery,
        surface: bool,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        let Some(args) = self.pending.take() else {
            return ResultCode::NoTexture;
        };
        if let Some(handle) = self.captured.take() {
            // RQQ reads the captured Seu object at delivery, even after A05 changes.
            input.id = self.holders.name(handle).unwrap_or_default();
        }
        self.update = true;
        if !surface || !input.ready {
            return ResultCode::TextureDiagnostic(-6);
        }
        // Seu returns false when released. RQQ 011e jumps directly to 024e.
        if input.id == 0 {
            return ResultCode::TextureDiagnostic(-7);
        }
        self.update = false;
        calls.push(Request::RenderTexture(
            input.id,
            args,
            Transform::new(input.turns),
        ));
        calls.push(Request::Swap);
        if !input.swap {
            return ResultCode::TextureDiagnostic(-3);
        }
        calls.push(Request::PostStarted);
        if input.posted {
            self.notifications += 1;
        }
        ResultCode::Ok
    }

    pub(super) fn notify(&mut self, counters: &mut Counters, calls: &mut Vec<Request>) {
        if self.notifications > 0 {
            self.notifications -= 1;
            counters.notify(calls);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn post_rotation_translation_and_java_remainder() {
        let mut m = [0.; 16];
        for i in [0, 5, 10, 15] {
            m[i] = 1.;
        }
        for (turn, [x, y]) in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]]
            .into_iter()
            .enumerate()
        {
            let out = Transform::new([turn as i32, 0]).apply(m);
            assert!((out[12] - x).abs() < 1e-5 && (out[13] - y).abs() < 1e-5);
        }
        assert_eq!(Transform::new([-1, 0]).translate, [0, 0]);
        assert_eq!(Transform::new([i32::MAX, 2]).degrees, -270);
    }

    #[test]
    fn rejected_replacement_also_discards_old_message() {
        let mut queue = Queue::default();
        queue.submit([1, 2], true);
        assert_eq!(
            queue.submit([3, 4], false),
            ResultCode::TextureDiagnostic(-100)
        );
        assert!(queue.pending.is_none());
    }
}
