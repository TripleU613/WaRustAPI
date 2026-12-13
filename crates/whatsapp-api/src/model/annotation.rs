//! Private Android image and video annotations.
use super::message::{Degrees, ForwardedChannel};
use serde::{Deserialize, Serialize};

/// Finite coordinates in sender order. Android does not clamp these to the unit square.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "[f64;2]")]
pub struct Point([f64; 2]);
impl Point {
    /// Original horizontal and vertical coordinates.
    pub fn coordinates(self) -> [f64; 2] {
        self.0
    }
}
impl TryFrom<[f64; 2]> for Point {
    type Error = &'static str;
    fn try_from(xy: [f64; 2]) -> Result<Self, Self::Error> {
        if xy.iter().all(|n| n.is_finite()) {
            Ok(Self(xy))
        } else {
            Err("non-finite annotation point")
        }
    }
}
// Construction and deserialization exclude NaN.
impl Eq for Point {}

/// Android status link rendering category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkStyle {
    /// Preview.
    Preview,
    /// Truncated text.
    Truncated,
    /// Full URL.
    FullUrl,
}

/// A sender-provided region on a media attachment.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    /// Polygon in wire order.
    pub points: Vec<Point>,
    /// Untrusted presentation hint. Never grants permission to open a link.
    pub skip_confirmation: bool,
    /// Inert display data.
    pub action: Action,
}

/// Annotation data, excluding original messages, credentials and artwork selectors.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Location label.
    Location {
        /// Latitude in degrees.
        latitude: Degrees<90>,
        /// Longitude in degrees.
        longitude: Degrees<180>,
        /// Sender-provided place name.
        name: String,
    },
    /// Newsletter post.
    Channel(ForwardedChannel),
    /// A reference to embedded content. The nested message stays private.
    Reference {
        /// Unverified sender-supplied ID.
        stanza_id: Option<String>,
        /// Sender link presentation hint.
        style: Option<LinkStyle>,
    },
    /// Music credit and timing hints.
    Music {
        /// Music content identifier.
        media_id: String,
        /// Song identifier.
        song_id: String,
        /// Declared author.
        author: String,
        /// Track title.
        title: String,
        /// Artist attribution.
        artist: String,
        /// Explicit content marker.
        explicit: bool,
        /// Offset into the track.
        song_start_ms: i64,
        /// Offset into the media.
        content_start_ms: i64,
        /// Overlap duration.
        overlap_ms: i64,
    },
    /// Inert wire data for a link action.
    Link {
        /// Link label.
        title: String,
        /// Unverified link target. Never followed by the reader.
        tap_url: String,
    },
}
impl std::fmt::Debug for Annotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Annotation([redacted])")
    }
}
impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Action([redacted])")
    }
}
impl std::fmt::Debug for Point {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Point([redacted])")
    }
}
