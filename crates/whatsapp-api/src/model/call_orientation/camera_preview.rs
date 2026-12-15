//! Android 2.26.43.72 Rjh view and wrapper lifecycle. See call-log.md.
use serde::{Deserialize, Serialize};
/// Preview bitmap observations.
#[path = "preview_bitmap.rs"]
pub mod bitmap;
/// Photo capture controller callbacks.
#[path = "photo_controller.rs"]
pub mod photo;

/// Each action selects Rjh for subsequent camera delegate calls.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Configure or advance the optional photo controller.
    Photo(photo::Input),
    /// Request a preview bitmap with observed platform inputs.
    Bitmap(bitmap::Request),
    /// Deliver a PixelCopy result by zero-based request ordinal.
    Copied(usize, i32),
    /// Select without registering a listener.
    Select,
    /// AA1 with a stable listener ordinal.
    Add(u32),
    /// CYI with a stable listener ordinal.
    Remove(u32),
    /// Request the current wrapper's Surface through MSu.A00.
    Resolve,
    /// Cic with view, ready window ordinal (if any), and measured dimensions.
    View(Option<View>, Option<u32>, [i32; 2]),
    /// Sr5.onSurfaceTextureAvailable, including repeated arrivals.
    Available(u32, [i32; 2]),
    /// Sr5 size or Sr2 holder change with window and dimensions.
    Changed(Source, [i32; 2]),
    /// Sr5 or Sr2 destruction, checked against the active wrapper.
    Destroyed(Source),
}

/// Stable Android view identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    /// TextureView.
    Texture(u32),
    /// SurfaceView.
    Surface(u32),
    /// View with no rendering callback.
    Other(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Borrowed native window identity.
pub enum Source {
    /// SurfaceTexture ordinal.
    Texture(u32),
    /// Surface ordinal.
    Surface(u32),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Call {
    Photo(photo::Event),
    Bitmap(bitmap::Event),
    View(u32, Option<View>),
    Bind(View),
    Unbind(View),
    Attached(u32, Source),
    Detached(u32, Source),
    Size(u32, Source, [i32; 2]),
    Materialize(Source),
    ReleaseSurface(Source),
    Dispose(Source),
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct State {
    #[serde(skip_serializing_if = "photo::Controller::unused")]
    controller: photo::Controller,
    #[serde(skip)]
    copies: Vec<Option<[i32; 2]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    view: Option<View>,
    listeners: Vec<u32>,
    source: Option<Source>,
    size: [i32; 2],
    owns_surface: bool,
    calls: Vec<Call>,
}

impl State {
    pub(super) fn apply(&mut self, action: Action) {
        match action {
            Action::Photo(input) => self.controller.apply(input, &mut self.calls),
            Action::Bitmap(request) => self.bitmap(request),
            Action::Copied(index, status) => self.copied(index, status),
            Action::Add(id) if !self.listeners.contains(&id) => {
                // SfL.A02 appends once. AA1 gates only the replay of CA8.
                self.listeners.push(id);
                if self.view.is_some() {
                    self.calls.push(Call::View(id, self.view));
                }
                if let Some(src) = self.source {
                    self.calls.push(Call::Attached(id, src));
                    if self.size.iter().all(|n| *n > 0) {
                        self.calls.push(Call::Size(id, src, self.size));
                    }
                }
            }
            Action::Remove(id) => self.listeners.retain(|i| *i != id),
            Action::Resolve => self.resolve(),
            Action::View(view, window, size) => self.set_view(view, window, size),
            Action::Available(id, size) => {
                // Sr5 case zero replaces even an identical texture without CA7.
                self.dispose(false);
                self.resize(Source::Texture(id), size);
            }
            Action::Changed(src, size)
                if matches!(src, Source::Surface(_)) || self.source == Some(src) =>
            {
                self.resize(src, size)
            }
            Action::Destroyed(src) => {
                if matches!(src, Source::Surface(_)) {
                    self.resolve();
                }
                if self.source == Some(src) {
                    self.dispose(true);
                }
            }
            _ => {}
        }
    }

    fn set_view(&mut self, view: Option<View>, window: Option<u32>, size: [i32; 2]) {
        if view == self.view {
            return;
        }
        // Rjh.A00 disconnects the old listener and drops A08, retaining A06/A05.
        if let Some(old @ (View::Surface(_) | View::Texture(_))) = self.view.take() {
            self.calls.push(Call::Unbind(old));
        }
        let previous = self.size;
        self.dispose(true);
        self.size = previous;
        self.view = view;
        self.calls
            .extend(self.listeners.iter().map(|&id| Call::View(id, view)));
        let Some(new @ (View::Texture(_) | View::Surface(_))) = view else {
            return;
        };
        self.calls.push(Call::Bind(new));
        // Cic invokes the initial callback only for a ready, positive frame.
        // Sr2.surfaceCreated case zero immediately returns.
        if let Some(id) = window
            && size.iter().all(|&n| n > 0)
        {
            let src = if matches!(new, View::Texture(_)) {
                Source::Texture(id)
            } else {
                Source::Surface(id)
            };
            self.resize(src, size);
        }
    }

    fn resolve(&mut self) {
        if let Some(src @ Source::Texture(_)) = self.source
            && !self.owns_surface
        {
            self.calls.push(Call::Materialize(src));
            self.owns_surface = true;
        }
    }

    fn dispose(&mut self, notify: bool) {
        if let Some(old) = self.source.take() {
            self.size = [0; 2];
            if notify {
                self.calls
                    .extend(self.listeners.iter().map(|&id| Call::Detached(id, old)));
            }
            // MSu.A01 never releases either borrowed input.
            if std::mem::take(&mut self.owns_surface) {
                self.calls.push(Call::ReleaseSurface(old));
            }
            self.calls.push(Call::Dispose(old));
        }
    }

    pub(super) fn clear(&mut self) {
        // CXA evaluates A00 even when no listener has used the wrapper.
        self.resolve();
        if self.source.is_some() {
            self.view = None;
            self.dispose(true);
        }
    }

    pub(super) fn resize(&mut self, src: Source, size: [i32; 2]) {
        let texture = matches!(src, Source::Texture(_));
        if !texture {
            // Cib compares against MSu.A00, unlike Cia's texture field.
            self.resolve();
        }
        if self.source != Some(src) {
            if texture && self.source.is_some() {
                self.view = None;
            }
            self.dispose(texture);
            self.source = Some(src);
            self.calls
                .extend(self.listeners.iter().map(|&id| Call::Attached(id, src)));
        }
        self.size = size;
        self.calls
            .extend(self.listeners.iter().map(|&id| Call::Size(id, src, size)));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Action::{Add, Changed, Destroyed, Remove, View},
        Call::{Attached, Bind, Detached, Dispose, Materialize, ReleaseSurface, Size, Unbind},
        Source::*,
        State,
    };

    #[test]
    fn surface_replacement_resolves_texture_without_detach() {
        let mut p = State::default();
        let t = Texture(2);
        let s = Surface(2);
        p.apply(Add(9));
        p.resize(t, [0, 4]);
        p.apply(Add(3));
        p.apply(Add(9));
        p.resize(s, [3, 4]);
        p.apply(Remove(9));
        p.clear();
        assert_eq!(
            p.calls,
            [
                Attached(9, t),
                Size(9, t, [0, 4]),
                Attached(3, t),
                Materialize(t),
                ReleaseSurface(t),
                Dispose(t),
                Attached(9, s),
                Attached(3, s),
                Size(9, s, [3, 4]),
                Size(3, s, [3, 4]),
                Detached(3, s),
                Dispose(s)
            ]
        );
    }

    #[test]
    fn texture_reuse_replays_size_and_clear_resolves_once() {
        let mut p = State::default();
        let t = Texture(1);
        let u = Texture(2);
        p.resize(t, [1, 2]);
        p.apply(Add(5));
        p.resize(t, [1, 2]);
        p.resize(u, [2, 1]);
        p.clear();
        p.clear();
        assert_eq!(
            p.calls,
            [
                Attached(5, t),
                Size(5, t, [1, 2]),
                Size(5, t, [1, 2]),
                Detached(5, t),
                Dispose(t),
                Attached(5, u),
                Size(5, u, [2, 1]),
                Materialize(u),
                Detached(5, u),
                ReleaseSurface(u),
                Dispose(u)
            ]
        );
    }

    #[test]
    fn view_replay_and_replacement_order() {
        let mut p = State::default();
        let view = super::View::Texture(3);
        let t = Texture(9);
        p.apply(View(Some(view), Some(9), [4, 5]));
        p.apply(Add(2));
        p.apply(View(Some(view), Some(8), [5, 6]));
        p.apply(Changed(Texture(8), [5, 6]));
        p.apply(Destroyed(Texture(8)));
        p.apply(View(None, None, [0, 0]));
        assert_eq!(
            p.calls,
            [
                Bind(view),
                super::Call::View(2, Some(view)),
                Attached(2, t),
                Size(2, t, [4, 5]),
                Unbind(view),
                Detached(2, t),
                Dispose(t),
                super::Call::View(2, None)
            ]
        );
        assert_eq!(p.size, [4, 5]);
    }

    #[test]
    fn holder_waits_for_positive_frame_and_survives_destruction() {
        let mut p = State::default();
        let view = super::View::Surface(4);
        p.apply(View(Some(view), Some(8), [0, 5]));
        assert_eq!(p.calls, [Bind(view)]);
        p.apply(Changed(Surface(8), [3, 5]));
        p.apply(Destroyed(Surface(7)));
        assert_eq!(p.source, Some(Surface(8)));
        p.apply(Destroyed(Surface(8)));
        assert_eq!(p.source, None);
        assert_eq!(p.view, Some(view));
        assert_eq!(p.size, [0, 0]);
    }
}
