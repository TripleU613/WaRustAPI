use whatsapp_api::{
    model::{
        Timestamp,
        ids::{AccountId, ChatId, MessageId},
        jid::Jid,
        message::{Direction, Message, MessageChange, MessageContent, MessageKey, MessageUpdate},
    },
    store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    sync::SyncEvent,
};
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
fn revision_cli_redacts_content_and_never_acknowledges_or_restores_a_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("revision.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([23; 32]))),
        })
        .unwrap()
    };
    let s = open(true);
    let m = parent();
    let key = m.key.clone();
    let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
    let latest = s
        .append_event(edit(&key, text("fixture-private-text"), 222))
        .unwrap()
        .cursor;
    drop(s);
    let inspect = |cursor: u64| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_REVISION_TEST",
                "events",
                "--revision-at",
                &cursor.to_string(),
                "--json",
            ])
            .env("WA_REVISION_TEST", hex::encode([23; 32]))
            .output()
            .unwrap();
        assert!(out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        for private in [
            "fixture-private-text",
            "original",
            "15550000000",
            "private-question",
            "private-choice",
        ] {
            assert!(!stderr.contains(private));
        }
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(
        inspect(start.0),
        serde_json::json!({"kind":"text","edits":1,"revision_cursor":latest.0})
    );
    let deleted = open(false)
        .append_event(SyncEvent::MessageDeleted(key))
        .unwrap()
        .cursor;
    assert_eq!(inspect(start.0), serde_json::Value::Null);
    let s = open(false);
    assert_eq!(
        s.consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap()
            .0,
        0
    );
    assert_eq!(s.journal_head().unwrap(), deleted);

    let mut poll = parent();
    poll.key.id = MessageId::new("QUESTION").unwrap();
    let question = |name: &str| MessageContent::Poll {
        name: name.into(),
        options: vec!["private-choice".into(), "B".into()],
        selectable_count: 1,
    };
    poll.content = question("before");
    let poll_key = poll.key.clone();
    let at = s.append_event(SyncEvent::NewMessage(poll)).unwrap().cursor;
    let updated = s
        .append_event(edit(&poll_key, question("private-question"), 300))
        .unwrap()
        .cursor;
    drop(s);
    assert_eq!(
        inspect(at.0),
        serde_json::json!({"kind":"poll_question","edits":1,"revision_cursor":updated.0})
    );
    #[cfg(feature = "experimental-transport")]
    {
        use whatsapp_api::store::Table;
        let chat = poll_key.chat.jid().to_string();
        let incoming = format!("received:{chat}:QUESTION");
        open(false)
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    incoming.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":[1,2,3]}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    b"poll-secret:QUESTION",
                    1,
                    &serde_json::json!({"chat":chat}),
                )
            })
            .unwrap();
        for count in [1, 0] {
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
                .env_remove("WHATSAPP_API_PROFILE")
                .args([
                    "--store",
                    path.to_str().unwrap(),
                    "--account",
                    "fixture",
                    "--key-env",
                    "WA_REVISION_TEST",
                    "clear-chat",
                    "--chat",
                    &chat,
                    "--json",
                ])
                .env("WA_REVISION_TEST", hex::encode([23; 32]))
                .output()
                .unwrap();
            assert!(output.status.success());
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
                serde_json::json!({"cleared_messages":count,"cleared_poll_secrets":count})
            );
            assert_eq!(inspect(at.0), serde_json::Value::Null);
        }
    }
    #[cfg(not(feature = "experimental-transport"))]
    open(false)
        .append_event(SyncEvent::ChatCleared {
            chat: poll_key.chat.clone(),
            cleared_at: Timestamp(310),
        })
        .unwrap();
    let s = open(false);
    s.append_event(edit(&poll_key, question("later"), 320))
        .unwrap();
    drop(s);
    assert_eq!(inspect(at.0), serde_json::Value::Null);
}

#[test]
fn recent_status_cli_keeps_the_original_page_boundary_after_clear() {
    use whatsapp_api::model::ids::{DeviceAddress, EventCursor};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recent.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([46; 32]))),
        })
        .unwrap()
    };
    let store = open(true);
    let mut post = parent();
    post.key.sender = Some(DeviceAddress::from_jid(post.key.chat.jid()).unwrap());
    post.key.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
    post.server_timestamp = Some(Timestamp::now());
    store
        .append_event(SyncEvent::NewMessage(post.clone()))
        .unwrap();
    store
        .append_event(SyncEvent::ChatCleared {
            chat: post.key.chat.clone(),
            cleared_at: Timestamp::now(),
        })
        .unwrap();
    post.key.id = MessageId::new("AFTER").unwrap();
    post.content = text("after clear");
    let head = store
        .append_event(SyncEvent::NewMessage(post.clone()))
        .unwrap()
        .cursor;
    drop(store);
    let read = |limit: &str| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_STATUS_VIEW_TEST",
                "events",
                "--recent-statuses",
                "--limit",
                limit,
                "--json",
            ])
            .env("WA_STATUS_VIEW_TEST", hex::encode([46; 32]))
            .output()
            .unwrap();
        assert!(output.status.success());
        let diagnostics = String::from_utf8(output.stderr).unwrap();
        assert!(!diagnostics.contains("after clear"));
        (
            serde_json::from_slice::<Vec<Message>>(&output.stdout).unwrap(),
            diagnostics,
        )
    };
    let (empty, info) = read("1");
    assert!(empty.is_empty());
    assert!(info.contains("1 events after cursor 0; has_more=true"));
    let (visible, info) = read("3");
    assert_eq!(visible, [post]);
    assert!(info.contains("3 events after cursor 0; has_more=false"));
    let store = open(false);
    assert_eq!(store.journal_head().unwrap(), head);
    assert_eq!(
        store
            .consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap(),
        EventCursor::START
    );
}

#[test]
fn album_cli_counts_late_and_edited_members_across_pages_without_content() {
    use whatsapp_api::model::{
        album::PendingAlbum,
        message::{Album, AlbumLink, MediaKind, MediaReference},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("album.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([23; 32]))),
        })
        .unwrap()
    };
    let db = open(true);
    let mut header = parent();
    header.content = MessageContent::Album {
        album: Box::new(Album {
            caption: Some("private-header".into()),
            expected_images: Some(25),
            expected_videos: None,
        }),
        quoted: None,
    };
    let id = header.key.id.clone();
    let media = |kind, linked: bool, caption: &str| MessageContent::Media {
        reference: MediaReference {
            kind,
            spoiler: false,
            album: linked.then(|| {
                Box::new(AlbumLink {
                    parent_id: id.clone(),
                    message_index: None,
                })
            }),
            sealed: Default::default(),
            mime_type: "fixture".into(),
            length: None,
        },
        caption: Some(caption.into()),
        file_name: Some("private-file".into()),
        quoted: None,
    };
    let mut early = parent();
    early.key.id = MessageId::new("EARLY").unwrap();
    early.pending_album = Some(Box::new(PendingAlbum {
        parent_id: id.clone(),
        message_index: None,
    }));
    early.content = media(MediaKind::Image, false, "private-image");
    db.append_event(SyncEvent::NewMessage(early.clone()))
        .unwrap();
    let start = db
        .append_event(SyncEvent::NewMessage(header.clone()))
        .unwrap()
        .cursor;
    let mut movie = parent();
    movie.key.id = MessageId::new("MOVIE").unwrap();
    movie.content = media(MediaKind::Video, true, "private-video");
    // An earlier GIF must not consume the video's candidate slot.
    let mut gif = movie.clone();
    gif.media_display = Some(Box::new(whatsapp_api::model::message::MediaDisplay {
        gif_playback: Some(true),
        ..Default::default()
    }));
    db.append_event(SyncEvent::NewMessage(gif.clone())).unwrap();
    db.append_event(SyncEvent::NewMessage(movie.clone()))
        .unwrap();
    for i in 0..65 {
        let mut other = parent();
        other.key.id = MessageId::new(format!("other{i}")).unwrap();
        db.append_event(SyncEvent::NewMessage(other)).unwrap();
    }
    db.append_event(edit(
        &early.key,
        media(MediaKind::Image, false, "private-revision"),
        200,
    ))
    .unwrap();
    drop(db);
    let inspect = || {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_ALBUM_TEST",
                "events",
                "--album-at",
                &start.0.to_string(),
                "--json",
            ])
            .env("WA_ALBUM_TEST", hex::encode([23; 32]))
            .output()
            .unwrap();
        assert!(out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("private-") && !stderr.contains("15550000000"));
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(
        inspect(),
        serde_json::json!({"images":1,"videos":1,"edited_captions":1,"revoked":0})
    );
    let revoke = |key: &MessageKey| {
        SyncEvent::MessageUpdated(MessageUpdate {
            key: key.clone(),
            server_timestamp: None,
            change: MessageChange::Revoked {
                by: whatsapp_api::model::ids::DeviceAddress::from_jid(key.chat.jid()).unwrap(),
            },
        })
    };
    let db = open(false);
    let mut absent = movie.key.clone();
    absent.id = MessageId::new("MISSING").unwrap();
    gif.key.id = MessageId::new("GIF").unwrap();
    db.append_event(SyncEvent::NewMessage(gif.clone())).unwrap();
    db.append_event(revoke(&gif.key)).unwrap();
    let mut protected = movie.clone();
    protected.ephemerality.view_once = true;
    protected.key.id = MessageId::new("PROTECTED").unwrap();
    db.append_event(SyncEvent::NewMessage(protected.clone()))
        .unwrap();
    db.append_event(revoke(&protected.key)).unwrap();
    db.append_event(revoke(&absent)).unwrap();
    db.append_event(revoke(&movie.key)).unwrap();
    db.append_event(revoke(&movie.key)).unwrap();
    db.append_event(SyncEvent::NewMessage(movie.clone()))
        .unwrap();
    drop(db);
    assert_eq!(
        inspect(),
        serde_json::json!({"images":1,"videos":0,"edited_captions":1,"revoked":1})
    );
    open(false)
        .append_event(SyncEvent::MessageDeleted(movie.key.clone()))
        .unwrap();
    assert_eq!(
        inspect(),
        serde_json::json!({"images":1,"videos":0,"edited_captions":1,"revoked":0})
    );
    let db = open(false);
    let mut late = movie.clone();
    late.key = absent;
    db.append_event(SyncEvent::NewMessage(late)).unwrap();
    db.append_event(revoke(&movie.key)).unwrap();
    db.append_event(revoke(&early.key)).unwrap();
    drop(db);
    assert_eq!(
        inspect(),
        serde_json::json!({"images":0,"videos":0,"edited_captions":0,"revoked":2})
    );
    let end = open(false)
        .append_event(SyncEvent::ChatCleared {
            chat: header.key.chat.clone(),
            cleared_at: Timestamp(300),
        })
        .unwrap()
        .cursor;
    assert_eq!(inspect(), serde_json::Value::Null);
    let db = open(false);
    assert_eq!(db.journal_head().unwrap(), end);
    assert_eq!(
        db.consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap()
            .0,
        0
    );
    use whatsapp_api::{
        Error,
        model::EventCursor,
        store::{StoreError, revision::AlbumSummary},
    };
    let fresh = db
        .append_event(SyncEvent::NewMessage(header.clone()))
        .unwrap()
        .cursor;
    assert_eq!(
        db.read(|tx| AlbumSummary::read(tx, fresh)).unwrap(),
        Some(AlbumSummary::default())
    );
    db.append_event(SyncEvent::NewMessage(header)).unwrap();
    assert!(
        db.read(|tx| AlbumSummary::read(tx, fresh))
            .unwrap()
            .is_none()
    );
    assert_eq!(db.write(|tx| tx.trim_events(EventCursor(1))).unwrap(), 1);
    assert!(matches!(
        db.read(|tx| AlbumSummary::read(tx, start)),
        Err(Error::Storage(StoreError::CursorExpired {
            floor: EventCursor(1)
        }))
    ));
}

#[test]
fn image_poll_cli_reconciles_pending_shared_images_and_removals() {
    use whatsapp_api::model::{
        message::{MediaKind, MediaReference},
        poll_results::{AndroidPoll, AndroidPollOption, PollOptionImage},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("poll.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([23; 32]))),
        })
        .unwrap()
    };
    let db = open(true);
    let mut header = parent();
    let id = header.key.id.clone();
    let option = |name: &str, hash: &str| AndroidPollOption {
        name: name.into(),
        hash: Some(hash.into()),
        correct: false,
    };
    header.content = MessageContent::AndroidPoll {
        poll: Box::new(AndroidPoll {
            name: "private-question".into(),
            version: 6,
            images: true,
            quiz: false,
            selectable_count: 1,
            options: vec![
                option(
                    "red",
                    "afde6ff3ef7f48b494142a6c8c1d5b957e1b81c246bbb6b851343a5f657eaf7c",
                ),
                option(
                    "blue",
                    "b4125bb5fe75858796cfd32d434de86ccede6e161fe93eb2dc3f1aae06f8cae4",
                ),
                option(
                    "gap",
                    "49d62906b2ccb08e54bf041fb6d1b6b56b441028a8d7349b19194a39897322ea",
                ),
            ],
            end_time_ms: None,
            hide_participant_name: None,
            allow_add_option: None,
        }),
        quoted: None,
    };
    let mut child = parent();
    child.key.id = MessageId::new("EARLY").unwrap();
    child.content = MessageContent::PollOptionImage {
        image: Box::new(PollOptionImage {
            parent_id: None,
            pending_parent_id: Some(id.clone()),
            file_sha256: Some([7; 32]),
            option_name: None,
            reference: MediaReference {
                kind: MediaKind::Image,
                spoiler: false,
                album: None,
                sealed: Default::default(),
                mime_type: "image/png".into(),
                length: None,
            },
            caption: Some("private-caption".into()),
        }),
        quoted: None,
    };
    db.append_event(SyncEvent::NewMessage(child.clone()))
        .unwrap();
    let start = db
        .append_event(SyncEvent::NewMessage(header.clone()))
        .unwrap()
        .cursor;
    let mut late = child.clone();
    late.key.id = MessageId::new("LATE").unwrap();
    db.append_event(SyncEvent::NewMessage(late.clone()))
        .unwrap();
    let mut fallback = late.clone();
    fallback.key.id = MessageId::new("FALLBACK").unwrap();
    let MessageContent::PollOptionImage { image, .. } = &mut fallback.content else {
        panic!()
    };
    image.pending_parent_id = None;
    image.parent_id = Some(id);
    image.file_sha256 = None;
    image.option_name = Some("blue".into());
    db.append_event(SyncEvent::NewMessage(fallback.clone()))
        .unwrap();
    drop(db);
    let inspect = || {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_IMAGES_TEST",
                "events",
                "--poll-images-at",
                &start.0.to_string(),
                "--json",
            ])
            .env("WA_IMAGES_TEST", hex::encode([23; 32]))
            .output()
            .unwrap();
        assert!(out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("private-") && !stderr.contains("15550000000"));
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(
        inspect(),
        serde_json::json!({"options":3,"matched":2,"attachments":1})
    );
    open(false)
        .append_event(SyncEvent::MessageDeleted(child.key.clone()))
        .unwrap();
    // This replay has a valid saved link, so only the deletion can
    // prevent its digest from matching both original options again.
    let MessageContent::PollOptionImage { image, .. } = &mut child.content else {
        panic!()
    };
    image.parent_id = image.pending_parent_id.take();
    open(false)
        .append_event(SyncEvent::NewMessage(child))
        .unwrap();
    assert_eq!(
        inspect(),
        serde_json::json!({"options":3,"matched":1,"attachments":1})
    );
    open(false)
        .append_event(edit(&fallback.key, text("changed"), 300))
        .unwrap();
    assert_eq!(
        inspect(),
        serde_json::json!({"options":3,"matched":0,"attachments":0})
    );
    let end = open(false)
        .append_event(SyncEvent::MessageDeleted(header.key))
        .unwrap()
        .cursor;
    assert_eq!(inspect(), serde_json::Value::Null);
    let db = open(false);
    assert_eq!(db.journal_head().unwrap(), end);
    assert_eq!(
        db.consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap()
            .0,
        0
    );
}
