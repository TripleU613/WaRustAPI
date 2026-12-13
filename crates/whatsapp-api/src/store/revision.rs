//! Local display of accepted text, caption and poll question revisions in one journal snapshot.
use super::{ConsumerId, EventCursor, ReadTx, SyncEvent};
use crate::{
    Error, Result,
    model::{
        ids::ChatId,
        message::{Direction, MediaKind, MessageChange, MessageContent, MessageKey},
        time::Timestamp,
    },
};

/// Content-free counts for a retained album. Sender declarations are excluded.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct AlbumSummary {
    /// Visible image members.
    pub images: usize,
    /// Visible video members.
    pub videos: usize,
    /// Visible members whose caption came from a replacement event.
    pub edited_captions: usize,
    /// Distinct eligible members revoked and not subsequently deleted locally.
    pub revoked: usize,
}

impl AlbumSummary {
    /// Scan one read snapshot, including pending children before the header.
    /// Trimmed history returns a cursor error instead of partial counts.
    pub fn read(tx: &ReadTx<'_>, cursor: EventCursor) -> Result<Option<Self>> {
        use crate::model::album::AlbumView;
        let Some((header, rows, revoked)) = attachment_history(tx, cursor, AttachmentKind::Album)?
        else {
            return Ok(None);
        };
        let Some(members) = AlbumView::current_members(&header, &rows) else {
            return Ok(None);
        };
        let mut summary = Self {
            revoked,
            ..Self::default()
        };
        for member in members {
            if let MessageContent::Media { reference, .. } = &member.content {
                match reference.kind {
                    MediaKind::Image => summary.images += 1,
                    MediaKind::Video => summary.videos += 1,
                    _ => continue,
                }
                summary.edited_captions +=
                    usize::from(matches!(member, std::borrow::Cow::Owned(_)));
            }
        }
        Ok(Some(summary))
    }
}

/// Local image-poll associations. No option labels or file digests.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct PollImageSummary {
    /// Original option count.
    pub options: usize,
    /// Options with a surviving matching image.
    pub matched: usize,
    /// Distinct matched messages. Several options can share an image.
    pub attachments: usize,
}

impl PollImageSummary {
    /// Evaluate the retained image poll and its complete journal in one snapshot.
    pub fn read(tx: &ReadTx<'_>, cursor: EventCursor) -> Result<Option<Self>> {
        use crate::model::poll_results::AndroidPoll;
        let Some((header, rows, _)) = attachment_history(tx, cursor, AttachmentKind::Poll)? else {
            return Ok(None);
        };
        let Some(slots) = AndroidPoll::images_from_journal(&header, &rows) else {
            return Ok(None);
        };
        // Android 2.26.43.72 18f.A14 0034..009c searches independently
        // for each option. Slot count and distinct attachment count can differ.
        let attachments = slots
            .iter()
            .flatten()
            .map(|m| &m.key.id)
            .collect::<std::collections::HashSet<_>>()
            .len();
        Ok(Some(Self {
            options: slots.len(),
            matched: slots.iter().flatten().count(),
            attachments,
        }))
    }
}

enum AttachmentKind {
    Album,
    Poll,
}

enum Removal {
    Deleted,
    Revoked { linked: bool },
}

fn attachment_history(
    tx: &ReadTx<'_>,
    cursor: EventCursor,
    kind: AttachmentKind,
) -> Result<Option<(super::EventEnvelope, Vec<super::EventEnvelope>, usize)>> {
    use crate::model::album::{belongs, same_author};
    use std::collections::HashMap;
    let reader = ConsumerId::new("attachment-inspection")?;
    let before = cursor
        .0
        .checked_sub(1)
        .ok_or_else(|| Error::invalid("attachment", "expected a positive header cursor"))?;
    let Some(header) = tx
        .read_events(&reader, EventCursor(before), 1)?
        .events
        .pop()
    else {
        return Ok(None);
    };
    let SyncEvent::NewMessage(root) = &header.event else {
        return Ok(None);
    };
    let supported = match (&kind, &root.content) {
        (AttachmentKind::Album, MessageContent::Album { .. }) => true,
        (AttachmentKind::Poll, MessageContent::AndroidPoll { poll, .. }) => {
            poll.images && poll.end_time_ms.is_none_or(|t| t == 0)
        }
        _ => false,
    };
    if header.cursor != cursor
        || header.account_generation != tx.generation()
        || !supported
        || root.ephemerality.view_once
        || root.ephemerality.expiration_seconds.is_some()
        || same_parent(&root.key, &root.key).is_none()
    {
        return Ok(None);
    }
    let mut after = EventCursor::START;
    let mut removed = HashMap::new();
    let mut children = HashMap::new();
    let mut duplicate = false;
    loop {
        let batch = tx.read_events(&reader, after, 64)?;
        for row in batch.events {
            if row.account_generation != header.account_generation
                || row.account_id != header.account_id
            {
                continue;
            }
            let (key, deleted) = match &row.event {
                SyncEvent::ChatCleared { chat, .. } if chat == &root.key.chat => {
                    if row.cursor >= cursor {
                        return Ok(None);
                    }
                    removed.clear();
                    children.clear();
                    duplicate = false;
                    continue;
                }
                SyncEvent::NewMessage(m) if same_author(&root.key, &m.key) => {
                    if m.key.id == root.key.id {
                        duplicate |= row.cursor != cursor;
                        continue;
                    }
                    let earlier = row.cursor < cursor;
                    let linked = match (&kind, &m.content) {
                        (AttachmentKind::Album, _) => belongs(root, m, earlier),
                        (AttachmentKind::Poll, MessageContent::PollOptionImage { image, .. }) => {
                            image.belongs_to(&root.key.id, earlier)
                                && !m.ephemerality.view_once
                                && m.ephemerality.expiration_seconds.is_none()
                        }
                        _ => false,
                    };
                    if linked && let Some(removal) = removed.get_mut(&m.key.id) {
                        // A late original confirms membership without restoring content.
                        if let Removal::Revoked { linked } = removal {
                            *linked = true;
                        }
                    } else if linked {
                        children.entry(m.key.id.clone()).or_insert((row, None));
                    }
                    continue;
                }
                SyncEvent::MessageDeleted(key) if same_author(&root.key, key) => (key, true),
                SyncEvent::MessageUpdated(u) if same_author(&root.key, &u.key) => match &u.change {
                    MessageChange::Revoked { .. } => (&u.key, false),
                    MessageChange::Edited(_) => {
                        if u.key.id == root.key.id && row.cursor > cursor {
                            return Ok(None);
                        }
                        if let Some((_, latest)) = children.get_mut(&u.key.id) {
                            *latest = Some(row);
                        }
                        continue;
                    }
                    _ => continue,
                },
                _ => continue,
            };
            // 18i.A0w distinguishes revoked members. Keep only membership
            // evidence after removal, never the child or its last caption.
            let linked = children.remove(&key.id).is_some();
            if deleted {
                removed.insert(key.id.clone(), Removal::Deleted);
            } else {
                removed
                    .entry(key.id.clone())
                    .or_insert(Removal::Revoked { linked });
            }
        }
        if !batch.has_more {
            break;
        }
        after = batch.ack_cursor;
    }
    if duplicate || removed.contains_key(&root.key.id) {
        return Ok(None);
    }
    // Both projections use the original unsigned cursor for ordering.
    let rows = children
        .into_values()
        .flat_map(|(child, edit)| std::iter::once(child).chain(edit))
        .collect();
    let revoked = removed
        .values()
        .filter(|r| matches!(r, Removal::Revoked { linked: true }))
        .count();
    Ok(Some((header, rows, revoked)))
}

/// The current display value. Absence of a caption differs from an empty caption.
/// Contains private content and deliberately has no serialization implementation.
pub struct MessageRevision {
    /// Original stanza time, unaffected by later edit times.
    pub sent_at: Option<Timestamp>,
    /// Cursor of the original message or its latest accepted edit.
    pub cursor: EventCursor,
    /// Number of matching committed edit events after the original.
    pub edits: u64,
    /// True only for an ordinary text poll question. No options or votes are returned.
    pub poll_question: bool,
    /// None for ordinary text and poll questions.
    pub media: Option<MediaKind>,
    /// Text, poll question or optional caption. This does not grant access to the underlying media.
    pub display: Option<String>,
}

impl std::fmt::Debug for MessageRevision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MessageRevision([redacted])")
    }
}

fn display(content: &MessageContent) -> Option<(Option<MediaKind>, Option<String>)> {
    match content {
        MessageContent::Text { body, .. } => Some((None, Some(body.clone()))),
        MessageContent::Media {
            reference, caption, ..
        } if !reference.spoiler
            && matches!(
                reference.kind,
                MediaKind::Image | MediaKind::Video | MediaKind::Document
            ) =>
        {
            Some((Some(reference.kind), caption.clone()))
        }
        _ => None,
    }
}

fn question(content: &MessageContent) -> Option<String> {
    match content {
        MessageContent::Poll { name, .. } => Some(name.clone()),
        MessageContent::AndroidPoll { poll, .. } => Some(poll.name.clone()),
        _ => None,
    }
}

// Ayo.A0S (2.26.37.71) uses the authenticated parent namespace. Match the
// same group author across devices. Never guess a missing incoming author.
fn same_parent(key: &MessageKey, other: &MessageKey) -> Option<bool> {
    if key.id != other.id || key.chat != other.chat || key.direction != other.direction {
        return Some(false);
    }
    if key.direction == Direction::Incoming
        && matches!(key.chat, ChatId::Group(_) | ChatId::Broadcast(_))
    {
        return Some(
            key.sender.as_ref()?.to_jid().to_non_ad()
                == other.sender.as_ref()?.to_jid().to_non_ad(),
        );
    }
    Some(true)
}

// Keep only the selected page's candidates. A later clear removes all earlier
// candidates for its chat, while an ordinary removal also checks the author.
// Android 2.26.43.72 Ev6.A01 distinguishes status posters. Sender aliases
// must already have been resolved by the event producer.
#[derive(Default)]
struct DisplayPage<'a> {
    by_id:
        std::collections::HashMap<&'a crate::model::ids::MessageId, Vec<(usize, &'a MessageKey)>>,
}

impl DisplayPage<'_> {
    fn observe(&mut self, event: &SyncEvent) {
        if let SyncEvent::ChatCleared { chat, .. } = event {
            self.by_id.retain(|_, rows| {
                rows.retain(|(_, key)| &key.chat != chat);
                !rows.is_empty()
            });
        } else if let Some(target) = super::invalidated_parent(event)
            && let Some(rows) = self.by_id.get_mut(&target.id)
        {
            // A missing author cannot safely disambiguate a group or status.
            rows.retain(|(_, key)| same_parent(key, target) == Some(false));
            if rows.is_empty() {
                self.by_id.remove(&target.id);
            }
        }
    }
}

impl ReadTx<'_> {
    // Preserve the raw page boundary for diagnostics. Never expose this
    // filtered batch as an acknowledgement position to a consumer.
    pub(crate) fn display_page(
        &self,
        reader: &ConsumerId,
        after: EventCursor,
        limit: u32,
        mut select: impl FnMut(
            &crate::sync::EventEnvelope,
            &crate::model::message::Message,
        ) -> Result<bool>,
    ) -> Result<(crate::sync::EventBatch, usize)> {
        if limit == 0 {
            return Err(Error::invalid("limit", "must be positive"));
        }
        let mut page = self.read_events(reader, after, limit)?;
        let count = page.events.len();
        let mut pending = DisplayPage::default();
        for (index, row) in page.events.iter().enumerate() {
            if row.account_generation != self.generation()
                || row.account_id != *self.store.account_id()
            {
                continue;
            }
            if let SyncEvent::NewMessage(message) = &row.event {
                if !message.ephemerality.view_once && select(row, message)? {
                    pending
                        .by_id
                        .entry(&message.key.id)
                        .or_default()
                        .push((index, &message.key));
                }
            } else {
                pending.observe(&row.event);
            }
        }
        let mut cursor = page.ack_cursor;
        let mut more = page.has_more;
        while more && !pending.by_id.is_empty() {
            let next = self.read_events(reader, cursor, 64)?;
            if next.ack_cursor <= cursor {
                return Err(Error::invalid("journal", "display scan did not advance"));
            }
            for row in next.events {
                if row.account_generation == self.generation() {
                    pending.observe(&row.event);
                }
            }
            more = next.has_more;
            cursor = next.ack_cursor;
        }
        let mut visible = vec![false; count];
        for (index, _) in pending.by_id.into_values().flatten() {
            visible[index] = true;
        }
        let mut keep = visible.into_iter();
        page.events.retain(|_| keep.next().unwrap_or(false));
        Ok((page, count))
    }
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
        let key = &parent.key;
        if matches!(key.chat, ChatId::Broadcast(_))
            || parent.ephemerality.view_once
            || parent
                .ephemerality
                .expiration_seconds
                .is_some_and(|ttl| ttl > 0)
            || same_parent(key, key).is_none()
        {
            return Ok(None);
        }
        let mut ballot = super::poll::VisibleBallot::for_question(tx, &parent)?;
        let (media, text) = match &parent.content {
            MessageContent::Poll { .. } | MessageContent::AndroidPoll { .. } => {
                if ballot.is_none() {
                    return Ok(None);
                }
                (None, question(&parent.content))
            }
            other => {
                let Some(value) = display(other) else {
                    return Ok(None);
                };
                value
            }
        };
        let mut result = Self {
            sent_at: parent.server_timestamp,
            cursor: original,
            edits: 0,
            poll_question: ballot.is_some(),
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
                    // Clear is terminal for this parent even if later edits
                    // survive in the append-only journal.
                    SyncEvent::ChatCleared { chat, .. } if chat == &key.chat => return Ok(None),
                    SyncEvent::NewMessage(message) => &message.key,
                    other => match super::invalidated_parent(other) {
                        Some(key) => key,
                        None => continue,
                    },
                };
                match same_parent(key, target) {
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
                result.display = if let Some(ballot) = &mut ballot {
                    // Use the same exact author and ordered subsequence checks
                    // as the tally. Android 2.26.43.72 16C.A00 0ba4..0c16.
                    if &update.key != key || !ballot.apply(&parent.content, &replacement) {
                        return Ok(None);
                    }
                    question(&replacement)
                } else {
                    let Some((kind, text)) = display(&replacement) else {
                        return Ok(None);
                    };
                    if kind != media {
                        return Ok(None);
                    }
                    text
                };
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
    fn chat_clear_invalidates_older_revisions_in_that_chat_only() {
        let (_dir, s) = temp_store(MasterKey::from_bytes([37; 32]));
        let first = parent();
        let key = first.key.clone();
        let start = s.append_event(SyncEvent::NewMessage(first)).unwrap().cursor;
        let inspect = |cursor| s.read(|tx| MessageRevision::read(tx, cursor)).unwrap();
        let clear = |chat| SyncEvent::ChatCleared {
            chat,
            cleared_at: Timestamp(50),
        };
        let other = ChatId::from_jid(&Jid::parse("222222222222222@lid").unwrap()).unwrap();
        s.append_event(clear(other)).unwrap();
        assert_eq!(inspect(start).unwrap().display.as_deref(), Some("original"));
        s.append_event(clear(key.chat.clone())).unwrap();
        s.append_event(edit(&key, text("late"), 500)).unwrap();
        assert!(inspect(start).is_none());
        let mut next = parent();
        next.key.id = MessageId::new("AFTER").unwrap();
        let cursor = s.append_event(SyncEvent::NewMessage(next)).unwrap().cursor;
        assert_eq!(
            inspect(cursor).unwrap().display.as_deref(),
            Some("original")
        );
    }

    fn poll(name: &str, labels: &[&str], android: bool) -> MessageContent {
        use crate::model::poll_results::{AndroidPoll, AndroidPollOption};
        if android {
            MessageContent::AndroidPoll {
                poll: Box::new(AndroidPoll {
                    version: 6,
                    name: name.into(),
                    options: labels
                        .iter()
                        .map(|s| AndroidPollOption {
                            name: (*s).into(),
                            hash: None,
                            correct: false,
                        })
                        .collect(),
                    selectable_count: 1,
                    images: false,
                    quiz: false,
                    end_time_ms: None,
                    hide_participant_name: None,
                    allow_add_option: None,
                }),
                quoted: None,
            }
        } else {
            MessageContent::Poll {
                name: name.into(),
                options: labels.iter().map(|s| (*s).into()).collect(),
                selectable_count: 1,
            }
        }
    }

    #[test]
    fn question_replay_preserves_order_and_rejects_restored_options() {
        for android in [false, true] {
            let (_dir, s) = temp_store(MasterKey::from_bytes([38; 32]));
            let mut m = parent();
            m.content = poll("before", &["A", "B", "C"], android);
            let key = m.key.clone();
            let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
            let inspect = || s.read(|tx| MessageRevision::read(tx, start)).unwrap();
            assert_eq!(inspect().unwrap().display.as_deref(), Some("before"));
            let changed = poll("after", &["A", "C"], android);
            let last = s.append_event(edit(&key, changed, 101)).unwrap().cursor;
            let result = inspect().unwrap();
            assert!(result.poll_question);
            assert_eq!(result.display.as_deref(), Some("after"));
            assert_eq!((result.cursor, result.edits), (last, 1));
            s.append_event(edit(&key, poll("restore", &["A", "B", "C"], android), 102))
                .unwrap();
            assert!(inspect().is_none());
        }
    }

    #[test]
    fn question_replay_excludes_hidden_quiz_image_and_invalid_edits() {
        for mode in 0..7 {
            let (_dir, s) = temp_store(MasterKey::from_bytes([39; 32]));
            let mut m = parent();
            m.content = poll("before", &["A", "B", "C"], true);
            let MessageContent::AndroidPoll { poll: original, .. } = &mut m.content else {
                unreachable!()
            };
            original.quiz = mode == 0;
            original.images = mode == 1;
            original.hide_participant_name = (mode == 2).then_some(true);
            let key = m.key.clone();
            let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
            let change = match mode {
                3 => Some(poll("reordered", &["B", "A"], true)),
                4 => Some(poll("short", &["A"], true)),
                5 => Some(poll("different", &["A", "B"], false)),
                6 => Some(text("text")),
                _ => None,
            };
            if let Some(replacement) = change {
                s.append_event(edit(&key, replacement, 500)).unwrap();
            }
            assert!(
                s.read(|tx| MessageRevision::read(tx, start))
                    .unwrap()
                    .is_none(),
                "mode {mode}"
            );
        }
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
