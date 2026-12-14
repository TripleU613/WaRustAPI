//! Android 2.26.43.72 AB7 content-provider cursor conversion.
use super::{ProviderPack, ProviderPackId, ProviderSticker, WriteTx};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::ops::RangeInclusive;

/// First metadata cursor row. Supply optional columns only when their
/// Android column index is positive. Labels are never opened as paths.
#[derive(Default, Clone, Copy)]
pub struct ProviderMetadata<'a> {
    /// Returned sticker_pack_identifier, checked against the request.
    pub identifier: &'a str,
    /// PackageInfo.versionName.
    pub app_version: &'a str,
    /// sticker_pack_name.
    pub name: &'a str,
    /// sticker_pack_publisher.
    pub publisher: &'a str,
    /// sticker_pack_icon.
    pub icon: &'a str,
    /// android_play_store_link.
    pub play_link: Option<&'a str>,
    /// ios_app_download_link.
    pub ios_link: Option<&'a str>,
    /// Missing column and present empty value take different paths.
    pub image_data_version: Option<&'a str>,
    /// whatsapp_will_not_cache_stickers, as read by Cursor.getShort.
    pub avoid_cache: i16,
    /// animated_sticker_pack, as read by Cursor.getShort.
    pub animated: i16,
}

/// Output facts from the caller's WebP verifier, before metadata insertion.
/// Supply None on verification failure.
#[derive(Clone, Copy, Debug)]
pub struct ProviderWebp {
    /// Source file length.
    pub bytes: u64,
    /// Width and height.
    pub size: [u32; 2],
    /// 9ps.A02.
    pub frames: u32,
    /// 9ps.A01.
    pub minimum_frame_ms: u32,
    /// 9ps.A04.
    pub duration_ms: u64,
}

/// One sticker cursor row and its corresponding verified media.
#[derive(Clone, Copy)]
pub struct ProviderRow<'a> {
    /// sticker_file_name.
    pub file_name: &'a str,
    /// sticker_emoji before comma splitting.
    pub emoji: Option<&'a str>,
    /// Missing or null accessibility text is distinct from an empty label.
    pub accessibility: Option<&'a str>,
    /// Native WebP verification facts.
    pub webp: Option<ProviderWebp>,
    /// Final bytes after metadata insertion.
    pub canonical: &'a [u8],
    /// Expected AHF.A0I for the canonical bytes.
    pub plaintext_hash: &'a str,
    /// Optional AHF.A0F.
    pub image_part_hash: Option<&'a str>,
}

/// Prepared provider input. No store writes occur during validation.
pub struct ProviderImport<'a> {
    id: ProviderPackId,
    pack: ProviderPack,
    rows: Vec<(ProviderRow<'a>, Option<Vec<String>>)>,
}

macro_rules! redacted {
    ($t:ident) => {
        impl std::fmt::Debug for $t<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($t), "([redacted])"))
            }
        }
    };
}
redacted!(ProviderMetadata);
redacted!(ProviderRow);
redacted!(ProviderImport);

fn invalid(reason: &'static str) -> Error {
    Error::invalid("provider_sticker", reason)
}

// KmE.A0Y uses a word/whitespace character class and rejects two dots.
pub(super) fn label(s: &str) -> bool {
    !s.is_empty()
        && !s.contains("..")
        && s.chars().all(|c| {
            c.is_alphanumeric() || c.is_whitespace() || matches!(c, '_' | '-' | '.' | ',' | '\'')
        })
}
fn link(value: Option<&str>, hosts: &[&str]) -> bool {
    let Some(s) = value.filter(|v| !v.is_empty()) else {
        return true;
    };
    // ABy.A01 and 3q4.A1Y compare literal prefixes including the slash.
    s.strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(host, _)| hosts.contains(&host))
}

impl ProviderMetadata<'_> {
    /// AB7.A02 first-row validation and image data version digest.
    pub fn resolve(self, id: &ProviderPackId) -> Result<ProviderPack> {
        if !label(&id.authority)
            || !label(&id.identifier)
            || id.identifier.encode_utf16().count() > 128
            || self.identifier != id.identifier
            || self.app_version.is_empty()
        {
            return Err(invalid("invalid provider identity or version"));
        }
        if !label(self.icon)
            || [self.icon, self.name, self.publisher]
                .iter()
                .any(|s| !(1..=128).contains(&s.encode_utf16().count()))
        {
            return Err(invalid("invalid provider pack labels"));
        }
        if !link(self.play_link, &["play.google.com"])
            || !link(self.ios_link, &["itunes.apple.com", "apps.apple.com"])
        {
            return Err(invalid("invalid provider store link"));
        }
        if self.image_data_version == Some("") {
            return Err(invalid("empty image data version"));
        }
        // AB7.A02 03ee..0414, 00M.A05 and A07 hash both slash separators.
        let input = format!(
            "{}/{}/{}",
            id.encoded(),
            self.app_version,
            self.image_data_version.unwrap_or_default()
        );
        Ok(ProviderPack {
            name: self.name.into(),
            publisher: self.publisher.into(),
            image_data_hash: Some(hex::encode(Sha256::digest(input.as_bytes()))),
            avoid_cache: self.avoid_cache > 0,
            animated: self.animated > 0,
        })
    }
}

impl ProviderWebp {
    pub(super) fn check(self, animated: bool) -> Result<()> {
        // AB7.A01 0326..037e reads up to (limit + 1) KiB. ABy.A02
        // compares the truncated KiB count for the verified frame class.
        let kib = if animated { 500 } else { 100 };
        if self.bytes == 0 || self.bytes / 1024 > kib {
            return Err(invalid("invalid provider media size"));
        }
        if self.size != [512, 512] {
            return Err(invalid("invalid provider dimensions"));
        }
        if (self.frames > 1) != animated {
            return Err(invalid("provider animation class mismatch"));
        }
        if animated && (self.minimum_frame_ms < 8 || self.duration_ms > 10_000) {
            return Err(invalid("invalid provider frame timing"));
        }
        Ok(())
    }
}

pub(super) fn check_accessibility(text: Option<&str>, animated: bool) -> Result<()> {
    // AB7.A02 populates both ABK.A0C and A0V from the same column.
    let max = if animated { 250 } else { 125 };
    if text.is_some_and(|s| !(1..=max).contains(&s.encode_utf16().count())) {
        return Err(invalid("invalid provider accessibility label"));
    }
    Ok(())
}

pub(super) fn validate_row(row: &ProviderRow<'_>, animated: bool) -> Result<Option<Vec<String>>> {
    check_accessibility(row.accessibility, animated)?;
    if !label(row.file_name) {
        return Err(invalid("invalid provider file label"));
    }
    // AB7.A01 0172..0232 removes trailing empty fields only.
    let emojis = row.emoji.filter(|s| !s.is_empty()).map(|s| {
        let trimmed = s.trim_end_matches(',');
        if trimmed.is_empty() {
            Vec::new()
        } else {
            trimmed.split(',').take(4).map(str::to_owned).collect()
        }
    });
    if emojis.as_ref().is_some_and(|e| e.len() > 3) {
        return Err(invalid("too many provider emoji labels"));
    }
    row.webp
        .ok_or_else(|| invalid("provider WebP verification failed"))?
        .check(animated)?;
    Ok(emojis)
}
impl<'a> ProviderImport<'a> {
    /// Supply the inclusive range from AB7.A01 settings 0x42e4 and 0x43af.
    /// Media verification and canonical metadata insertion belong to the caller.
    pub fn prepare(
        id: &ProviderPackId,
        metadata: ProviderMetadata<'_>,
        rows: &[ProviderRow<'a>],
        counts: RangeInclusive<usize>,
    ) -> Result<Self> {
        let pack = metadata.resolve(id)?;
        if rows.is_empty() || !counts.contains(&rows.len()) {
            return Err(invalid("provider count outside configured range"));
        }
        let mut prepared = Vec::with_capacity(rows.len());
        for row in rows {
            let emojis = validate_row(row, pack.animated)?;
            prepared.push((*row, emojis));
        }
        Ok(Self {
            id: id.clone(),
            pack,
            rows: prepared,
        })
    }
    /// Pack header as it will be written.
    pub fn pack(&self) -> &ProviderPack {
        &self.pack
    }
    /// Source row and parsed emoji array in cursor order.
    pub fn row(&self, index: usize) -> Option<(&ProviderRow<'a>, Option<&[String]>)> {
        self.rows
            .get(index)
            .map(|(row, labels)| (row, labels.as_deref()))
    }
    /// Commit through A8w.A01 cache policy. Propagate errors for rollback.
    pub fn install(&self, tx: &mut WriteTx<'_>, override_avoid_cache: bool) -> Result<()> {
        let stickers = self
            .rows
            .iter()
            .map(|(row, labels)| ProviderSticker {
                bytes: row.canonical,
                plaintext_hash: row.plaintext_hash,
                image_part_hash: row.image_part_hash,
                emojis: labels.as_deref(),
            })
            .collect::<Vec<_>>();
        self.id
            .install(tx, &self.pack, &stickers, override_avoid_cache)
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
    fn id() -> ProviderPackId {
        ProviderPackId::parse("example demo").unwrap()
    }
    fn meta() -> ProviderMetadata<'static> {
        ProviderMetadata {
            identifier: "demo",
            app_version: "1.2",
            image_data_version: Some("3"),
            name: "Name",
            publisher: "publisher",
            icon: "tray.png",
            ..Default::default()
        }
    }
    const WEBP: ProviderWebp = ProviderWebp {
        bytes: 103423,
        size: [512, 512],
        frames: 1,
        minimum_frame_ms: 0,
        duration_ms: 0,
    };
    fn row() -> ProviderRow<'static> {
        ProviderRow {
            file_name: "row.webp",
            emoji: Some("a,,b,,,"),
            accessibility: None,
            webp: Some(WEBP),
            canonical: b"abc",
            plaintext_hash: "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=",
            image_part_hash: None,
        }
    }
    #[test]
    fn metadata_hash_and_boundaries() {
        let m = meta();
        assert_eq!(
            m.resolve(&id()).unwrap().image_data_hash.as_deref(),
            Some("169063b1752a0830ab775af97e93219353cc7cf8c44c8a18fb9ba2a83ff77f4d")
        );
        for bad in [
            ProviderMetadata {
                identifier: "wrong",
                ..m
            },
            ProviderMetadata {
                app_version: "",
                ..m
            },
            ProviderMetadata { icon: "a..b", ..m },
            ProviderMetadata { publisher: "", ..m },
            ProviderMetadata {
                image_data_version: Some(""),
                ..m
            },
            ProviderMetadata {
                play_link: Some("https://play.google.com.example/"),
                ..m
            },
            ProviderMetadata {
                ios_link: Some("https://apps.apple.com"),
                ..m
            },
        ] {
            assert!(bad.resolve(&id()).is_err());
        }
        let mut good = ProviderMetadata {
            image_data_version: None,
            play_link: Some("http://play.google.com/a"),
            ios_link: Some("https://itunes.apple.com/b"),
            ..m
        };
        let text = "🌟".repeat(64);
        good.name = &text;
        assert!(good.resolve(&id()).is_ok());
        let long = format!("{text}a");
        good.name = &long;
        assert!(good.resolve(&id()).is_err());
    }
    #[test]
    fn animation_and_size_edges() {
        let a = ProviderWebp {
            bytes: 513023,
            frames: 2,
            minimum_frame_ms: 8,
            duration_ms: 10000,
            ..WEBP
        };
        assert!(a.check(true).is_ok());
        assert!(WEBP.check(false).is_ok());
        assert!(a.check(false).is_err());
        assert!(WEBP.check(true).is_err());
        assert!(
            ProviderWebp {
                bytes: 103424,
                ..WEBP
            }
            .check(false)
            .is_err()
        );
        for bad in [
            ProviderWebp {
                size: [512, 511],
                ..a
            },
            ProviderWebp {
                minimum_frame_ms: 7,
                ..a
            },
            ProviderWebp {
                duration_ms: 10001,
                ..a
            },
            ProviderWebp { bytes: 513024, ..a },
        ] {
            assert!(bad.check(true).is_err());
        }
    }
    #[test]
    fn cursor_limits_and_emoji_arrays() {
        let text = "🌟".repeat(63);
        for bad in [
            ProviderRow {
                webp: None,
                ..row()
            },
            ProviderRow {
                file_name: "x/y",
                ..row()
            },
            ProviderRow {
                emoji: Some("a,b,c,d,"),
                ..row()
            },
            ProviderRow {
                accessibility: Some(""),
                ..row()
            },
            ProviderRow {
                accessibility: Some(&text),
                ..row()
            },
        ] {
            assert!(ProviderImport::prepare(&id(), meta(), &[bad], 1..=1).is_err());
        }
        let rows = [
            row(),
            ProviderRow {
                emoji: Some(",,,"),
                ..row()
            },
            ProviderRow {
                emoji: Some(""),
                ..row()
            },
        ];
        assert!(ProviderImport::prepare(&id(), meta(), &rows, 4..=5).is_err());
        assert!(ProviderImport::prepare(&id(), meta(), &rows, 1..=2).is_err());
        let import = ProviderImport::prepare(&id(), meta(), &rows, 3..=3).unwrap();
        assert_eq!(import.row(0).unwrap().1.unwrap(), ["a", "", "b"]);
        assert!(import.row(1).unwrap().1.unwrap().is_empty());
        assert!(import.row(2).unwrap().1.is_none());
        assert!(import.row(3).is_none());
    }
    #[test]
    fn staged_import_installs_with_joined_labels() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("cursor.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([34; 32]))),
            create: true,
        })
        .unwrap();
        let import = ProviderImport::prepare(&id(), meta(), &[row()], 1..=1).unwrap();
        store.write(|tx| import.install(tx, false)).unwrap();
        store
            .read(|tx| {
                assert_eq!(id().lookup(tx)?.as_ref(), Some(import.pack()));
                assert_eq!(id().cached_sticker(tx, 0)?.unwrap(), b"abc");
                assert_eq!(
                    ProviderMapping::lookup(tx, row().plaintext_hash)?
                        .unwrap()
                        .emojis,
                    "a  b"
                );
                Ok(())
            })
            .unwrap();
    }
}
