//! Android 2.26.43.72 plain and plural resources from decompressed .pack data.
pub mod archive;
pub mod defaults;
pub mod format;
use super::{Directory, integer, language, word};

/// One application string archive and its ordered locale rows.
#[derive(Debug, Clone)]
pub struct Translations {
    asset: String,
    parents: Vec<String>,
}

impl Translations {
    /// Select the archive in the reference APK. Lowercase language, uppercase
    /// country and title-case script. Missing country or script uses "".
    /// None indicates no matching archive or the built-in US English path.
    pub fn for_locale(lang: &str, country: &str, script: &str) -> Option<Self> {
        // 0GL.<init>, 0P8.A09 and 0GL.A01 special-case English.
        let parents = if lang == "en" {
            vec![english(country)?.to_owned()]
        } else {
            language::parents(lang, country, script)
        };
        if parents.is_empty() {
            return None;
        }
        // 0P8.A05 chooses the filename independently of the locale row.
        let suffix = match lang {
            "he" => "iw",
            "id" => "in",
            "sk" => "cs",
            "fil" => "tl",
            "zh" if country == "HK" => "zh-rHK",
            "zh" if script == "Hans"
                || (script.is_empty() && language::inferred(lang, country) == "Hans") =>
            {
                "zh-rCN"
            }
            "zh" => "zh-rTW",
            // Reference assets/compressed/strings inventory.
            "af" | "am" | "ar" | "az" | "bg" | "bn" | "ca" | "cs" | "da" | "de" | "el" | "en"
            | "es" | "et" | "fa" | "fi" | "fr" | "ga" | "gu" | "ha" | "hi" | "hr" | "hu" | "in"
            | "it" | "iw" | "ja" | "kk" | "kn" | "ko" | "lo" | "lt" | "lv" | "mk" | "ml" | "mr"
            | "ms" | "nb" | "nl" | "om" | "pa" | "pl" | "pt" | "ro" | "ru" | "sl" | "sq" | "sr"
            | "sv" | "sw" | "ta" | "te" | "th" | "tl" | "tr" | "uk" | "ur" | "uz" | "vi" => lang,
            _ => return None,
        };
        Some(Self {
            asset: format!("assets/compressed/strings/strings_{suffix}.spo"),
            parents,
        })
    }

    /// APK-relative compressed asset path. Decompress before passing to get.
    pub fn asset(&self) -> &str {
        &self.asset
    }

    /// Read a plain Android string ID. Missing entries return None so the host
    /// can use its original resource. Does not read quantities or archives.
    pub fn get(&self, pack: &[u8], id: u32) -> Option<String> {
        // 0GL.A02 converts the inclusive Android string interval to pack IDs.
        if !(0x7f12_0000..=0x7f12_565f).contains(&id) {
            return None;
        }
        let key = (id - 0x7f12_0000 + 0x374) as usize;
        let dir = Directory::parse(pack)?;
        // 0Pr appends in parent order, so prefer the last matching row.
        for tag in self.parents.iter().rev() {
            let Some(offset) = dir.offset(tag) else {
                continue;
            };
            let mut row = dir.rows.get(offset..)?;
            let count = word(&mut row)?;
            let _plural = word(&mut row)?;
            let records = row.get(..count * 8)?.as_chunks::<8>().0;
            if let Some(record) = records
                .iter()
                .rev()
                .find(|r| usize::from(u16::from_le_bytes([r[0], r[1]])) == key)
            {
                return decode(&dir, &record[2..]);
            }
        }
        None
    }

    /// Read a decompressed plural template using an already selected category.
    /// 0Fc.A0N maps the Android resource to a zero-based group. 0Pq.A01
    /// falls back to the same group's default before any host fallback.
    pub fn quantity(&self, pack: &[u8], id: u32, category: super::Quantity) -> Option<String> {
        if !(0x7f10_0000..=0x7f10_0373).contains(&id) {
            return None;
        }
        let dir = Directory::parse(pack)?;
        for tag in self.parents.iter().rev() {
            let Some(offset) = dir.offset(tag) else {
                continue;
            };
            let mut row = dir.rows.get(offset..)?;
            let plain = word(&mut row)?;
            let groups = word(&mut row)?;
            row = row.get(plain * 8..)?;
            for _ in 0..groups {
                let key = word(&mut row)?;
                let [count] = super::take(&mut row)?;
                if !(1..=6).contains(&count) {
                    return None;
                }
                let (forms, rest) = row.split_at_checked(usize::from(count) * 7)?;
                row = rest;
                if key != (id - 0x7f10_0000) as usize {
                    continue;
                }
                let mut choices = [None; 6];
                for form in forms.as_chunks::<7>().0 {
                    let target = choices.get_mut(usize::from(form[0]))?;
                    if target.replace(&form[1..]).is_some() {
                        return None;
                    }
                }
                return decode(&dir, choices[category as usize].or(choices[0])?);
            }
        }
        None
    }

    /// Fetch the format string for 8zA.setSeekbarContentDescription.
    pub fn elapsed(&self, pack: &[u8]) -> Option<String> {
        self.get(pack, 0x7f12_5273)
    }
}

fn decode(dir: &Directory<'_>, mut data: &[u8]) -> Option<String> {
    let start = integer(&mut data)?;
    let length = word(&mut data)?;
    let bytes = dir.pool.get(start..)?.get(..length)?;
    // 0Pq.A00 uses a byte length for both 0Pt charsets.
    match dir.encoding {
        0 => std::str::from_utf8(bytes).ok().map(str::to_owned),
        1 if length % 2 == 0 => char::decode_utf16(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_be_bytes),
        )
        .collect::<Result<String, _>>()
        .ok(),
        _ => None,
    }
}

// 0PT.<clinit> via 0PU.A01. US and unlisted countries use built-in text.
fn english(country: &str) -> Option<&'static str> {
    match country {
        "AG" | "AI" | "AT" | "BB" | "BE" | "BI" | "BM" | "BS" | "BW" | "BZ" | "CH" | "CM"
        | "CY" | "DE" | "DG" | "DK" | "DM" | "ER" | "FI" | "FJ" | "FK" | "GB" | "GD" | "GG"
        | "GH" | "GI" | "GM" | "GY" | "HK" | "IE" | "IL" | "IM" | "IN" | "IO" | "JE" | "JM"
        | "KE" | "KI" | "KN" | "KY" | "LC" | "LR" | "LS" | "MG" | "MH" | "MO" | "MS" | "MT"
        | "MU" | "MW" | "MY" | "NA" | "NG" | "NL" | "PG" | "PK" | "PN" | "PW" | "RW" | "SB"
        | "SC" | "SD" | "SE" | "SG" | "SH" | "SI" | "SL" | "SS" | "SX" | "SZ" | "TC" | "TO"
        | "TT" | "TV" | "TZ" | "UG" | "VC" | "VG" | "VU" | "WS" | "ZA" | "ZM" | "ZW" => {
            Some("en-GB")
        }
        "AU" | "CC" | "CK" | "CX" | "NF" | "NR" | "NU" | "NZ" | "TK" => Some("en-AU"),
        "CA" => Some("en-CA"),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_and_rows_are_independent() {
        for (lang, country, suffix, rows) in [
            ("en", "NZ", "en", "en-AU"),
            ("en", "CA", "en", "en-CA"),
            ("en", "IN", "en", "en-GB"),
            ("sk", "SK", "cs", "sk sk-SK"),
            ("he", "IL", "iw", "iw iw-IL"),
            ("id", "ID", "in", "in in-ID"),
            ("zh", "HK", "zh-rHK", "zh-TW zh-HK"),
            ("zh", "MO", "zh-rTW", "zh-TW zh-MO"),
            ("zh", "SG", "zh-rCN", "zh-CN zh-SG"),
            ("fil", "PH", "tl", "tl tl-PH"),
        ] {
            let t = Translations::for_locale(lang, country, "").unwrap();
            assert_eq!(
                t.asset(),
                format!("assets/compressed/strings/strings_{suffix}.spo")
            );
            assert_eq!(t.parents.join(" "), rows);
        }
        for (lang, country) in [
            ("en", "US"),
            ("en", "PH"),
            ("en", ""),
            ("sr", "ME"),
            ("xx", "ZZ"),
            ("../", ""),
        ] {
            assert!(Translations::for_locale(lang, country, "").is_none());
        }
    }

    fn pack(encoding: u8, text: &[u8]) -> Vec<u8> {
        let mut b = vec![2, 0, 33, 0, 0, 0, encoding, 57, 0, 0, 0];
        for (tag, offset) in [("es-CL", 12u32), ("es", 0)] {
            b.extend(tag.bytes());
            b.resize(b.len() + 7 - tag.len(), 0);
            b.extend(offset.to_le_bytes());
        }
        for start in [0u32, 4] {
            b.extend([1, 0, 0, 0, 0xe7, 0x55]);
            b.extend(start.to_le_bytes());
            b.extend(if start == 0 { 4u16 } else { text.len() as u16 }.to_le_bytes());
        }
        b.extend(b"base");
        b.extend(text);
        b
    }

    #[test]
    fn description_lookup() {
        let t = Translations::for_locale("es", "CL", "").unwrap();
        let phrase = "🎧 %1$s";
        let p = pack(0, phrase.as_bytes());
        assert_eq!(t.elapsed(&p).as_deref(), Some(phrase));
        let base = Translations::for_locale("es", "AR", "").unwrap();
        assert_eq!(base.elapsed(&p).as_deref(), Some("base"));
        for i in 0..p.len() {
            assert!(t.elapsed(&p[..i]).is_none());
        }
        let wide: Vec<_> = phrase.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(t.elapsed(&pack(1, &wide)).as_deref(), Some(phrase));
        for (encoding, bytes) in [(1, &[1][..]), (1, &[0xdc, 0]), (2, &[0, 0]), (0, &[255])] {
            assert!(t.elapsed(&pack(encoding, bytes)).is_none());
        }
        for id in [0x7f11_ffff, 0x7f12_5660, 0x7f12_5274] {
            assert!(t.get(&p, id).is_none());
        }
    }

    #[test]
    fn plural_fallback_stays_in_the_selected_group() {
        use super::super::Quantity::*;
        let mut b = vec![2, 0, 33, 0, 0, 0, 0, 75, 0, 0, 0];
        for (tag, offset) in [("es", 0u32), ("es-CL", 28)] {
            b.extend(tag.bytes());
            b.resize(b.len() + 7 - tag.len(), 0);
            b.extend(offset.to_le_bytes());
        }
        let mut pool = Vec::new();
        for forms in [
            vec![(0, "base"), (2, "uno"), (4, "few")],
            vec![(0, "local")],
        ] {
            // One quantity group at the top of 0Fc.A0N's range.
            b.extend([0, 0, 1, 0, 0x73, 3, forms.len() as u8]);
            for (slot, text) in forms {
                b.push(slot);
                b.extend((pool.len() as u32).to_le_bytes());
                b.extend((text.len() as u16).to_le_bytes());
                pool.extend_from_slice(text.as_bytes());
            }
        }

        b.extend(pool);
        let base = Translations::for_locale("es", "AR", "").unwrap();
        let region = Translations::for_locale("es", "CL", "").unwrap();
        let id = 0x7f100373;
        assert_eq!(base.quantity(&b, id, One).as_deref(), Some("uno"));
        assert_eq!(base.quantity(&b, id, Many).as_deref(), Some("base"));
        assert_eq!(region.quantity(&b, id, One).as_deref(), Some("local"));
        assert!(region.quantity(&b, id + 1, One).is_none());
        for end in 0..b.len() {
            assert!(region.quantity(&b[..end], id, One).is_none());
        }
    }
}
