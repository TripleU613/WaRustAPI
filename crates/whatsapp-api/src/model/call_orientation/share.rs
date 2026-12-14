//! Android 2.26.43.72 DmR.A0D screen sharing list branches.
use super::order::{self, Lists};
use serde::{Deserialize, Serialize};

/// Tile list before A00 extracts the sharer. Keys are stable anonymous ordinals.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// Includes the usual A0w focus for fallback and Auj local key.
    pub order: order::Input,
    /// A0K participant.
    pub sharer: u32,
    /// DmR.A0X.
    #[serde(default)]
    pub adjacent: bool,
    /// Keys with Eob.A0a, used for the additional exclusive tile.
    #[serde(default)]
    pub companions: std::collections::BTreeSet<u32>,
    /// Remote screen video snapshot.
    #[serde(default)]
    pub video: Video,
}

/// ParticipantInfo screen sharing predicates.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Video {
    /// isSsVideoDecodeStarted.
    pub started: bool,
    /// isSsVideoDecodePaused.
    pub decode_paused: bool,
    /// isSsVideoCodecPaused.
    pub codec_paused: bool,
}

/// Primary screen tile updates to Eob.A0x and A0y.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Screen {
    /// Decode has not started.
    pub waiting: bool,
    /// Decode not started, decode paused or codec paused.
    pub paused: bool,
}

/// Lists at publication, before rendering.
#[derive(Debug, Serialize)]
pub struct Output {
    /// Original position from DmR.A00.
    pub extracted: Option<usize>,
    /// Updates from 044a..049a, absent outside that branch.
    pub screen: Option<Screen>,
    /// Participant lists and optional publication effects.
    pub lists: Lists,
}

impl Input {
    /// Reinsert the participant representation separately from the screen tile.
    pub fn project(self) -> Result<Output, &'static str> {
        let Self {
            mut order,
            sharer,
            adjacent,
            companions,
            video,
        } = self;
        let local = order.local == Some(sharer);
        let extracted = order.tiles.iter().position(|t| t.key == sharer);
        // A0D 00d0..0114 and 0380: absent match or exclusive self uses normal routing.
        if extracted.is_none() || (local && order.exclusive) {
            return Ok(Output {
                extracted,
                screen: None,
                lists: order.project()?,
            });
        }
        let index = extracted.ok_or("missing share position")?;
        let tile = order.tiles.remove(index);
        let mut primary = vec![tile.clone()];
        let mut promoted = None;
        let screen = (!local && adjacent).then_some(Screen {
            waiting: !video.started,
            paused: !video.started || video.decode_paused || video.codec_paused,
        });
        if order.exclusive {
            // 03e6..0414 stops after the first companion.
            if let Some(other) = order.tiles.iter().find(|t| companions.contains(&t.key)) {
                primary.push(other.clone());
            }
            order.tiles.clear();
        } else {
            if local {
                order.tiles.insert(0, tile);
                if order.publish.as_ref().and_then(|p| p.target) == Some(sharer) {
                    promoted = Some(sharer);
                }
            } else {
                // 063c..0678 restores the original position, then A0H promotes self.
                order.tiles.insert(index, tile);
                if let Some(i) = order.tiles.iter().position(|t| Some(t.key) == order.local) {
                    let own = order.tiles.remove(i);
                    if order.duplicate {
                        promoted = Some(own.key);
                        primary.push(own.clone());
                    }
                    order.tiles.insert(0, own);
                }
            }
            // 0572 calls A0I without restoring previous slots, then A0F.
            order.rank(false)?;
            if order.promote
                && let Some(i) = order
                    .tiles
                    .iter()
                    .position(|t| order.marked.contains(&t.key))
            {
                let marked = order.tiles.remove(i);
                order.tiles.insert(0, marked);
            }
            // 05d2 also reaches 0628 before self is found. 05fc adjusts for removal.
            if adjacent
                && !local
                && let Some(i) = order.tiles.iter().position(|t| Some(t.key) == order.local)
                && let Some(j) = order.tiles.iter().position(|t| t.key == sharer)
                && j != i + 1
            {
                let remote = order.tiles.remove(j);
                order.tiles.insert(i + 1 - usize::from(j < i), remote);
            }
        }
        let publication = order
            .publish
            .map(|p| p.finish(&order.tiles, !order.exclusive, promoted));
        Ok(Output {
            extracted,
            screen,
            lists: Lists {
                primary,
                remaining: order.tiles,
                deferred: false,
                publication,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Input {
        serde_json::from_str(r#"{"order":{"local":1,"tiles":[{"key":2,"rank":1,"score":1},{"key":1,"rank":1,"score":1},{"key":3,"rank":1,"score":1}]},"sharer":3,"adjacent":true}"#).unwrap()
    }
    #[test]
    fn remote_follows_self() {
        let result = sample().project().unwrap();
        assert_eq!(result.extracted, Some(2));
        assert_eq!(result.lists.remaining[1].key, 3);
        assert!(result.screen.unwrap().waiting);
    }
    #[test]
    fn promoted_remote_moves_back_after_self() {
        let mut input = sample();
        input.order.promote = true;
        input.order.marked.insert(3);
        let result = input.project().unwrap();
        assert_eq!(result.lists.remaining[0].key, 1);
        assert_eq!(result.lists.remaining[1].key, 3);
    }
    #[test]
    fn exclusive_uses_one_companion() {
        let mut input = sample();
        input.companions = [1, 2].into();
        input.order.exclusive = true;
        let result = input.project().unwrap();
        assert_eq!(result.lists.primary[1].key, 2);
        assert!(result.lists.remaining.is_empty());
    }
}
