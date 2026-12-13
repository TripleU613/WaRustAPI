//! Local display of accepted text and caption revisions in one journal snapshot.
use super::{ConsumerId, EventCursor, ReadTx, SyncEvent};
use crate::{
    Error, Result,
    model::{
        ids::ChatId,
        message::{Direction, MediaKind, MessageChange, MessageContent, MessageKey},
        time::Timestamp,
    },
};

/// The current display value. Absence of a caption differs from an empty caption.
/// Contains private content and deliberately has no serialization implementation.
pub struct MessageRevision {
    /// Original stanza time, unaffected by later edit times.
    pub sent_at: Option<Timestamp>,
    /// Cursor of the original message or its latest accepted edit.
    pub cursor: EventCursor,
    /// Number of matching committed edit events after the original.
    pub edits: u64,
    /// None for ordinary text.
    pub media: Option<MediaKind>,
    /// Text or optional caption. This does not grant access to the underlying media.
    pub display: Option<String>,
}

impl std::fmt::Debug for MessageRevision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MessageRevision([redacted])")
    }
}

fn display(content: MessageContent) -> Option<(Option<MediaKind>, Option<String>)> {
    match content {
        MessageContent::Text { body, .. } => Some((None, Some(body))),
        MessageContent::Media {
            reference, caption, ..
        } if !reference.spoiler
            && matches!(
                reference.kind,
                MediaKind::Image | MediaKind::Video | MediaKind::Document
            ) =>
        {
            Some((Some(reference.kind), caption))
        }
        _ => None,
    }
}

// Ayo.A0S (2.26.37.71) uses the authenticated parent namespace. Match the
// same group author across devices. Never guess a missing incoming author.
fn same_parent(key: &MessageKey, other: &MessageKey) -> Option<bool> {
    if key.id != other.id || key.chat != other.chat || key.direction != other.direction {
        return Some(false);
    }
    if key.direction == Direction::Incoming && matches!(key.chat, ChatId::Group(_)) {
        return Some(
            key.sender.as_ref()?.to_jid().to_non_ad()
                == other.sender.as_ref()?.to_jid().to_non_ad(),
        );
    }
    Some(true)
}

impl MessageRevision {
    /// Resolve a retained NewMessage cursor through the head of this read transaction.
    /// Reads 64 events per page without creating or advancing a consumer.
    /// A trimmed cursor propagates the journal error. Unsupported, ambiguous,
    /// disappearing, view-once and terminal messages have no display value.
    pub fn read(tx: &ReadTx<'_>, original: EventCursor) -> Result<Option<Self>> {
        let before = original
            .0
            .checked_sub(1)
            .ok_or_else(|| Error::invalid("revision", "expected a positive message cursor"))?;
        let reader = ConsumerId::new("message-revision")?;
        let Some(first) = tx
            .read_events(&reader, EventCursor(before), 1)?
            .events
            .pop()
        else {
            return Ok(None);
        };
        if first.cursor != original || first.account_generation != tx.generation() {
            return Ok(None);
        }
        let SyncEvent::NewMessage(parent) = first.event else {
            return Ok(None);
        };
        let key = parent.key;
        if matches!(key.chat, ChatId::Broadcast(_))
            || parent.ephemerality.view_once
            || parent
                .ephemerality
                .expiration_seconds
                .is_some_and(|ttl| ttl > 0)
            || same_parent(&key, &key).is_none()
        {
            return Ok(None);
        }
        let Some((media, text)) = display(parent.content) else {
            return Ok(None);
        };
        let mut result = Self {
            sent_at: parent.server_timestamp,
            cursor: original,
            edits: 0,
            media,
            display: text,
        };
        let mut after = original;
        let head = tx.journal_head()?;
        while after < head {
            let batch = tx.read_events(&reader, after, 64)?;
            if batch.events.is_empty() {
                return Ok(None);
            }
            for event in batch.events {
                if event.cursor != after.next() || event.account_generation != tx.generation() {
                    return Ok(None);
                }
                after = event.cursor;
                let target = match &event.event {
                    SyncEvent::NewMessage(message) => &message.key,
                    other => match super::invalidated_parent(other) {
                        Some(key) => key,
                        None => continue,
                    },
                };
                match same_parent(&key, target) {
                    Some(false) => continue,
                    None => return Ok(None),
                    Some(true) => {}
                }
                // 152.A00/A03 (2.26.37.71) check kind, terminal state and
                // sender edit time on admission. Stanza time cannot order edits.
                let SyncEvent::MessageUpdated(update) = event.event else {
                    return Ok(None);
                };
                let MessageChange::Edited(replacement) = update.change else {
                    return Ok(None);
                };
                let Some((kind, text)) = display(*replacement) else {
                    return Ok(None);
                };
                if kind != media {
                    return Ok(None);
                }
                result.display = text;
                result.edits += 1;
                result.cursor = after;
            }
        }
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ids::{DeviceAddress, MessageId},
        jid::Jid,
        message::{MediaReference, Message, MessageUpdate},
    };
    use crate::store::{MasterKey, tests::temp_store};

    fn text(value: &str) -> MessageContent {
        MessageContent::Text {
            body: value.into(),
            quoted: None,
            style: Default::default(),
        }
    }

    fn parent() -> Message {
        Message {
            key: MessageKey {
                chat: ChatId::from_jid(&Jid::parse("15550000000@s.whatsapp.net").unwrap()).unwrap(),
                sender: None,
                direction: Direction::Incoming,
                id: MessageId::new("TEST").unwrap(),
            },
            content: text("original"),
            observed_at: Timestamp(101),
            server_timestamp: Some(Timestamp(100)),
            pending_album: None,
            media_display: None,
            sticker_display: None,
            status_context: None,
            status_preview: None,
            selected_text: None,
            feature_eligibilities: None,
            forwarding: None,
            quoted_question: None,
            quoted_call: None,
            quoted_status: None,
            ephemerality: Default::default(),
        }
    }

    fn edit(key: &MessageKey, content: MessageContent, time: i64) -> SyncEvent {
        SyncEvent::MessageUpdated(MessageUpdate {
            key: key.clone(),
            server_timestamp: Some(Timestamp(time)),
            change: MessageChange::Edited(Box::new(content)),
        })
    }

    #[test]
    fn revisions_follow_commit_order_across_pages_and_stop_at_deletion() {
        let (_dir, s) = temp_store(MasterKey::from_bytes([33; 32]));
        let m = parent();
        let key = m.key.clone();
        let original = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
        let read = || s.read(|tx| MessageRevision::read(tx, original)).unwrap();
        assert_eq!(read().unwrap().edits, 0);
        let first = s.append_event(edit(&key, text("one"), 500)).unwrap().cursor;
        s.write(|tx| {
            let mut other = key.clone();
            other.direction = Direction::Outgoing;
            for _ in 0..65 {
                tx.append_event(SyncEvent::MessageDeleted(other.clone()))?;
            }
            Ok(())
        })
        .unwrap();
        let last = s.append_event(edit(&key, text("two"), 400)).unwrap().cursor;
        let r = read().unwrap();
        assert_eq!(r.display.as_deref(), Some("two"));
        assert_eq!(
            (r.sent_at, r.edits, r.cursor),
            (Some(Timestamp(100)), 2, last)
        );
        assert_eq!(format!("{r:?}"), "MessageRevision([redacted])");
        assert_eq!(s.journal_head().unwrap(), last);
        assert_eq!(
            s.consumer_cursor(&ConsumerId::new("message-revision").unwrap())
                .unwrap(),
            EventCursor::START
        );
        assert!(
            s.read(|tx| MessageRevision::read(tx, first))
                .unwrap()
                .is_none()
        );
        s.append_event(SyncEvent::MessageDeleted(key.clone()))
            .unwrap();
        s.append_event(edit(&key, text("late"), 600)).unwrap();
        assert!(read().is_none());
        s.write(|tx| tx.trim_events(original)).unwrap();
        assert!(matches!(
            s.read(|tx| MessageRevision::read(tx, original)),
            Err(Error::Storage(
                crate::store::StoreError::CursorExpired { .. }
            ))
        ));
    }

    #[test]
    fn group_revisions_separate_authors_and_respect_revocation() {
        let (_dir, s) = temp_store(MasterKey::from_bytes([34; 32]));
        let address = |v| DeviceAddress::from_jid(&Jid::parse(v).unwrap()).unwrap();
        let mut m = parent();
        m.key.chat = ChatId::from_jid(&Jid::parse("120363000000000001@g.us").unwrap()).unwrap();
        m.key.sender = Some(address("222222222222222:3@lid"));
        let mut key = m.key.clone();
        let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
        let read = || s.read(|tx| MessageRevision::read(tx, start)).unwrap();
        key.sender = Some(address("333333333333333@lid"));
        s.append_event(SyncEvent::MessageDeleted(key.clone()))
            .unwrap();
        key.sender = Some(address("222222222222222:2@lid"));
        s.append_event(edit(&key, text("next"), 200)).unwrap();
        assert_eq!(read().unwrap().display.as_deref(), Some("next"));
        s.append_event(SyncEvent::MessageUpdated(MessageUpdate {
            key,
            server_timestamp: None,
            change: MessageChange::Revoked {
                by: address("222222222222222@lid"),
            },
        }))
        .unwrap();
        assert!(read().is_none());
    }

    #[test]
    fn captions_preserve_absence_and_reject_kind_changes() {
        let (_dir, s) = temp_store(MasterKey::from_bytes([35; 32]));
        let media = |caption| MessageContent::Media {
            reference: MediaReference {
                spoiler: false,
                album: None,
                sealed: Default::default(),
                kind: MediaKind::Image,
                mime_type: "image/png".into(),
                length: None,
            },
            caption,
            file_name: None,
            quoted: None,
        };
        let mut m = parent();
        m.content = media(Some("before".into()));
        let key = m.key.clone();
        let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
        let read = || s.read(|tx| MessageRevision::read(tx, start)).unwrap();
        for caption in [Some(String::new()), None] {
            s.append_event(edit(&key, media(caption.clone()), 200))
                .unwrap();
            let result = read().unwrap();
            assert_eq!(result.media, Some(MediaKind::Image));
            assert_eq!(result.display, caption);
        }
        s.append_event(edit(&key, text("wrong kind"), 300)).unwrap();
        assert!(read().is_none());
    }

    #[test]
    fn protected_duplicate_and_old_generation_parents_are_unavailable() {
        let (_dir, s) = temp_store(MasterKey::from_bytes([36; 32]));
        for mode in 0..4 {
            let mut m = parent();
            m.key.id = MessageId::new(format!("ID{mode}")).unwrap();
            m.ephemerality.view_once = mode == 0;
            m.ephemerality.expiration_seconds = (mode == 1).then_some(60);
            let e = SyncEvent::NewMessage(m);
            let start = s.append_event(e.clone()).unwrap().cursor;
            if mode == 2 {
                s.append_event(e).unwrap();
            }
            if mode == 3 {
                s.write(|tx| tx.bump_generation()).unwrap();
            }
            assert!(
                s.read(|tx| MessageRevision::read(tx, start))
                    .unwrap()
                    .is_none()
            );
        }
    }
}
