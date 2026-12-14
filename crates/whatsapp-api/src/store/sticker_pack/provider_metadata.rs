//! Offline AB7.A01 provider preparation, Android 2.26.43.72.
//! The native WebpUtils container layout is inferred. Keep the exact-byte
//! ProviderImport::prepare_media entry point for host-supplied output.
use super::{
    ProviderMetadata, ProviderPack, ProviderPackId, ProviderRow, ProviderSticker, ProviderTray,
    ProviderWebp, TrayReview, WriteTx,
};
use crate::{
    Error, Result,
    model::sticker_pack::{StickerMetadata, webp_content_hash},
    registration::token::standard_base64_padded,
};
use sha2::{Digest, Sha256};
use std::{io::Cursor, ops::RangeInclusive};

/// One cursor row with the original provider asset.
#[derive(Clone, Copy)]
pub struct ProviderSource<'a> {
    /// File label, never opened.
    pub file_name: &'a str,
    /// Unsplit sticker_emoji column.
    pub emoji: Option<&'a str>,
    /// Optional sticker_accessibility_text.
    pub accessibility: Option<&'a str>,
    /// Original WebP before metadata insertion.
    pub bytes: &'a [u8],
}

/// Prepared WebP with separate source, full-file and image-part digests.
pub struct ProviderFile {
    bytes: Vec<u8>,
    raw: String,
    full: String,
    visual: String,
    labels: Option<Vec<String>>,
}
impl ProviderFile {
    /// Complete RIFF bytes, including the new EXIF chunk.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// AB7.A01 stores the original file digest in AGV.
    pub fn source_hash(&self) -> &str {
        &self.raw
    }
    /// AHF.A0I after metadata insertion.
    pub fn plaintext_hash(&self) -> &str {
        &self.full
    }
    /// AHF.A0F via the WebP content handler.
    pub fn image_part_hash(&self) -> &str {
        &self.visual
    }
}

/// Fully owned provider pack staged before opening a write transaction.
pub struct ProviderInstallation {
    id: ProviderPackId,
    pack: ProviderPack,
    files: Vec<ProviderFile>,
    tray: Vec<u8>,
}
macro_rules! redacted {
    ($t:ty) => {
        impl std::fmt::Debug for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("Provider media ([redacted])")
            }
        }
    };
}
redacted!(ProviderSource<'_>);
redacted!(ProviderFile);
redacted!(ProviderInstallation);

fn invalid() -> Error {
    Error::invalid("provider_sticker", "invalid WebP metadata container")
}
fn hash(bytes: &[u8]) -> String {
    standard_base64_padded(&Sha256::digest(bytes))
}

impl ProviderInstallation {
    /// Prepare original provider files using the inferred EXIF layout.
    /// Pass runtime count bounds and the tray review result for this icon.
    pub fn prepare(
        id: &ProviderPackId,
        metadata: ProviderMetadata<'_>,
        tray: &[u8],
        review: TrayReview<'_>,
        sources: &[ProviderSource<'_>],
        counts: RangeInclusive<usize>,
    ) -> Result<Self> {
        let pack = metadata.resolve(id)?;
        ProviderTray::decode(tray, review)?;
        if sources.is_empty() || !counts.contains(&sources.len()) {
            return Err(Error::invalid(
                "provider_sticker",
                "provider count outside configured range",
            ));
        }
        let mut staged = Self::empty(id, pack, tray.to_vec());
        for source in sources {
            staged.append(metadata, *source)?;
        }
        Ok(staged)
    }
    pub(super) fn empty(id: &ProviderPackId, pack: ProviderPack, tray: Vec<u8>) -> Self {
        Self {
            id: id.clone(),
            pack,
            files: Vec::new(),
            tray,
        }
    }
    pub(super) fn append(
        &mut self,
        metadata: ProviderMetadata<'_>,
        source: ProviderSource<'_>,
    ) -> Result<()> {
        let id = &self.id;
        let pack = &self.pack;
        let facts = ProviderWebp::decode(source.bytes, pack.animated)?;
        let raw = hash(source.bytes);
        let row = ProviderRow {
            file_name: source.file_name,
            accessibility: source.accessibility,
            emoji: source.emoji,
            webp: Some(facts),
            canonical: source.bytes,
            plaintext_hash: &raw,
            image_part_hash: None,
        };
        let labels = super::provider_input::validate_row(&row, pack.animated)?;
        // AB7.A01 0274..02ec supplies A3b.A01 as the pack ID,
        // ABK.A0Q/A0O as store links, and no maker or avatar flags.
        let values = StickerMetadata {
            pack_id: Some(id.encoded()),
            pack_name: Some(pack.name.clone()),
            publisher: Some(pack.publisher.clone()),
            android_link: metadata
                .play_link
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            ios_link: metadata
                .ios_link
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            avatar_template: None,
            avatar_style: None,
            avatar_revision: None,
            origin_pack_id: None,
            emojis: labels.clone().unwrap_or_default(),
            accessibility_text: source.accessibility.unwrap_or_default().to_owned(),
            traits: vec![],
            maker_source: 0,
            premium: 0,
            sound_sha256: None,
        };
        let json = values.metadata_bytes().map_err(|_| invalid())?;
        let bytes = embed(source.bytes, &json)?;
        // AB7.A01 0488..051a computes both hashes after the write.
        let full = hash(&bytes);
        let visual = webp_content_hash(&bytes);
        self.files.push(ProviderFile {
            bytes,
            raw,
            full,
            visual,
            labels,
        });
        Ok(())
    }
    /// Validated header from the completed provider read.
    pub fn pack(&self) -> &ProviderPack {
        &self.pack
    }
    /// Validated icon from the metadata query.
    pub fn tray(&self) -> &[u8] {
        &self.tray
    }
    /// Inspect one private local file in cursor order.
    pub fn file(&self, index: usize) -> Option<&ProviderFile> {
        self.files.get(index)
    }
    /// Save through the same A8w cache policy as ProviderImport.
    /// Propagate errors out of the write closure for rollback.
    pub fn install(&self, tx: &mut WriteTx<'_>, override_avoid_cache: bool) -> Result<()> {
        let stickers = self
            .files
            .iter()
            .map(|f| ProviderSticker {
                bytes: &f.bytes,
                plaintext_hash: &f.full,
                image_part_hash: Some(&f.visual),
                emojis: f.labels.as_deref(),
            })
            .collect::<Vec<_>>();
        self.id
            .install(tx, &self.pack, &stickers, override_avoid_cache)?;
        self.id.save_tray(tx, &self.tray)
    }
}

// Local WebP mux. The JNI declaration establishes a byte-array input only.
// Use one little-endian TIFF entry (private tag 0x5741, type UNDEFINED).
fn embed(source: &[u8], json: &[u8]) -> Result<Vec<u8>> {
    if json.len() > 2048
        || source.get(..4) != Some(b"RIFF")
        || source.get(8..12) != Some(b"WEBP")
        || le32(&source[4..8])? as usize != source.len() - 8
    {
        return Err(invalid());
    }
    let mut exif = b"II\x2a\0\x08\0\0\0\x01\0AW\x07\0".to_vec();
    exif.extend((json.len() as u32).to_le_bytes());
    exif.extend(22u32.to_le_bytes());
    exif.extend(json);
    let mut output = source[..12].to_vec();
    let mut rest = &source[12..];
    if !rest.starts_with(b"VP8X") {
        // The caller verified a 512x512 simple WebP. VP8X stores size minus one.
        let alpha = image_webp::WebPDecoder::new(Cursor::new(source))
            .map_err(|_| invalid())?
            .has_alpha();
        chunk(
            &mut output,
            b"VP8X",
            &[
                if alpha { 0x18 } else { 0x08 },
                0,
                0,
                0,
                255,
                1,
                0,
                255,
                1,
                0,
            ],
        );
    }
    let mut inserted = false;
    while !rest.is_empty() {
        let header = rest.get(..8).ok_or_else(invalid)?;
        let len = le32(&header[4..])? as usize;
        let padded = len.checked_add(8 + (len & 1)).ok_or_else(invalid)?;
        let block = rest.get(..padded).ok_or_else(invalid)?;
        match &header[..4] {
            b"VP8X" => {
                if output.len() != 12 || len != 10 {
                    return Err(invalid());
                }
                output.extend(block);
                output[20] |= 0x08;
            }
            b"EXIF" => {}
            _ => {
                if &header[..4] == b"XMP " && !inserted {
                    chunk(&mut output, b"EXIF", &exif);
                    inserted = true;
                }
                output.extend(block);
            }
        }
        rest = &rest[padded..];
    }
    if !inserted {
        chunk(&mut output, b"EXIF", &exif)
    }
    let size = u32::try_from(output.len() - 8).map_err(|_| invalid())?;
    output[4..8].copy_from_slice(&size.to_le_bytes());
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(&output)).map_err(|_| invalid())?;
    if decoder.exif_metadata().map_err(|_| invalid())?.as_deref() != Some(&exif) {
        return Err(invalid());
    }
    Ok(output)
}
fn le32(bytes: &[u8]) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| invalid())?))
}
fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend(tag);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0)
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
    fn bitmap(size: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(size, size)
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }
    fn prepare(data: &[u8], name: &str) -> Result<ProviderInstallation> {
        ProviderInstallation::prepare(
            &ProviderPackId::parse("my+app demo").unwrap(),
            ProviderMetadata {
                identifier: "demo",
                app_version: "1",
                name,
                publisher: "Creator",
                icon: "icon.png",
                play_link: Some("https://play.google.com/test"),
                ..Default::default()
            },
            &bitmap(24, ImageFormat::Png),
            TrayReview::NotRequested,
            &[ProviderSource {
                file_name: "cat.webp",
                emoji: Some("🐈,✨,"),
                accessibility: Some("A cat"),
                bytes: data,
            }],
            1..=1,
        )
    }
    #[test]
    fn source_to_exif_preserves_pixels_and_replaces_only_metadata() {
        let original = bitmap(512, ImageFormat::WebP);
        let first = prepare(&original, "Private name").unwrap();
        let a = first.file(0).unwrap();
        assert_ne!(a.source_hash(), a.plaintext_hash());
        let second = prepare(a.bytes(), "Changed").unwrap();
        let b = second.file(0).unwrap();
        assert_eq!(a.plaintext_hash(), b.source_hash());
        assert_eq!(a.image_part_hash(), b.image_part_hash());
        assert_ne!(a.plaintext_hash(), b.plaintext_hash());
        assert_eq!(b.bytes().windows(4).filter(|v| *v == b"EXIF").count(), 1);
        assert_eq!(
            image::load_from_memory(b.bytes()).unwrap().to_rgba8(),
            image::load_from_memory(&original).unwrap().to_rgba8()
        );
        let mut d = image_webp::WebPDecoder::new(Cursor::new(b.bytes())).unwrap();
        let exif = d.exif_metadata().unwrap().unwrap();
        assert_eq!(le32(&exif[14..18]).unwrap() as usize, exif.len() - 22);
        let fields = StickerMetadata::from_webp_metadata(&exif[22..]).unwrap();
        assert_eq!(fields.pack_name.as_deref(), Some("Changed"));
        assert_eq!(fields.pack_id.as_deref(), Some("my+app demo"));
        assert_eq!(fields.publisher.as_deref(), Some("Creator"));
        assert_eq!(
            fields.android_link.as_deref(),
            Some("https://play.google.com/test")
        );
        assert_eq!(fields.emojis, ["🐈", "✨"]);
        assert_eq!(fields.accessibility_text, "A cat");
        assert_eq!(
            prepare(b.bytes(), "Changed")
                .unwrap()
                .file(0)
                .unwrap()
                .bytes(),
            b.bytes()
        );
        assert!(!format!("{first:?} {a:?}").contains("Private name"));
    }
    #[test]
    fn original_files_install_with_both_digests() {
        let install = prepare(&bitmap(512, ImageFormat::WebP), "Sample").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("provider.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [36; 32],
                ))),
                create,
            })
            .unwrap()
        };
        open(true).write(|tx| install.install(tx, false)).unwrap();
        open(false)
            .read(|tx| {
                let file = install.file(0).unwrap();
                assert_eq!(install.id.cached_sticker(tx, 0)?.unwrap(), file.bytes());
                let mapping = ProviderMapping::lookup(tx, file.plaintext_hash())?.unwrap();
                assert_eq!(mapping.emojis, "🐈 ✨");
                assert_eq!(
                    mapping.image_part_hash.as_deref(),
                    Some(file.image_part_hash())
                );
                Ok(())
            })
            .unwrap();
    }
    #[test]
    fn malformed_riff_and_oversized_metadata_are_rejected() {
        let mut data = bitmap(512, ImageFormat::WebP);
        assert!(embed(&data, &[0; 2049]).is_err());
        for n in 0..data.len() {
            assert!(embed(&data[..n], b"{}").is_err());
        }
        data[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(embed(&data, b"{}").is_err());
    }
}
