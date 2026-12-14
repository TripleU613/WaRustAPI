//! Android 2.26.43.72 AB7 provider resolution over host-supplied local data.
use super::{
    ProviderInstallation, ProviderMetadata, ProviderPackId, ProviderSource, ProviderTray,
    TrayReview, provider_input::label,
};
use crate::{Error, Result};
use std::{io::Read, ops::RangeInclusive};

// AB7.A02 00f2..014a and AB7.A01 007c..0094, in cursor projection order.
const METADATA: [&str; 9] = [
    "sticker_pack_identifier",
    "sticker_pack_name",
    "sticker_pack_publisher",
    "sticker_pack_icon",
    "android_play_store_link",
    "ios_app_download_link",
    "image_data_version",
    "whatsapp_will_not_cache_stickers",
    "animated_sticker_pack",
];
const STICKERS: [&str; 3] = [
    "sticker_file_name",
    "sticker_emoji",
    "sticker_accessibility_text",
];

/// Resolved ProviderInfo and package version. Return None for an absent app.
pub struct ProviderPackage {
    /// ProviderInfo.readPermission.
    pub read_permission: Option<String>,
    /// PackageInfo.versionName.
    pub version_name: Option<String>,
}

/// Text cells in the actual returned column order. None represents SQL NULL.
#[derive(Clone)]
pub struct ProviderCursor {
    /// Cursor column names.
    pub columns: Vec<String>,
    /// Each row uses the same column positions.
    pub rows: Vec<Vec<Option<String>>>,
}
impl std::fmt::Debug for ProviderPackage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderPackage([redacted])")
    }
}
impl std::fmt::Debug for ProviderCursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderCursor")
            .field("row_count", &self.rows.len())
            .finish_non_exhaustive()
    }
}

/// Local Android host boundary. Calls are synchronous and finish before a
/// store write. Implementations should keep errors free of private values.
pub trait ProviderResolver {
    /// Resolve the requested authority and its package using Android flags.
    fn resolve(&mut self, authority: &str, flags: u32) -> Result<Option<ProviderPackage>>;
    /// Query a content URI with the ordered projection and no filter or sort.
    fn query(&mut self, uri: &str, projection: &[&str]) -> Result<Option<ProviderCursor>>;
    /// Open one provider stream. The importer reads a bounded prefix.
    fn open(&mut self, uri: &str) -> Result<Box<dyn Read + '_>>;
    /// Android 2.26.43.72 B18.CJ7. Called once after a committed version
    /// change with the installed files and tray. The default ignores the event
    /// like 3c7.CJ7. A callback cannot roll back the committed installation.
    fn pack_updated(&mut self, _id: &ProviderPackId, _installation: &ProviderInstallation) {}
    /// Supply the platform's review result for this exact tray.
    fn review(&mut self, bytes: &[u8]) -> Result<TrayReview<'_>>;
}

fn invalid(reason: &'static str) -> Error {
    Error::invalid("provider_sticker", reason)
}
fn segment(s: &str) -> String {
    // Uri.Builder.appendPath encodes individual UTF-8 segments. This is
    // distinct from the A3b form encoding used by the catalog.
    let mut encoded = String::new();
    const HEX: &[u8] = b"0123456789ABCDEF";
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"_-!.~'()*".contains(&b) {
            encoded.push(char::from(b))
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[(b >> 4) as usize]));
            encoded.push(char::from(HEX[(b & 15) as usize]));
        }
    }
    encoded
}
impl ProviderCursor {
    fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|s| s == name)
    }
    fn cell(&self, row: usize, index: usize) -> Result<Option<&str>> {
        self.rows
            .get(row)
            .and_then(|r| r.get(index))
            .map(Option::as_deref)
            .ok_or_else(|| invalid("incomplete provider cursor row"))
    }
    fn required(&self, row: usize, name: &str) -> Result<Option<&str>> {
        // 2LB.A13 requires the column but getString may return null.
        self.cell(
            row,
            self.column(name)
                .ok_or_else(|| invalid("missing provider column"))?,
        )
    }
    fn metadata<'a>(&'a self, version: &'a str) -> Result<ProviderMetadata<'a>> {
        if self.rows.is_empty() {
            return Err(invalid("empty provider metadata cursor"));
        }
        let required = |i: usize| {
            self.required(0, METADATA[i])?
                .ok_or_else(|| invalid("missing provider metadata value"))
        };
        // AB7.A02 ignores optional metadata columns at index zero.
        let optional = |i: usize| match self.column(METADATA[i]) {
            Some(n) if n > 0 => self.cell(0, n),
            _ => Ok(None),
        };
        let short = |i: usize| {
            optional(i)?
                .unwrap_or("0")
                .parse::<i16>()
                .map_err(|_| invalid("invalid provider flag"))
        };
        let image_data_version = match self.column(METADATA[6]) {
            Some(n) if n > 0 => Some(required(6)?),
            _ => None,
        };
        Ok(ProviderMetadata {
            identifier: required(0)?,
            name: required(1)?,
            publisher: required(2)?,
            icon: required(3)?,
            play_link: optional(4)?,
            ios_link: optional(5)?,
            image_data_version,
            avoid_cache: short(7)?,
            animated: short(8)?,
            app_version: version,
        })
    }
}
fn asset(host: &mut dyn ProviderResolver, base: &str, name: &str, limit: u64) -> Result<Vec<u8>> {
    if !label(name) {
        return Err(invalid("invalid provider file label"));
    }
    let uri = format!("{base}/{}", segment(name));
    let mut bytes = Vec::new();
    host.open(&uri)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("provider stream read failed"))?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err(invalid("provider asset outside size limit"));
    }
    Ok(bytes)
}

struct Header {
    root: String,
    key: String,
    base: String,
    version: String,
    header: ProviderCursor,
    pack: super::ProviderPack,
    tray: Vec<u8>,
}
fn probe(host: &mut dyn ProviderResolver, id: &ProviderPackId) -> Result<Header> {
    if !label(&id.authority) || !label(&id.identifier) || id.identifier.encode_utf16().count() > 128
    {
        return Err(invalid("invalid provider identity"));
    }
    // AB7.A02 005c..00ac resolves with GET_META_DATA and compares
    // ProviderInfo.readPermission before querying either cursor.
    let app = host
        .resolve(&id.authority, 0x80)?
        .ok_or_else(|| invalid("provider unavailable"))?;
    if app.read_permission.as_deref() != Some("com.whatsapp.sticker.READ") {
        return Err(invalid("wrong provider read permission"));
    }
    let version = app
        .version_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("missing provider version"))?;
    let root = format!("content://{}", segment(&id.authority));
    let key = segment(&id.identifier);
    let base = format!("{root}/stickers_asset/{key}");
    let header = host
        .query(&format!("{root}/metadata/{key}"), &METADATA)?
        .ok_or_else(|| invalid("provider metadata unavailable"))?;
    let metadata = header.metadata(version)?;
    let pack = metadata.resolve(id)?;
    // AB7.A03 requests 0xc801 bytes. AB7.A01 uses the first byte
    // past the integer KiB ceiling to detect oversized source files.
    let tray = asset(host, &base, metadata.icon, 51200)?;
    ProviderTray::decode(&tray, host.review(&tray)?)?;
    Ok(Header {
        root,
        key,
        base,
        version: version.to_owned(),
        header,
        pack,
        tray,
    })
}
pub(super) fn inspect(
    host: &mut dyn ProviderResolver,
    id: &ProviderPackId,
) -> Result<super::ProviderPack> {
    Ok(probe(host, id)?.pack)
}
impl ProviderInstallation {
    /// Resolve a requested pair, validate the tray and fetch stickers in
    /// cursor order. No pack is returned on any failed row or stream.
    pub fn fetch(
        host: &mut dyn ProviderResolver,
        id: &ProviderPackId,
        counts: RangeInclusive<usize>,
    ) -> Result<Self> {
        let Header {
            root,
            key,
            base,
            version,
            header,
            pack,
            tray,
        } = probe(host, id)?;
        let metadata = header.metadata(&version)?;
        let rows = host
            .query(&format!("{root}/stickers/{key}"), &STICKERS)?
            .ok_or_else(|| invalid("provider stickers unavailable"))?;
        if rows.rows.is_empty() || !counts.contains(&rows.rows.len()) {
            return Err(invalid("provider count outside configured range"));
        }
        let animated = pack.animated;
        let limit = if animated { 513023 } else { 103423 };
        let mut staged = Self::empty(id, pack, tray);
        for i in 0..rows.rows.len() {
            let file_name = rows
                .required(i, STICKERS[0])?
                .ok_or_else(|| invalid("missing sticker file name"))?;
            let emoji = rows.required(i, STICKERS[1])?;
            let accessibility = rows
                .column(STICKERS[2])
                .map(|n| rows.cell(i, n))
                .transpose()?
                .flatten();
            super::provider_input::check_accessibility(accessibility, animated)?;
            let bytes = asset(host, &base, file_name, limit)?;
            staged.append(
                metadata,
                ProviderSource {
                    file_name,
                    emoji,
                    accessibility,
                    bytes: &bytes,
                },
            )?;
        }
        Ok(staged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::ids::AccountId,
        store::{
            MasterKey, OpenOptions, ProtocolStore, StaticKeySource, sticker_pack::ProviderMapping,
        },
    };
    use image::{DynamicImage, ImageFormat};
    use std::io::Cursor;

    fn bitmap(size: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(size, size)
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }
    fn cursor(columns: &[&str], values: &[&str]) -> ProviderCursor {
        ProviderCursor {
            columns: columns.iter().map(|s| s.to_string()).collect(),
            rows: vec![values.iter().map(|s| Some(s.to_string())).collect()],
        }
    }
    fn id() -> ProviderPackId {
        ProviderPackId {
            authority: "example.stickers".into(),
            identifier: "my pack".into(),
        }
    }
    struct Fixture {
        updates: Vec<ProviderPackId>,
        inspect: Option<std::sync::Arc<ProtocolStore>>,
        remove_during_query: Option<std::sync::Arc<ProtocolStore>>,
        versions: Vec<String>,
        permit: bool,
        header: Option<ProviderCursor>,
        rows: Option<ProviderCursor>,
        tray: Vec<u8>,
        sticker: Vec<u8>,
        calls: Vec<String>,
    }
    impl Fixture {
        fn new() -> Self {
            let mut rows = cursor(
                &[
                    "sticker_accessibility_text",
                    "sticker_emoji",
                    "sticker_file_name",
                ],
                &["Cat", "🐈,✨", "a, b.webp"],
            );
            rows.rows.push(vec![None, None, Some("next.webp".into())]);
            Self {
                permit: true,
                versions: Vec::new(),
                updates: Vec::new(),
                inspect: None,
                remove_during_query: None,
                header: Some(cursor(
                    &METADATA[..4],
                    &["my pack", "Private label", "Author", "tray.png"],
                )),
                rows: Some(rows),
                tray: bitmap(24, ImageFormat::Png),
                sticker: bitmap(512, ImageFormat::WebP),
                calls: Vec::new(),
            }
        }
    }
    impl ProviderResolver for Fixture {
        fn pack_updated(&mut self, key: &ProviderPackId, plan: &ProviderInstallation) {
            self.updates.push(key.clone());
            if let Some(store) = &self.inspect {
                store
                    .read(|tx| {
                        assert_eq!(key.lookup(tx)?.as_ref(), Some(plan.pack()));
                        assert_eq!(key.cached_tray(tx)?.as_deref(), Some(plan.tray()));
                        assert_eq!(
                            key.cached_sticker(tx, 0)?.as_deref(),
                            Some(plan.file(0).unwrap().bytes())
                        );
                        Ok(())
                    })
                    .unwrap();
            }
        }
        fn resolve(&mut self, authority: &str, flags: u32) -> Result<Option<ProviderPackage>> {
            assert_eq!(flags, 128);
            self.calls.push(authority.into());
            Ok(Some(ProviderPackage {
                read_permission: self.permit.then(|| "com.whatsapp.sticker.READ".into()),
                version_name: Some(self.versions.pop().unwrap_or_else(|| "1".into())),
            }))
        }
        fn query(&mut self, uri: &str, projection: &[&str]) -> Result<Option<ProviderCursor>> {
            self.calls.push(uri.into());
            if uri.contains("/metadata/") {
                assert_eq!(projection, METADATA);
                Ok(self.header.clone())
            } else {
                assert_eq!(projection, STICKERS);
                if let Some(store) = self.remove_during_query.take() {
                    store.write(|tx| id().uninstall(tx))?;
                }
                Ok(self.rows.clone())
            }
        }
        fn open(&mut self, uri: &str) -> Result<Box<dyn Read + '_>> {
            self.calls.push(uri.into());
            let bytes = if uri.ends_with("tray.png") {
                &self.tray
            } else {
                &self.sticker
            };
            Ok(Box::new(Cursor::new(bytes)))
        }
        fn review(&mut self, bytes: &[u8]) -> Result<TrayReview<'_>> {
            assert_eq!(bytes, self.tray);
            self.calls.push("review".into());
            Ok(TrayReview::NotRequested)
        }
    }

    #[test]
    fn fetches_in_order_and_persists_after_streams_close() {
        let mut host = Fixture::new();
        let plan = ProviderInstallation::fetch(&mut host, &id(), 2..=2).unwrap();
        assert_eq!(
            host.calls,
            [
                "example.stickers",
                "content://example.stickers/metadata/my%20pack",
                "content://example.stickers/stickers_asset/my%20pack/tray.png",
                "review",
                "content://example.stickers/stickers/my%20pack",
                "content://example.stickers/stickers_asset/my%20pack/a%2C%20b.webp",
                "content://example.stickers/stickers_asset/my%20pack/next.webp"
            ]
        );
        drop(host);
        let first = plan.file(0).unwrap();
        assert_ne!(
            first.plaintext_hash(),
            plan.file(1).unwrap().plaintext_hash()
        );
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("fixture.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [32; 32],
                ))),
                create,
            })
            .unwrap()
        };
        open(true).write(|tx| plan.install(tx, false)).unwrap();
        open(false)
            .read(|tx| {
                assert_eq!(id().cached_sticker(tx, 0)?.unwrap(), first.bytes());
                assert_eq!(
                    ProviderMapping::lookup(tx, first.plaintext_hash())?
                        .unwrap()
                        .emojis,
                    "🐈 ✨"
                );
                Ok(())
            })
            .unwrap();
    }
    #[test]
    fn stop_at_first_rejected_input() {
        let mut host = Fixture::new();
        host.permit = false;
        assert!(ProviderInstallation::fetch(&mut host, &id(), 1..=3).is_err());
        assert_eq!(host.calls.len(), 1);
        host.permit = true;
        host.header.as_mut().unwrap().rows[0][0] = Some("wrong".into());
        assert!(ProviderInstallation::fetch(&mut host, &id(), 1..=3).is_err());
        assert_eq!(host.calls.len(), 3);
        let mut host = Fixture::new();
        host.tray.resize(51201, 0);
        assert!(ProviderInstallation::fetch(&mut host, &id(), 1..=3).is_err());
        assert_eq!(host.calls.len(), 3);
        let mut host = Fixture::new();
        assert!(ProviderInstallation::fetch(&mut host, &id(), 3..=4).is_err());
        assert_eq!(host.calls.len(), 5);
        let mut host = Fixture::new();
        host.rows.as_mut().unwrap().rows[0][0] = Some(String::new());
        assert!(ProviderInstallation::fetch(&mut host, &id(), 1..=3).is_err());
        assert_eq!(host.calls.len(), 5);
        let mut host = Fixture::new();
        host.sticker.resize(103424, 0);
        assert!(ProviderInstallation::fetch(&mut host, &id(), 1..=3).is_err());
        assert_eq!(host.calls.len(), 6);
    }
    #[test]
    fn metadata_uses_returned_indices_and_first_row() {
        let mut c = cursor(
            &[
                METADATA[6],
                METADATA[3],
                METADATA[1],
                METADATA[0],
                METADATA[2],
                METADATA[8],
            ],
            &["", "tray.png", "Private label", "my pack", "Author", "1"],
        );
        c.rows.push(Vec::new());
        let m = c.metadata("1").unwrap();
        assert_eq!(m.image_data_version, None);
        assert!(m.resolve(&id()).unwrap().animated);
        assert!(!format!("{c:?}").contains("Private label"));
        c.columns.swap(0, 5);
        c.rows[0][5] = None;
        assert!(c.metadata("1").is_err());
        c.columns.pop();
        c.columns.pop();
        assert!(c.metadata("1").is_err());
        assert_eq!(segment("a ב,'"), "a%20%D7%91%2C'");
    }

    fn local(dir: &tempfile::TempDir, create: bool) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: dir.path().join("refresh.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([63; 32]))),
            create,
        })
        .unwrap()
    }
    #[test]
    fn version_probe_hit_fallback_and_replacement() {
        use super::super::ProviderRefresh::*;
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(local(&dir, true));
        let mut host = Fixture::new();
        let Transient(plan) = id().refresh(&store, &mut host, 1..=5, false).unwrap() else {
            panic!("unexpected write")
        };
        assert!(store.read(|tx| id().lookup(tx)).unwrap().is_none());
        store.write(|tx| plan.install(tx, false)).unwrap();
        let old = store.read(|tx| id().lookup(tx)).unwrap().unwrap();
        host.calls.clear();
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=5, false).unwrap(),
            Cached
        ));
        assert_eq!(host.calls.len(), 4);
        host.header = None;
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=5, false).unwrap(),
            Offline
        ));
        assert!(host.updates.is_empty());
        let mut changed = Fixture::new();
        changed.inspect = Some(store.clone());
        changed.versions = vec!["3".into(), "2".into()];
        changed.tray = bitmap(32, ImageFormat::Png);
        assert!(matches!(
            id().refresh(&store, &mut changed, 1..=5, false).unwrap(),
            Stale
        ));
        assert_eq!(
            store.read(|tx| id().cached_tray(tx)).unwrap().unwrap(),
            host.tray
        );
        changed.versions = vec!["2".into(); 4];
        changed.sticker.clear();
        assert!(id().refresh(&store, &mut changed, 1..=5, false).is_err());
        assert_eq!(store.read(|tx| id().lookup(tx)).unwrap().unwrap(), old);
        assert!(changed.updates.is_empty());
        changed.sticker = host.sticker;
        assert!(matches!(
            id().refresh(&store, &mut changed, 1..=5, false).unwrap(),
            Updated
        ));
        assert_eq!(changed.updates, vec![id()]);
        changed.inspect = None;
        drop(store);
        let store = local(&dir, false);
        assert_ne!(store.read(|tx| id().lookup(tx)).unwrap().unwrap(), old);
        assert_eq!(
            store.read(|tx| id().cached_tray(tx)).unwrap().unwrap(),
            changed.tray
        );
        assert!(store.write(|tx| id().uninstall(tx)).unwrap());
        assert!(store.read(|tx| id().cached_tray(tx)).unwrap().is_none());
        assert!(host.updates.is_empty());
    }
    #[test]
    fn avoid_cache_override_and_missing_media() {
        use super::super::ProviderRefresh::*;
        let dir = tempfile::tempdir().unwrap();
        let store = local(&dir, true);
        let mut host = Fixture::new();
        host.header = Some(cursor(
            &METADATA[..8],
            &["my pack", "Test", "Author", "tray.png", "", "", "v1", "1"],
        ));
        let plan = ProviderInstallation::fetch(&mut host, &id(), 1..=4).unwrap();
        store.write(|tx| plan.install(tx, false)).unwrap();
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=4, false).unwrap(),
            Transient(_)
        ));
        assert!(
            store
                .read(|tx| id().cached_sticker(tx, 0))
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=4, true).unwrap(),
            Repaired
        ));
        assert_eq!(
            store
                .read(|tx| id().cached_sticker(tx, 0))
                .unwrap()
                .unwrap(),
            plan.file(0).unwrap().bytes()
        );
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=4, true).unwrap(),
            Cached
        ));
    }
    #[test]
    fn repair_bad_digest_and_preserve_concurrent_removal() {
        use super::super::{ProviderRefresh::*, Table, provider::file_key};
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(local(&dir, true));
        let mut host = Fixture::new();
        let plan = ProviderInstallation::fetch(&mut host, &id(), 1..=4).unwrap();
        store.write(|tx| plan.install(tx, false)).unwrap();
        store
            .write(|tx| {
                tx.put(
                    Table::Checkpoints,
                    &file_key(tx.store, &id().encoded(), 1),
                    1,
                    b"broken",
                )
            })
            .unwrap();
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=4, false).unwrap(),
            Repaired
        ));
        assert_eq!(
            store
                .read(|tx| id().cached_sticker(tx, 1))
                .unwrap()
                .unwrap(),
            plan.file(1).unwrap().bytes()
        );
        host.versions = vec!["2".into(); 2];
        host.remove_during_query = Some(store.clone());
        assert!(matches!(
            id().refresh(&store, &mut host, 1..=4, false).unwrap(),
            Stale
        ));
        assert!(store.read(|tx| id().lookup(tx)).unwrap().is_none());
        assert!(store.read(|tx| id().cached_tray(tx)).unwrap().is_none());
        assert!(host.updates.is_empty());
    }
    #[test]
    fn flow_preserves_order_and_inherits_only_when_zero() {
        use super::super::{ProviderFlowRow as Row, ProviderPack};
        let row = |id, a00| Row {
            id,
            a00,
            pack: ProviderPack::default(),
        };
        let other = ProviderPackId {
            authority: "other".into(),
            ..id()
        };
        let mut rows = [
            row(id(), 0),
            row(other.clone(), 23),
            row(id(), -7),
            row(id(), 8),
        ];
        let fresh = ProviderPack {
            name: "updated".into(),
            ..Default::default()
        };
        assert_eq!(Row::apply_update(&mut rows, &id(), &fresh, 0), 3);
        assert_eq!(rows.each_ref().map(|r| r.a00), [0, 23, -7, -7]);
        assert!(rows[1] == row(other, 23));
        for i in [0, 2, 3] {
            assert_eq!(rows[i].pack, fresh);
        }
        assert_eq!(Row::apply_update(&mut rows, &id(), &fresh, 42), 3);
        assert_eq!(rows.each_ref().map(|r| r.a00), [42, 23, 42, 42]);
        assert_eq!(Row::apply_update(&mut [], &id(), &fresh, 0), 0);
    }
    #[test]
    fn picker_reopens_verified_files_and_rejects_a_partial_list() {
        use super::super::{PickerVisibility, ProviderFlowRow, provider::file_key};
        use crate::store::Table;
        let dir = tempfile::tempdir().unwrap();
        let plan = ProviderInstallation::fetch(&mut Fixture::new(), &id(), 2..=2).unwrap();
        let row = ProviderFlowRow {
            id: id(),
            pack: plan.pack().clone(),
            a00: 4,
        };
        let policy = PickerVisibility {
            pack_flag: 0,
            pack_type: "third_party",
            bsy: Some(false),
        };
        let load = |store: &ProtocolStore| {
            store
                .read(|tx| row.clone().load_cached(tx, &Default::default(), policy))
                .unwrap()
                .1
        };
        let store = local(&dir, true);
        assert!(load(&store).retained.is_empty());
        store.write(|tx| plan.install(tx, false)).unwrap();
        drop(store);
        let store = local(&dir, false);
        let content = load(&store);
        assert_eq!(content.retained, [0, 1]);
        assert_eq!(content.visible, Some(vec![0, 1]));
        let pending = store
            .read(|tx| {
                row.clone().load_cached(
                    tx,
                    &std::collections::HashMap::from([(id().encoded(), 0)]),
                    policy,
                )
            })
            .unwrap();
        assert_eq!(pending.0.progress, Some(0));
        assert_eq!(pending.1.visible, None);
        store
            .write(|tx| {
                tx.put(
                    Table::Checkpoints,
                    &file_key(tx.store, &id().encoded(), 1),
                    1,
                    b"broken",
                )
            })
            .unwrap();
        assert_eq!(load(&store).visible, Some(vec![]));
        assert!(
            store
                .read(|tx| id().cached_sticker(tx, 0))
                .unwrap()
                .is_some()
        );
        store
            .write(|tx| {
                tx.delete(Table::Checkpoints, &file_key(tx.store, &id().encoded(), 1))?;
                Ok(())
            })
            .unwrap();
        assert!(load(&store).retained.is_empty());
    }
    #[test]
    fn snapshot_routes_by_flags_and_generates_from_hidden_first_slot() {
        use super::super::{
            InstalledSticker, PackInstallation, PickerRequest, PickerSource, PickerTray,
            PickerVisibility,
        };
        let dir = tempfile::tempdir().unwrap();
        let store = local(&dir, true);
        let key = id().encoded();
        let mut req = PickerRequest {
            id: &key,
            third_party: true,
            a0x: false,
            visibility: PickerVisibility {
                pack_flag: 0,
                pack_type: "third_party",
                bsy: Some(false),
            },
            tray_target: true,
            was_limit_bytes: 1 << 20,
        };
        let bytes = bitmap(512, ImageFormat::WebP);
        let media = PackInstallation::prepare(
            key.clone(),
            vec![
                InstalledSticker {
                    premium: 1,
                    ..Default::default()
                },
                InstalledSticker::default(),
            ],
            [bytes.as_slice(), b"bad"],
            None,
            |_| None,
        )
        .unwrap();
        store
            .write(|tx| {
                assert!(media.save(tx, None)?);
                Ok(())
            })
            .unwrap();
        let load =
            |req: &PickerRequest<'_>| store.read(|tx| req.read(tx, &Default::default())).unwrap();
        assert!(load(&req).content.retained.is_empty());
        let plan = ProviderInstallation::fetch(&mut Fixture::new(), &id(), 2..=2).unwrap();
        store.write(|tx| plan.install(tx, false)).unwrap();
        let result = load(&req);
        assert_eq!(result.source, PickerSource::Provider);
        assert!(matches!(result.tray,PickerTray::Existing(t) if t==plan.tray()));
        for (third_party, a0x) in [(true, true), (false, true), (false, false)] {
            req.third_party = third_party;
            req.a0x = a0x;
            let result = load(&req);
            assert_eq!(result.source, PickerSource::Database);
            assert_eq!(result.content.visible, Some(vec![1]));
            let PickerTray::Generated(png) = result.tray else {
                panic!("missing png")
            };
            let image = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap();
            assert_eq!((image.width(), image.height()), (64, 64));
        }
        req.tray_target = false;
        let pending = store
            .read(|tx| req.read(tx, &std::collections::HashMap::from([(key.clone(), 0)])))
            .unwrap();
        assert_eq!(pending.progress, Some(0));
        assert_eq!(pending.content.visible, None);
        assert!(matches!(pending.tray, PickerTray::Missing));
        req.id = "invalid";
        req.third_party = true;
        assert!(load(&req).content.retained.is_empty());
    }
}
