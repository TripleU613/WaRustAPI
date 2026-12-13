//! Android 2.26.43.72 FP0.A01 event response branch. See docs/protocol/event-responses.md.
use super::super::{group_inbox, own_device, polls};
use super::{MessageContent, MessageId, Node, Table, WriteTx};
use crate::{
    Result,
    model::{
        calendar::{Attendance, EventResponse},
        jid::{Jid, Server},
    },
};
use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use prost::Message;
use zeroize::Zeroizing;

// DiW.76 -> DdC.dynamicMethod 0040 -> DiT.dynamicMethod 005c.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "76")]
    update: Option<Update>,
}
#[derive(Message)]
struct Update {
    #[prost(message, optional, tag = "1")]
    target: Option<Target>,
    #[prost(bytes, tag = "2")]
    ciphertext: Vec<u8>,
    #[prost(bytes, tag = "3")]
    iv: Vec<u8>,
}
#[derive(Message)]
struct Target {
    #[prost(string, optional, tag = "1")]
    remote: Option<String>,
    #[prost(bool, tag = "2")]
    from_me: bool,
    #[prost(string, tag = "3")]
    id: String,
    #[prost(string, optional, tag = "4")]
    participant: Option<String>,
}
// DdE.dynamicMethod 0048.
#[derive(Message)]
struct Reply {
    #[prost(int32, tag = "1")]
    response: i32,
    #[prost(int64, tag = "2")]
    timestamp: i64,
    #[prost(int32, tag = "3")]
    guests: i32,
}

fn user(j: &Jid) -> bool {
    matches!(j.server, Server::User | Server::Lid)
        && !j.is_ad()
        && !j.user.is_empty()
        && j.user.bytes().all(|b| b.is_ascii_digit())
}
fn parse(payload: &[u8]) -> Option<(Target, Update)> {
    let fields = crate::signal::direct::payload_fields(payload).ok()?;
    if fields.iter().filter(|&&f| f != 35).copied().ne([76]) {
        return None;
    }
    let mut update = Envelope::decode(payload).ok()?.update?;
    if update.iv.len() != 12 || update.ciphertext.len() < 16 {
        return None;
    }
    let target = update.target.take()?;
    MessageId::new(target.id.clone()).ok()?;
    if target.id.is_empty() || target.id.len() > 128 {
        return None;
    }
    Some((target, update))
}

fn decrypt(
    secret: &[u8; 32],
    id: &str,
    creator: &Jid,
    actor: &Jid,
    update: &Update,
) -> Option<Reply> {
    // Ezp.A00 -> FOe.AUK, F0W.A02 005e..0098. AES-GCM inferred at JNI boundary.
    let key = Zeroizing::new(polls::derive_key(
        secret,
        id,
        creator,
        actor,
        b"Event Response",
    ));
    let cipher = Aes256Gcm::new((&*key).into());
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&update.iv),
                Payload {
                    msg: &update.ciphertext,
                    aad: &polls::aad(id, actor),
                },
            )
            .ok()?,
    );
    Reply::decode(plain.as_slice()).ok()
}

pub(super) fn resolve(
    tx: &WriteTx<'_>,
    chat: &Jid,
    actor: &Jid,
    payload: &[u8],
    own: &[Jid],
) -> Result<Option<MessageContent>> {
    let Some((target, update)) = parse(payload) else {
        return Ok(None);
    };
    if !user(actor) || (!chat.is_group() && !user(chat)) {
        return Ok(None);
    }
    let ours = |j: &Jid| own.iter().any(|a| a.to_non_ad() == *j);
    let participant = match target.participant.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            let Some(j) = Jid::parse(raw).ok().filter(user) else {
                return Ok(None);
            };
            Some(j)
        }
    };
    // DiT.fromMe is relative to the response sender. Scope every lookup by
    // the authenticated chat; the embedded remote never selects another chat.
    if let Some(remote) = target.remote.as_deref().filter(|s| !s.is_empty()) {
        let Ok(r) = Jid::parse(remote) else {
            return Ok(None);
        };
        if r != *chat && (chat.is_group() || !ours(&r)) {
            return Ok(None);
        }
    }
    let creator = if target.from_me {
        actor.clone()
    } else if chat.is_group() {
        let Some(j) = participant.clone() else {
            return Ok(None);
        };
        if j == *actor {
            return Ok(None);
        }
        j
    } else if ours(actor) {
        chat.clone()
    } else {
        let Some(j) = own.iter().find(|j| j.server == actor.server) else {
            return Ok(None);
        };
        j.to_non_ad()
    };
    if !user(&creator) || participant.is_some_and(|j| j != creator) {
        return Ok(None);
    }
    let own_parent = ours(&creator);
    let saved = if own_parent {
        tx.get_json(
            Table::Checkpoints,
            format!("received-own:{chat}:{}", target.id).as_bytes(),
            1,
        )?
    } else if chat.is_group() {
        let parent = Node::new("message")
            .attr("from", chat.clone())
            .attr("participant", creator.clone())
            .attr("id", target.id.as_str());
        group_inbox::select(&parent, |k| tx.get(Table::Checkpoints, k, 1))?.saved
    } else {
        if creator != *chat {
            return Ok(None);
        }
        tx.get_json(
            Table::Checkpoints,
            format!("received:{chat}:{}", target.id).as_bytes(),
            1,
        )?
    };
    let Some(mut row) = saved.filter(|v| v["status"] == "decrypted") else {
        return Ok(None);
    };
    let raw: Zeroizing<Vec<u8>> = serde_json::from_value(row["protobuf"].take())
        .map_err(|_| crate::Error::invalid("event", "invalid stored parent"))?;
    let raw = if own_parent {
        let Some(inner) = own_device::payload(&raw, chat) else {
            return Ok(None);
        };
        inner
    } else {
        raw
    };
    Ok(project(&raw, &target.id, &creator, actor, &update))
}

fn project(
    parent: &[u8],
    id: &str,
    creator: &Jid,
    actor: &Jid,
    update: &Update,
) -> Option<MessageContent> {
    let fields = crate::signal::direct::payload_fields(parent).ok()?;
    if !matches!(fields.as_slice(), [35, 75] | [75, 35]) {
        return None;
    }
    let node = Node::new("message")
        .attr("from", creator.clone())
        .attr("id", id);
    // Do not revive disappearing parents without a verified original deadline.
    let (MessageContent::CalendarEvent { .. }, None) =
        super::calendar::decode(b"parent", &node, parent, &fields, &[])?
    else {
        return None;
    };
    // DiV.messageSecret = 3 within DiW.messageContextInfo = 35.
    let secret = Zeroizing::new(
        polls::Envelope::decode(parent)
            .ok()?
            .context?
            .message_secret?,
    );
    let reply = decrypt(
        secret.as_slice().try_into().ok()?,
        id,
        creator,
        actor,
        update,
    )?;
    let attendance = match reply.response {
        1 => Attendance::Going,
        2 => Attendance::NotGoing,
        3 => Attendance::Maybe,
        _ => Attendance::Unknown,
    };
    Some(MessageContent::EventResponse(Box::new(EventResponse {
        event_id: MessageId::new(id.to_owned()).ok()?,
        creator: creator.to_string(),
        attendance,
        timestamp_ms: reply.timestamp,
        // FP0.A01 090e..0918 clamps nonpositive values to zero.
        extra_guests: reply.guests.max(0),
    })))
}

#[cfg(test)]
mod tests {
    use super::super::{
        own_device_message, publish,
        tests::{group_node, node},
    };
    use super::*;
    use crate::{
        binary::{Encoder, TokenDictionary},
        model::{
            ids::{AccountId, EventCursor},
            message::Direction,
        },
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        sync::SyncEvent,
    };
    const PEER: &str = "15555550100@s.whatsapp.net";
    const OTHER: &str = "15555550101@s.whatsapp.net";
    // Generated independently by the Python cryptography recipe in event-responses.md.
    const SELF: &str = "0fab80d84ea581013a8cd3872b4739872017f47bc0a0";
    const GROUP: &str = "936ac6453a34c06c3371f9c0bf5df366112a37233237fd219555e55d99a60f";
    const OWN: &str = "3d1dd475690254ca5681d43e3a3cc3f170467e4b";
    fn parent() -> Vec<u8> {
        let mut raw = b"\xda\x04\x07\x10\x00\x1a\x01E\x38\x02\x9a\x02\x22\x1a\x20".to_vec();
        raw.extend(0..32);
        raw
    }
    fn response(cipher: &str, participant: Option<&str>) -> Vec<u8> {
        Envelope {
            update: Some(Update {
                target: Some(Target {
                    from_me: cipher == SELF,
                    id: "EVENT".into(),
                    participant: participant.map(str::to_owned),
                    ..Default::default()
                }),
                iv: (0..12).collect(),
                ciphertext: hex::decode(cipher).unwrap(),
            }),
        }
        .encode_to_vec()
    }
    fn store(dir: &tempfile::TempDir) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: dir.path().join("events.redb"),
            account_id: AccountId::new("test").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
        })
        .unwrap()
    }
    #[test]
    fn rsvp_direct_and_group_reopen_once() {
        for group in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let db = store(&dir);
            let (n, raw, key, creator, expected) = if group {
                (
                    group_node(),
                    response(GROUP, Some(OTHER)),
                    group_inbox::key(
                        &Jid::parse("120363000000000001@g.us").unwrap(),
                        &Jid::parse(OTHER).unwrap(),
                        "EVENT",
                    )
                    .unwrap(),
                    OTHER,
                    Attendance::Maybe,
                )
            } else {
                (
                    node(),
                    response(SELF, None),
                    format!("received:{PEER}:EVENT"),
                    PEER,
                    Attendance::Going,
                )
            };
            let mut original = n.clone().attr("id", "EVENT");
            if group {
                original = original.attr("participant", OTHER);
            }
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","route":route,"protobuf":parent()}),
                )?;
                assert!(publish(tx, b"fixture", &n, &raw)?);
                Ok(())
            })
            .unwrap();
            drop(db);
            let db = store(&dir);
            assert!(!db.write(|tx| publish(tx, b"fixture", &n, &raw)).unwrap());
            let batch = db
                .read_events(&ConsumerId::new("rsvp").unwrap(), EventCursor::START, 10)
                .unwrap();
            assert_eq!(batch.events.len(), 1);
            let SyncEvent::NewMessage(m) = &batch.events[0].event else {
                panic!("group={group}")
            };
            let MessageContent::EventResponse(r) = &m.content else {
                panic!()
            };
            assert_eq!(r.creator, creator);
            assert_eq!(r.event_id.as_str(), "EVENT");
            assert_eq!(r.attendance, expected);
            assert_eq!(
                (r.timestamp_ms, r.extra_guests),
                (123, if group { 0 } else { 2 })
            );
            assert_eq!(format!("{r:?}"), "EventResponse([redacted])");
        }
    }
    #[test]
    fn rsvp_own_copy_uses_account_actor_and_received_parent() {
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let peer = Jid::parse(PEER).unwrap();
        let me = Jid::parse(OTHER).unwrap();
        let n = Node::new("message")
            .attr("from", me.with_device(2))
            .attr("recipient", peer.clone())
            .attr("id", "REPLY");
        let raw = response(OWN, None);
        let result = db
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{PEER}:EVENT").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":parent()}),
                )?;
                assert!(own_device_message(tx, b"own", &peer, &n, &raw, &[])?.is_none());
                own_device_message(tx, b"own", &peer, &n, &raw, &[me])
            })
            .unwrap();
        let Some(SyncEvent::NewMessage(m)) = result else {
            panic!()
        };
        assert_eq!(m.key.direction, Direction::Outgoing);
        let MessageContent::EventResponse(r) = m.content else {
            panic!()
        };
        assert_eq!(r.attendance, Attendance::NotGoing);
    }
    #[test]
    fn rsvp_own_parent_requires_matching_chat_and_live_record() {
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let peer = Jid::parse(PEER).unwrap();
        let own = [Jid::parse(OTHER).unwrap()];
        let mut sent = Vec::new();
        prost::encoding::string::encode(1, &PEER.to_string(), &mut sent);
        prost::encoding::bytes::encode(2, &parent()[..10].to_vec(), &mut sent);
        let mut wrapper = Vec::new();
        prost::encoding::bytes::encode(31, &sent, &mut wrapper);
        wrapper.extend_from_slice(&parent()[10..]);
        let raw = response(GROUP, None);
        db.write(|tx|{
            for status in ["consumed","decrypted"]{
                tx.put_json(Table::Checkpoints,format!("received-own:{PEER}:EVENT").as_bytes(),1,&serde_json::json!({"status":status,"source":own[0].with_device(2),"protobuf":wrapper}))?;
                assert_eq!(resolve(tx,&peer,&peer,&raw,&own)?.is_some(),status=="decrypted");
            }
            let wrong=Jid::parse("15555550102@s.whatsapp.net").unwrap();
            assert!(resolve(tx,&wrong,&peer,&raw,&own)?.is_none());
            assert!(resolve(tx,&peer,&peer,&response(GROUP,Some(PEER)),&own)?.is_none());
            Ok(())
        }).unwrap()
    }
    #[test]
    fn rsvp_refuses_mismatched_parent_actor_cipher_and_iv() {
        let peer = Jid::parse(PEER).unwrap();
        let other = Jid::parse(OTHER).unwrap();
        let raw = response(SELF, None);
        let (target, mut update) = parse(&raw).unwrap();
        for (id, creator, actor) in [
            ("OTHER", &peer, &peer),
            ("EVENT", &other, &peer),
            ("EVENT", &peer, &other),
        ] {
            assert!(project(&parent(), id, creator, actor, &update).is_none());
        }
        let mut bad = parent();
        bad[0] = 0xd2;
        assert!(project(&bad, "EVENT", &peer, &peer, &update).is_none());
        let mut bad = parent();
        *bad.last_mut().unwrap() ^= 1;
        assert!(project(&bad, "EVENT", &peer, &peer, &update).is_none());
        update.ciphertext[0] ^= 1;
        assert!(project(&parent(), "EVENT", &peer, &peer, &update).is_none());
        update.target = Some(target);
        update.iv.pop();
        assert!(
            parse(
                &Envelope {
                    update: Some(update)
                }
                .encode_to_vec()
            )
            .is_none()
        );
        assert!(parse(&[raw.as_slice(), raw.as_slice()].concat()).is_none());
    }
}
