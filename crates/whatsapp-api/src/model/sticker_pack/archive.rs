//! In-memory sticker pack reader for already decrypted local ZIP bytes.
mod animation;
mod batch;
pub use animation::PackAnimation;
pub use batch::PackDisplay;
mod content;
pub(crate) use content::webp as webp_content_hash;
mod display;
mod encode;
mod install;
mod properties;
mod rewrite;
use super::StickerPack;
pub use display::{StickerMetadata, StickerTrait};
pub use properties::StickerDisplay;
pub use rewrite::PackAnimationRewrite;
use std::{
    collections::HashMap,
    io::{Cursor, Read},
};
use zip::ZipArchive;

// Android 2.26.43.72 9IM.<init> and A00 001a, 00e2, 01fc.
const MAX_FILES: usize = 65;
const BLOCK: u64 = 8192;
// Local allocation limits in addition to the supplied Android setting.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_RECORDS: usize = 256;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n"; // 9iw.<clinit>

/// Format routed to an external validator by Android 1wO.A00.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackMedia {
    /// image/webp, validated by 9KC in Android.
    WebP,
    /// application/was, validated by 9KD in Android.
    Was,
}

/// Local archive errors exclude private labels and contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PackArchiveError {
    /// Unreadable, overlapping or inconsistent archive.
    #[error("invalid sticker archive")]
    Invalid,
    /// Non-relative, ambiguous or non-regular entry.
    #[error("invalid sticker archive label")]
    Label,
    /// Count or byte budget exceeded.
    #[error("sticker archive limit exceeded")]
    Limit,
    /// PNG signature or caller-supplied validation failed.
    #[error("sticker archive media rejected")]
    Media,
    /// A manifest label does not resolve to a supported file.
    #[error("missing sticker archive entry")]
    Missing,
}

struct PackFile {
    bytes: Vec<u8>,
    hash: std::sync::OnceLock<String>,
}
impl PackFile {
    fn digest(&self) -> &str {
        use sha2::{Digest, Sha256};
        // MXA.A03 -> Kls.A14, MXA.A04/A06, Base64 flag 2 (NO_WRAP).
        self.hash.get_or_init(|| {
            crate::registration::token::standard_base64_padded(&Sha256::digest(&self.bytes))
        })
    }
}

/// Android 2.26.43.72 90t.A00 constructor inputs for one manifest position.
pub struct PackStickerInfo<'a> {
    /// AHF.A02 and A05 defaults, independent of the decoded image size.
    pub nominal_size: [u16; 2],
    /// AHF.A00, zero when unavailable.
    pub byte_length: usize,
    /// AHF.A0I, padded Base64 of the file digest when available.
    pub sha256_base64: Option<&'a str>,
}
impl std::fmt::Debug for PackStickerInfo<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackStickerInfo([redacted])")
    }
}

/// Existing validated entries indexed in manifest order. No paths are opened.
pub struct PackArchive {
    pack_id: String,
    details: crate::store::sticker_pack::PackDetails,
    mime_types: Vec<String>,
    tray_required: bool,
    files: Vec<PackFile>,
    stickers: Vec<Option<usize>>,
    tray: Option<usize>,
    handlers: Vec<Option<PackMedia>>,
    lottie: Vec<bool>,
    labels: Vec<(String, String)>,
}
impl std::fmt::Debug for PackArchive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackArchive([redacted])")
    }
}
impl PackArchive {
    /// Look up an item by zero-based manifest position.
    pub fn sticker(&self, index: usize) -> Option<&[u8]> {
        self.stickers
            .get(index)
            .copied()
            .flatten()
            .map(|i| self.files[i].bytes.as_slice())
    }
    /// Return metadata even for missing preview files. Only out-of-range
    /// indices return None. Repeated references share a cached digest.
    pub fn sticker_info(&self, index: usize) -> Option<PackStickerInfo<'_>> {
        let file = self.stickers.get(index)?.map(|i| &self.files[i]);
        Some(PackStickerInfo {
            // 90t.A00 sets v34 and v35 to 0x200, v37 to file length
            // or zero via 0288, and v21 to the digest or null.
            nominal_size: [512; 2],
            byte_length: file.map_or(0, |f| f.bytes.len()),
            sha256_base64: file.map(PackFile::digest),
        })
    }
    /// Hash the sticker content using its manifest MIME type. Pass the
    /// Android WAS extraction budget in bytes, ignored for WebP. Unavailable
    /// files, unsupported types or unreadable animations yield None.
    /// The caller must have validated the media before requesting this hash.
    pub fn content_sha256_base64(&self, index: usize, was_limit_bytes: u64) -> Option<String> {
        let bytes = self.sticker(index)?;
        match self.handlers.get(index)? {
            Some(PackMedia::WebP) => Some(content::webp(bytes)),
            Some(PackMedia::Was) => content::was(bytes, was_limit_bytes),
            None => None,
        }
    }
    /// Iterate in manifest order, retaining unavailable preview slots.
    pub fn sticker_slots(&self) -> impl ExactSizeIterator<Item = Option<&[u8]>> {
        self.stickers
            .iter()
            .map(|index| index.map(|i| self.files[i].bytes.as_slice()))
    }
    /// Tray bytes if the manifest specifies a tray label.
    pub fn tray(&self) -> Option<&[u8]> {
        self.tray.map(|i| self.files[i].bytes.as_slice())
    }
}

fn relative(label: &str) -> bool {
    !label.contains(['\\', ':', '\0']) && label.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

impl StickerPack {
    /// Read a supplied plaintext ZIP, using setting 0x76c in KiB.
    /// Supply a local validator for WebP and WAS. A false result rejects
    /// the whole pack. The validator can run before a later entry fails.
    /// Callers are responsible for authenticating the archive first.
    pub fn read_archive(
        &self,
        bytes: &[u8],
        limit_kib: u32,
        validate: impl FnMut(PackMedia, &[u8]) -> bool,
    ) -> Result<PackArchive, PackArchiveError> {
        self.resolve_archive(bytes, limit_kib, validate, false)
    }

    /// Map a previously authenticated plaintext ZIP for display. Missing or
    /// non-child manifest references have no bytes. Entry validation, KiB
    /// limits and the supplied WebP/WAS checks are identical to read_archive.
    pub fn preview_archive(
        &self,
        bytes: &[u8],
        limit_kib: u32,
        validate: impl FnMut(PackMedia, &[u8]) -> bool,
    ) -> Result<PackArchive, PackArchiveError> {
        self.resolve_archive(bytes, limit_kib, validate, true)
    }

    fn resolve_archive(
        &self,
        bytes: &[u8],
        limit_kib: u32,
        mut validate: impl FnMut(PackMedia, &[u8]) -> bool,
        preview: bool,
    ) -> Result<PackArchive, PackArchiveError> {
        use PackArchiveError::*;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(Limit);
        }
        let per = u64::from(limit_kib) * 1024;
        let total = (per * MAX_FILES as u64).min(MAX_BYTES);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Invalid)?;
        if zip.len() > MAX_RECORDS {
            return Err(Limit);
        }
        if zip.has_duplicate_names() {
            return Err(Label);
        }
        if zip.has_overlapping_entries().map_err(|_| Invalid)? {
            return Err(Invalid);
        }
        let mut files = Vec::new();
        let mut names = HashMap::new();
        let mut used = 0u64;
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).map_err(|_| Invalid)?;
            let name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| Label)?
                .to_owned();
            if entry.is_symlink() || !relative(name.strip_suffix('/').unwrap_or(&name)) {
                return Err(Label);
            }
            if entry.is_dir() {
                continue;
            }
            if !entry.is_file()
                || entry
                    .unix_mode()
                    .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000))
            {
                return Err(Label);
            }
            // KbG.A08 / 0Cf.A0a take the final extension without case folding.
            let Some((_, ext)) = name.rsplit_once('.') else {
                continue;
            };
            let media = match ext {
                "png" => None,
                "webp" => Some(PackMedia::WebP),
                "was" => Some(PackMedia::Was),
                _ => continue,
            };
            // 9IM.A00 checks the next block before each read. Refuse
            // partial files rather than accepting a truncated prefix.
            let size = entry.size();
            let available = per.min(total.saturating_sub(used)).saturating_sub(BLOCK);
            if files.len() >= MAX_FILES || per < BLOCK || total < used + BLOCK || size > available {
                return Err(Limit);
            }
            let mut data = Vec::new();
            entry
                .by_ref()
                .take(size + 1)
                .read_to_end(&mut data)
                .map_err(|_| Invalid)?;
            if data.len() as u64 != size {
                return Err(Invalid);
            }
            // 9IM.A00 017c–01f8 checks PNG directly, else A2b.A05.
            let valid = match media {
                None => data.starts_with(PNG),
                Some(kind) => validate(kind, &data),
            };
            if !valid {
                return Err(Media);
            }
            names.insert(name, files.len());
            files.push(PackFile {
                bytes: data,
                hash: std::sync::OnceLock::new(),
            });
            used += size;
        }
        // 90t.A00 resolves the tray and each A1K.A04 relative to the pack.
        let lookup = |label: &str| {
            // 9eU.A00 requires the canonical parent to be the pack directory.
            let resolved = if !relative(label) || label.contains('/') {
                Err(Label)
            } else {
                names.get(label).copied().ok_or(Missing)
            };
            // 90t.A00 016e clears the file, 0278 still appends the item.
            // At 02a2 a failed tray lookup resumes mapping without a path.
            if preview {
                Ok(resolved.ok())
            } else {
                resolved.map(Some)
            }
        };
        let tray = if self.tray_icon_file_name.is_empty() {
            None
        } else {
            lookup(&self.tray_icon_file_name)?
        };
        let stickers = self
            .stickers
            .iter()
            .map(|s| lookup(&s.file_name))
            .collect::<Result<_, _>>()?;
        // 90t.A00 uses A1K.A05 for 1wO.A00 independently of extension.
        let handlers = self
            .stickers
            .iter()
            .map(|s| match s.mime_type.as_str() {
                "image/webp" => Some(PackMedia::WebP),
                "application/was" => Some(PackMedia::Was),
                _ => None,
            })
            .collect();
        Ok(PackArchive {
            pack_id: self.id.clone(),
            // 90t.A00 0068..00bc and 02b0..02ca set the explicit type.
            details: crate::store::sticker_pack::PackDetails {
                name: Some(self.name.clone()),
                publisher: Some(self.publisher.clone()),
                description: Some(self.description.clone()),
                pack_type: Some(
                    match self.origin {
                        super::PackOrigin::FirstParty => "first_party",
                        super::PackOrigin::ThirdParty => "third_party",
                        super::PackOrigin::UserCreated => "user_created",
                    }
                    .into(),
                ),
                ..Default::default()
            },
            mime_types: self.stickers.iter().map(|s| s.mime_type.clone()).collect(),
            tray_required: !self.tray_icon_file_name.is_empty(),
            handlers,
            labels: self
                .stickers
                .iter()
                .map(|s| (s.emoji_label(), s.accessibility_label.clone()))
                .collect(),
            lottie: self.stickers.iter().map(|s| s.lottie).collect(),
            files,
            stickers,
            tray,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PackOrigin, PackSticker};
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    pub(super) fn pack(labels: &[&str]) -> StickerPack {
        StickerPack {
            id: String::new(),
            name: String::new(),
            publisher: String::new(),
            stickers: labels
                .iter()
                .map(|&label| PackSticker {
                    file_name: label.into(),
                    animated: false,
                    emojis: Vec::new(),
                    accessibility_label: String::new(),
                    lottie: false,
                    mime_type: String::new(),
                })
                .collect(),
            file_length: None,
            caption: None,
            description: String::new(),
            key_timestamp_ms: None,
            tray_icon_file_name: String::new(),
            thumbnail: None,
            image_data_hash: String::new(),
            pack_size: 1,
            origin: PackOrigin::FirstParty,
            origin_code: None,
        }
    }
    pub(super) fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, data) in entries {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    #[test]
    fn manifest_install_reopens_with_ordered_labels_and_files() {
        use crate::{
            model::ids::AccountId,
            store::{
                MasterKey, OpenOptions, ProtocolStore, StaticKeySource, sticker_pack::InstalledPack,
            },
        };
        let mut p = pack(&["b.webp", "a.webp", "b.webp"]);
        p.id = "local-fixture".into();
        p.name = "Sample".into();
        p.publisher = "Creator".into();
        p.description = "Private description".into();
        p.origin = PackOrigin::UserCreated;
        p.tray_icon_file_name = "icon.png".into();
        for s in &mut p.stickers {
            s.mime_type = "image/webp".into();
        }
        p.stickers[0].emojis = vec!["⭐".into(), "☀".into()];
        p.stickers[1].accessibility_label = "hello".into();
        p.stickers[2].mime_type = "application/other".into();
        p.stickers[2].lottie = true;
        let input = archive(&[
            ("a.webp", b"first"),
            ("icon.png", PNG),
            ("b.webp", b"second"),
        ]);
        let resolved = p.read_archive(&input, 16, |_, _| true).unwrap();
        p.id.clear();
        p.stickers.clear();
        let mut probes = vec![];
        let install = resolved
            .installation(0, |b| {
                probes.push(b.to_vec());
                Some(1)
            })
            .unwrap();
        assert_eq!(probes, vec![b"second".to_vec(), b"first".to_vec()]);
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("archive.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [59; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        assert!(store.write(|tx| install.save(tx, None)).unwrap());
        let marker = || {
            store
                .read(|tx| Ok(InstalledPack::catalog(tx)?[0].1))
                .unwrap()
        };
        assert!(marker());
        assert!(
            store
                .write(|tx| install.pack().set_unseen(tx, false))
                .unwrap()
        );
        assert!(!store.write(|tx| install.save(tx, None)).unwrap());
        assert!(!marker());
        assert!(
            store
                .write(|tx| install.save(tx, Some(install.pack())))
                .unwrap()
        );
        assert!(marker());
        drop(store);
        open(false)
            .read(|tx| {
                let saved = InstalledPack::read(tx, "local-fixture")?.unwrap();
                assert_eq!(saved.id(), "local-fixture");
                assert_eq!(saved.details().name.as_deref(), Some("Sample"));
                assert_eq!(saved.details().publisher.as_deref(), Some("Creator"));
                assert_eq!(
                    saved.details().description.as_deref(),
                    Some("Private description")
                );
                assert_eq!(saved.details().resolved_type(false), "user_created");
                assert_eq!(saved.details().created_by_me, None);
                let rows = saved.rows();
                assert_eq!(rows.len(), 3);
                assert_eq!(rows[0].emojis.as_deref(), Some("⭐, ☀"));
                assert_eq!(rows[1].accessibility_text.as_deref(), Some("hello"));
                assert_eq!(rows[2].accessibility_text.as_deref(), Some(""));
                assert_eq!(
                    (rows[1].width, rows[1].height, rows[1].file_size),
                    (512, 512, 5)
                );
                assert_eq!(rows[0].plain_file_hash, rows[2].plain_file_hash);
                assert_eq!(
                    rows[0].hash_of_image_part,
                    resolved.content_sha256_base64(0, 0)
                );
                assert!(rows[0].hash_of_image_part.is_some());
                assert!(rows[2].hash_of_image_part.is_none());
                assert_eq!(rows[2].mime_type.as_deref(), Some("application/other"));
                assert!(rows[2].is_lottie && saved.header().animated);
                assert_eq!(saved.header().size, 17 + PNG.len() as i64);
                assert_eq!(saved.tray_bytes(tx)?.as_deref(), Some(PNG));
                for i in 0..3 {
                    assert_eq!(saved.sticker_bytes(tx, i)?.as_deref(), resolved.sticker(i));
                }
                Ok(())
            })
            .unwrap();
    }
    #[test]
    fn manifest_install_rejects_missing_named_tray_and_sticker_before_decode() {
        let mut p = pack(&["a.webp"]);
        p.id = "p".into();
        let input = archive(&[("a.webp", b"x")]);
        p.tray_icon_file_name = "gone.png".into();
        let missing = p.preview_archive(&input, 16, |_, _| true).unwrap();
        assert!(missing.installation(0, |_| unreachable!()).is_err());
        p.tray_icon_file_name.clear();
        p.stickers[0].file_name = "gone.webp".into();
        let missing = p.preview_archive(&input, 16, |_, _| true).unwrap();
        assert!(missing.installation(0, |_| unreachable!()).is_err());
    }
    #[test]
    fn install_preserves_duplicate_slots_and_rejects_missing_preview_media() {
        use crate::store::sticker_pack::{InstalledSticker, PackInstallation};
        let mut p = pack(&["a.webp", "a.webp"]);
        p.tray_icon_file_name = "icon.png".into();
        let input = archive(&[("a.webp", b"sample"), ("icon.png", PNG)]);
        let loaded = p.read_archive(&input, 16, |_, _| true).unwrap();
        let install = PackInstallation::from_archive(
            "p".into(),
            vec![InstalledSticker::default(); 2],
            &loaded,
            |_| None,
        )
        .unwrap();
        assert_eq!(install.pack().header().size, 12 + PNG.len() as i64);
        assert_eq!(
            install.pack().rows()[1].plain_file_hash.as_deref(),
            loaded.sticker_info(1).unwrap().sha256_base64
        );
        p.stickers[0].file_name = "missing.webp".into();
        let partial = p.preview_archive(&input, 16, |_, _| true).unwrap();
        assert!(
            PackInstallation::from_archive(
                "p".into(),
                vec![InstalledSticker::default(); 2],
                &partial,
                |_| None
            )
            .is_err()
        );
    }

    #[test]
    fn manifest_order_references_and_tray() {
        let mut p = pack(&["b.was", "a.webp", "b.was"]);
        p.tray_icon_file_name = "icon.png".into();
        let input = archive(&[
            ("ignored.txt", b"x"),
            ("a.webp", b"first"),
            ("icon.png", PNG),
            ("b.was", b"second"),
        ]);
        let mut calls = vec![];
        let result = p
            .read_archive(&input, 16, |kind, bytes| {
                calls.push(kind);
                matches!(
                    (kind, bytes),
                    (PackMedia::WebP, b"first") | (PackMedia::Was, b"second")
                )
            })
            .unwrap();
        assert_eq!(calls, [PackMedia::WebP, PackMedia::Was]);
        assert_eq!(result.sticker(0), Some(b"second".as_slice()));
        assert_eq!(result.sticker(1), Some(b"first".as_slice()));
        assert_eq!(result.sticker(2), result.sticker(0));
        assert_eq!(result.sticker(3), None);
        assert_eq!(result.tray(), Some(PNG));
        assert_eq!(format!("{result:?}"), "PackArchive([redacted])");
    }
    #[test]
    fn preview_preserves_unresolved_positions_and_repeated_references() {
        let mut p = pack(&["missing.png", "ok.png", "sub/i.png", "", "ok.png"]);
        p.tray_icon_file_name = "absent.png".into();
        let input = archive(&[("ok.png", PNG), ("sub/i.png", PNG)]);
        let result = p.preview_archive(&input, 16, |_, _| false).unwrap();
        assert_eq!(result.tray(), None);
        assert_eq!(result.sticker_slots().len(), 5);
        assert_eq!(
            result.sticker_slots().collect::<Vec<_>>(),
            [None, Some(PNG), None, None, Some(PNG)]
        );
        assert_eq!(result.sticker(4), Some(PNG));
        assert!(matches!(
            p.read_archive(&input, 16, |_, _| false),
            Err(PackArchiveError::Missing)
        ));
        p.tray_icon_file_name = "ok.png".into();
        assert_eq!(
            p.preview_archive(&input, 16, |_, _| false).unwrap().tray(),
            Some(PNG)
        );
    }
    #[test]
    fn preview_still_checks_unreferenced_entries() {
        let p = pack(&["missing.png"]);
        for (name, expected) in [
            ("../bad.png", PackArchiveError::Label),
            ("bad.webp", PackArchiveError::Media),
            ("bad.png", PackArchiveError::Media),
        ] {
            assert_eq!(
                p.preview_archive(&archive(&[(name, b"bad")]), 16, |_, _| false)
                    .unwrap_err(),
                expected
            );
        }
    }
    #[test]
    fn sticker_info_distinguishes_unavailable_empty_and_out_of_range() {
        let p = pack(&["missing.png", "empty.was", "ok.png", "ok.png"]);
        let input = archive(&[("ok.png", PNG), ("empty.was", b"")]);
        let result = p.preview_archive(&input, 16, |_, _| true).unwrap();
        let missing = result.sticker_info(0).unwrap();
        assert_eq!(missing.nominal_size, [512, 512]);
        assert_eq!((missing.byte_length, missing.sha256_base64), (0, None));
        let empty = result.sticker_info(1).unwrap();
        assert_eq!(empty.byte_length, 0);
        assert_eq!(
            empty.sha256_base64,
            Some("47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=")
        );
        let info = result.sticker_info(2).unwrap();
        assert_eq!(info.byte_length, 8);
        assert_eq!(
            info.sha256_base64,
            Some("TEtqO+ExSrhhOL70MU3eAi5gCWDYaJosj4YxgC0g2rY=")
        );
        assert!(std::ptr::eq(
            info.sha256_base64.unwrap(),
            result.sticker_info(3).unwrap().sha256_base64.unwrap()
        ));
        assert!(result.sticker_info(4).is_none());
        assert_eq!(format!("{info:?}"), "PackStickerInfo([redacted])");
    }
    #[test]
    fn digest_includes_trailing_bytes_after_android_read_block() {
        let input = archive(&[("a.webp", &[42; 8193])]);
        let result = pack(&["a.webp"])
            .read_archive(&input, 32, |_, _| true)
            .unwrap();
        let info = result.sticker_info(0).unwrap();
        assert_eq!(info.byte_length, 8193);
        assert_eq!(
            info.sha256_base64,
            Some("ODQsI9A/OEHovRl40YOxOg3HnRmC9OhslPtzwJK+t7k=")
        );
    }
    #[test]
    fn content_uses_manifest_type_and_inner_animation_only() {
        let mut p = pack(&["a.was", "a.was", "b.webp", "missing.webp"]);
        p.stickers[0].mime_type = "application/was".into();
        p.stickers[2].mime_type = "image/webp".into();
        p.stickers[3].mime_type = "image/webp".into();
        let animation = br#"{"metadata":{"x":{}},"v":"a b", "userMetadata":{"y":1}}"#;
        let inner = archive(&[
            ("animation/animation.json.overridden_metadata", b"{}"),
            ("animation/animation.json", animation),
        ]);
        let input = archive(&[("a.was", &inner), ("b.webp", b"RIFF1234WEBPEXIFstuff")]);
        let result = p.preview_archive(&input, 32, |_, _| true).unwrap();
        let limit = 8192 + animation.len() as u64;
        assert_eq!(
            result.content_sha256_base64(0, limit).as_deref(),
            Some("ur/WUJvjtES16rdZAru0wiMOATjEZ3Lw9EXzrr7qe9Q=")
        );
        assert_eq!(result.content_sha256_base64(0, limit - 1), None);
        assert_eq!(result.content_sha256_base64(1, limit), None);
        assert_eq!(
            result.content_sha256_base64(2, 0).as_deref(),
            Some("lRTfEcTu7ebAzdop4LKPl7qUR0snp6iGTMXxwO4MRw4=")
        );
        assert_eq!(result.content_sha256_base64(3, 0), None);
        assert_eq!(result.content_sha256_base64(4, 0), None);
    }
    #[test]
    fn references_require_direct_children() {
        let name = "sub/icon.png";
        let input = archive(&[(name, PNG)]);
        assert!(matches!(
            pack(&[name]).read_archive(&input, 16, |_, _| false),
            Err(PackArchiveError::Label)
        ));
    }
    #[test]
    fn malformed_entries_never_yield_partial_packs() {
        use PackArchiveError::*;
        let p = pack(&["icon.png"]);
        for (name, data, reason) in [
            ("ICON.PNG", PNG, Missing),
            ("icon.png", &PNG[..7], Media),
            ("icon.png", b"bad data", Media),
            ("../icon.png", PNG, Label),
        ] {
            assert_eq!(
                p.read_archive(&archive(&[(name, data)]), 16, |_, _| panic!())
                    .unwrap_err(),
                reason
            );
        }
        let input = archive(&[("icon.png", PNG), ("a.webp", b"bad")]);
        assert_eq!(p.read_archive(&input, 16, |_, _| false).unwrap_err(), Media);
        assert_eq!(
            p.read_archive(b"not a zip", 16, |_, _| true).unwrap_err(),
            Invalid
        );
    }
    #[test]
    fn file_budget_reserves_a_block() {
        let p = pack(&["a.webp"]);
        for n in [1023, 1024, 1025] {
            let data = vec![0; n];
            let input = archive(&[("a.webp", &data)]);
            let result = p.read_archive(&input, 9, |_, _| true);
            if n > 1024 {
                assert_eq!(result.unwrap_err(), PackArchiveError::Limit);
            } else {
                assert_eq!(result.unwrap().sticker(0), Some(data.as_slice()));
            }
        }
    }
    #[test]
    fn count_applies_to_accepted_files() {
        let names: Vec<_> = (0..66).map(|i| format!("a{i}.png")).collect();
        let files: Vec<_> = names.iter().map(|s| (s.as_str(), PNG)).collect();
        let p = pack(&["a0.png"]);
        assert!(
            p.read_archive(&archive(&files[..65]), 16, |_, _| panic!())
                .is_ok()
        );
        assert_eq!(
            p.read_archive(&archive(&files), 16, |_, _| panic!())
                .unwrap_err(),
            PackArchiveError::Limit
        );
    }
}
