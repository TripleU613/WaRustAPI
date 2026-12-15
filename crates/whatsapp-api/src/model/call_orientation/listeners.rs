//! Android 2.26.43.72 T13 render listeners and window callback routing.
use super::egl_surface::{Request, window_messages::Pending};
use serde::Deserialize;
use std::collections::BTreeSet;

/// Callback identities are stable ordinals within the trace.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// T13.notifyWhenReady clears A08.
    NotifyWhenReady,
    /// addRenderListener.
    Add(u32),
    /// removeRenderListener.
    Remove(u32),
    /// A04 delegate presence.
    Delegate(bool),
    /// CKg surface ordinal, A02 result, A0L remote flag and A0K preview flag.
    Available(u32, i32, bool, bool),
    /// onSurfaceDestroyed ordinal, hasValidSurface result and A0L.
    Destroy(u32, bool, bool),
    /// onSurfaceSizeChanged ordinal, width and height.
    Size(u32, i32, i32),
    /// Explicit handler acceptance for the size replacement.
    SizePost(u32, i32, i32, bool),
    /// Weak referent collected while A0M remains non-null.
    Collected,
}

#[derive(Default)]
pub(super) struct Registry {
    pub(super) pending: std::collections::VecDeque<Pending>,
    members: BTreeSet<u32>,
    pub(super) delegate: bool,
    reference: bool,
    pub(super) window: Option<u32>,
    pub(super) dimensions: (i32, i32),
    pub(super) manager: Option<u32>,
    connected: Option<bool>,
}

impl Registry {
    pub(super) fn enqueue(&mut self, message: Pending, posted: bool) {
        // T13 removes all messages of this type before attempting sendMessage.
        self.pending
            .retain(|old| std::mem::discriminant(old) != std::mem::discriminant(&message));
        if posted {
            self.pending.push_back(message);
        }
    }
    pub(super) fn replace(&self, id: u32) -> bool {
        self.reference && self.window != Some(id) && !self.delegate
    }
    pub(super) fn finish(
        &mut self,
        id: u32,
        result: i32,
        remote: bool,
        preview: bool,
        calls: &mut Vec<Request>,
    ) {
        if result != 0 {
            calls.push(Request::WindowFailure(result));
            return;
        }
        if !self.connected.unwrap_or(false) {
            self.connected = Some(true);
            calls.push(Request::WindowConnected);
        } else if remote {
            calls.push(Request::WindowResumed);
        }
        self.window = Some(id);
        self.reference = true;
        calls.push(Request::WindowAvailable(true));
        if preview && !self.delegate {
            calls.push(Request::PostTextureCreation);
        }
    }

    pub(super) fn clear(&mut self, initial: bool) -> bool {
        self.members.clear();
        self.connected.replace(false).unwrap_or(initial)
    }

    pub(super) fn broadcast(&self, calls: &mut Vec<Request>) {
        if !self.members.is_empty() {
            // A04 visits every set member. Report cardinality without assuming iteration order.
            calls.push(Request::Broadcast(self.members.len()));
        }
    }

    pub(super) fn event(
        &mut self,
        event: Event,
        started: &mut bool,
        released: bool,
        calls: &mut Vec<Request>,
    ) {
        match event {
            Event::NotifyWhenReady => self.connected = Some(false),
            Event::Add(id) => {
                // T13 ignores Set.add's return and checks the weak wrapper, not get().
                self.members.insert(id);
                if *started && (self.reference || self.delegate) {
                    calls.push(Request::Immediate(id));
                }
            }
            Event::Remove(id) => {
                self.members.remove(&id);
            }
            Event::Delegate(value) => {
                self.delegate = value;
                self.manager = None;
            }
            Event::Collected => self.window = None,
            _ if released => {}
            Event::Available(id, result, remote, preview) => {
                // CKg 0010..0054: only a different existing window without a delegate forces removal.
                let replace = self.replace(id);
                calls.push(Request::SetupWindow(id, replace));
                *started = false;
                self.finish(id, result, remote, preview, calls);
            }
            Event::Destroy(id, valid, remote) if self.window == Some(id) => {
                self.dimensions = (0, 0);
                if self.delegate {
                    calls.push(Request::DelegateDestroy(id));
                } else if valid {
                    calls.push(Request::RemoveWindow);
                }
                self.window = None;
                self.reference = false;
                calls.push(Request::WindowAvailable(false));
                if remote {
                    calls.push(Request::WindowPaused);
                }
            }
            Event::Size(id, w, h) | Event::SizePost(id, w, h, _) if self.window == Some(id) => {
                if self.delegate {
                    calls.push(Request::DelegateSize(id, w, h));
                }
                // T13 writes A02 and A00 before attempting the post.
                self.dimensions = (w, h);
                // onSurfaceSizeChanged removes message 1 then submits replacement dimensions.
                self.enqueue(
                    Pending::Size(w, h),
                    !matches!(event, Event::SizePost(_, _, _, false)),
                );
                calls.push(Request::QueueSize(w, h));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_add_and_collected_reference_still_notify() {
        let mut registry = Registry::default();
        let mut started = false;
        let mut calls = Vec::new();
        registry.event(
            Event::Available(1, 0, true, false),
            &mut started,
            false,
            &mut calls,
        );
        started = true;
        calls.clear();
        for event in [
            Event::Add(2),
            Event::Collected,
            Event::Add(2),
            Event::Destroy(1, true, true),
        ] {
            registry.event(event, &mut started, false, &mut calls);
        }
        registry.broadcast(&mut calls);
        assert_eq!(
            calls,
            [
                Request::Immediate(2),
                Request::Immediate(2),
                Request::Broadcast(1)
            ]
        );
    }
}
