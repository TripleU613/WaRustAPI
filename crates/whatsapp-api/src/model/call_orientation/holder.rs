//! Android 2.26.43.72 T13, TC2 case 30, RQQ case 7 and Seu.
use super::egl_surface::{Request, ResultCode};
use super::native_frame::Dispatch;
use serde::Deserialize;

/// Object handles are zero-based successful allocation ordinals, independent of GL names.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Generated texture name and handler dispatch observations.
    Create(i32, Dispatch),
    /// Holder, port released flag and sendMessage result.
    Release(Option<usize>, bool, bool),
    /// Deliver message 7 if present.
    Drain,
    /// Submit message 6 with a captured object, arguments and sendMessage result.
    Submit(usize, [i32; 2], bool),
}

#[derive(Default)]
pub(super) struct Holders {
    names: Vec<i32>,
    cached: Option<usize>,
    release: Option<Option<usize>>,
}

impl Holders {
    pub(super) fn has_cached(&self) -> bool {
        self.cached.is_some()
    }
    pub(super) fn release_cached(&mut self, accepted: bool) {
        self.release = accepted.then_some(self.cached);
    }

    pub(super) fn name(&self, handle: usize) -> Option<i32> {
        self.names.get(handle).copied()
    }

    pub(super) fn create(&mut self, id: i32, d: Dispatch, calls: &mut Vec<Request>) -> ResultCode {
        // T13.createSurfaceTexture checks A0O independently of A0J.
        if d.port_released {
            return ResultCode::Holder(None);
        }
        if !d.inline {
            calls.push(Request::Post);
            if !d.posted {
                return ResultCode::Holder(None);
            }
        }
        ResultCode::Holder(self.acquire(id, calls))
    }

    pub(super) fn cached_handle(&self) -> Option<usize> {
        self.cached
    }

    pub(super) fn acquire(&mut self, id: i32, calls: &mut Vec<Request>) -> Option<usize> {
        // TC2.call 003c..0050 reuses A05 before invoking Seu.A00.
        if self.cached.is_none() {
            // MPV.A00 target 0x8d65, Klu.A1F linear min/mag and clamp-to-edge S/T.
            calls.push(Request::GenerateTexture {
                target: 0x8d65,
                filter: 0x2601,
                wrap: 0x812f,
            });
            calls.push(Request::NewSurfaceTexture(id));
            if id == 0 {
                // Seu.A00 still invokes A01 for a zero texture name.
                calls.push(Request::ReleaseSurfaceTexture);
            } else {
                self.cached = Some(self.names.len());
                self.names.push(id);
            }
        }
        self.cached
    }

    pub(super) fn release(
        &mut self,
        handle: Option<usize>,
        released: bool,
        accepted: bool,
    ) -> ResultCode {
        if released {
            return ResultCode::Ok;
        }
        if handle.is_some_and(|h| self.name(h).is_none()) {
            return ResultCode::UnknownHolder;
        }
        // T13.releaseSurfaceTexture removes only pending message 7.
        self.release = accepted.then_some(handle);
        if accepted {
            ResultCode::Ok
        } else {
            ResultCode::TextureDiagnostic(-100)
        }
    }

    pub(super) fn drain(&mut self, calls: &mut Vec<Request>) -> ResultCode {
        let Some(Some(handle)) = self.release.take() else {
            return ResultCode::Ok;
        };
        // RQQ 00a2..00b8 clears A05 without comparing it to the delivered object.
        self.dispose(handle, calls);
        ResultCode::Ok
    }

    pub(super) fn dispose(&mut self, handle: usize, calls: &mut Vec<Request>) {
        calls.push(Request::ReleaseSurfaceTexture);
        let name = std::mem::take(&mut self.names[handle]);
        if name != 0 {
            calls.push(Request::DeleteTexture(name));
        }
        self.cached = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_release_clears_cache_without_deleting_a_recycled_name() {
        let mut state = Holders::default();
        let d = Dispatch {
            inline: true,
            posted: false,
            port_released: false,
        };
        let mut calls = Vec::new();
        assert_eq!(state.create(9, d, &mut calls), ResultCode::Holder(Some(0)));
        state.release(Some(0), false, true);
        state.drain(&mut calls);
        assert_eq!(state.create(9, d, &mut calls), ResultCode::Holder(Some(1)));
        calls.clear();
        state.release(Some(0), false, true);
        state.drain(&mut calls);
        assert_eq!(calls, [Request::ReleaseSurfaceTexture]);
        assert_eq!(state.name(1), Some(9));
        assert!(state.cached.is_none());
    }
}
