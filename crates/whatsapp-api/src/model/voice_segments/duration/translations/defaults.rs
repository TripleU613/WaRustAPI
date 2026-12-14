//! Default text in Android 2.26.43.72 resources.arsc. No spans or formatting.
use super::super::{Quantity, integer, take, word};
use super::Translations;

/// Borrowed default configuration for the app package's plain and plural resources.
pub struct Defaults<'a> {
    pool: &'a [u8],
    plain: &'a [u8],
    plural: &'a [u8],
}

impl std::fmt::Debug for Defaults<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Defaults")
            .field("pool_bytes", &self.pool.len())
            .field("plain_bytes", &self.plain.len())
            .field("plural_bytes", &self.plural.len())
            .finish()
    }
}

// ResChunk_header. Keep all offsets relative to the containing slice.
fn chunk<'a>(rest: &mut &'a [u8]) -> Option<(usize, usize, &'a [u8])> {
    let mut fields = *rest;
    let kind = word(&mut fields)?;
    let header = word(&mut fields)?;
    let size = integer(&mut fields)?;
    if header < 8 || header > size {
        return None;
    }
    let (bytes, next) = rest.split_at_checked(size)?;
    *rest = next;
    Some((kind, header, bytes))
}

impl<'a> Defaults<'a> {
    /// Parse the uncompressed resources.arsc member. Only dense default
    /// string and plural types from package 0x7f are used.
    pub fn parse(mut data: &'a [u8]) -> Option<Self> {
        let (2, 12, table) = chunk(&mut data)? else {
            return None;
        };
        if !data.is_empty() || integer(&mut table.get(8..)?)? != 1 {
            return None;
        }
        let mut children = table.get(12..)?;
        let (1, 28, pool) = chunk(&mut children)? else {
            return None;
        };
        if integer(&mut pool.get(16..)?)? & 0x100 == 0 {
            return None;
        }
        let (512, 288, package) = chunk(&mut children)? else {
            return None;
        };
        if integer(&mut package.get(8..)?)? != 0x7f {
            return None;
        }
        let mut types = package.get(288..)?;
        let mut plain = None;
        let mut plural = None;
        while !types.is_empty() {
            let (kind, header, ty) = chunk(&mut types)?;
            // ResTable_type: 20 fixed bytes then 64-byte ResTable_config.
            if kind != 513 || header != 84 || ty[9] != 0 || ty[24..84].iter().any(|&v| v != 0) {
                continue;
            }
            match ty[8] {
                0x12 => plain = Some(ty),
                0x10 => plural = Some(ty),
                _ => {}
            }
        }
        Some(Self {
            pool,
            plain: plain?,
            plural: plural?,
        })
    }

    /// Read one default string, following bounded in-package aliases.
    pub fn get(&self, mut id: u32) -> Option<String> {
        for _ in 0..8 {
            if id >> 16 != 0x7f12 {
                return None;
            }
            let mut record = entry(self.plain, id)?;
            if word(&mut record)? != 8 || word(&mut record)? & 1 != 0 {
                return None;
            }
            integer(&mut record)?;
            let (kind, value) = value(&mut record)?;
            match kind {
                3 => return string(self.pool, value),
                1 => id = value,
                _ => return None,
            }
        }
        None
    }

    /// Read the selected default plural template, falling back to other.
    /// The caller supplies the category, as for Translations::quantity.
    pub fn quantity(&self, id: u32, category: Quantity) -> Option<String> {
        if id >> 16 != 0x7f10 {
            return None;
        }
        let mut record = entry(self.plural, id)?;
        if word(&mut record)? != 16 || word(&mut record)? & 1 == 0 {
            return None;
        }
        record = record.get(8..)?;
        let count = integer(&mut record)?;
        if count > 6 {
            return None;
        }
        let mut forms = [None; 6];
        for _ in 0..count {
            // Android ATTR_OTHER through ATTR_MANY, ordered like 0Pq.A01.
            let slot = integer(&mut record)?.checked_sub(0x01000004)?;
            let (kind, index) = value(&mut record)?;
            if kind != 3 || forms.get_mut(slot)?.replace(index).is_some() {
                return None;
            }
        }
        string(self.pool, forms[category as usize].or(forms[0])?)
    }

    /// Try the locale's ordered pack rows first, then the default configuration.
    /// Pass None for US English or when no pack was selected. No Android device
    /// configuration matching is performed for the compiled resource table.
    pub fn resolve(
        &self,
        local: Option<(&Translations, &[u8])>,
        id: u32,
        category: Option<Quantity>,
    ) -> Option<String> {
        local
            .and_then(|(selected, pack)| match category {
                Some(q) => selected.quantity(pack, id, q),
                None => selected.get(pack, id),
            })
            .or_else(|| match category {
                Some(q) => self.quantity(id, q),
                None => self.get(id),
            })
    }
}

fn entry(ty: &[u8], id: u32) -> Option<&[u8]> {
    let index = (id & 65535) as usize;
    let mut fields = ty.get(12..)?;
    let count = integer(&mut fields)?;
    let start = integer(&mut fields)?;
    if index >= count || count > start.checked_sub(84)? / 4 {
        return None;
    }
    let offset = integer(&mut ty.get(84 + 4 * index..)?)?;
    ty.get(start..)?.get(offset..)
}

fn value(data: &mut &[u8]) -> Option<(u8, u32)> {
    let [8, 0, 0, kind] = take(data)? else {
        return None;
    };
    Some((kind, u32::from_le_bytes(take(data)?)))
}

fn string(pool: &[u8], index: u32) -> Option<String> {
    let mut fields = pool.get(8..)?;
    let count = integer(&mut fields)?;
    let start = integer(&mut pool.get(20..)?)?;
    let styles = integer(&mut pool.get(24..)?)?;
    if index as usize >= count || count > start.checked_sub(28)? / 4 {
        return None;
    }
    let offset = integer(&mut pool.get(28 + 4 * index as usize..)?)?;
    let end = if styles == 0 { pool.len() } else { styles };
    decode(pool.get(start..end)?.get(offset..)?)
}

fn length(data: &mut &[u8]) -> Option<usize> {
    let [first] = take(data)?;
    if first < 128 {
        return Some(first.into());
    }
    let [second] = take(data)?;
    Some(usize::from(u16::from_be_bytes([first & 127, second])))
}

fn decode(mut data: &[u8]) -> Option<String> {
    // ResStringPool UTF-8 entries prefix both UTF-16 unit and byte counts.
    let units = length(&mut data)?;
    let size = length(&mut data)?;
    if data.get(size) != Some(&0) {
        return None;
    }
    let mut bytes = data.get(..size)?;
    let mut result = String::new();
    while !bytes.is_empty() {
        match std::str::from_utf8(bytes) {
            Ok(s) => {
                result.push_str(s);
                break;
            }
            Err(error) => {
                let (prefix, rest) = bytes.split_at_checked(error.valid_up_to())?;
                result.push_str(std::str::from_utf8(prefix).ok()?);
                // Some supplementary characters use two modified UTF-8 surrogates.
                let [
                    0xed,
                    a @ 0xa0..=0xaf,
                    b @ 0x80..=0xbf,
                    0xed,
                    c @ 0xb0..=0xbf,
                    d @ 0x80..=0xbf,
                    tail @ ..,
                ] = rest
                else {
                    return None;
                };
                let pair = |x: u8, y: u8| (u32::from(x & 15) << 6) | u32::from(y & 63);
                result.push(char::from_u32(65536 + (pair(*a, *b) << 10) + pair(*c, *d))?);
                bytes = tail;
            }
        }
    }
    (result.encode_utf16().count() == units).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ty(count: u32) -> Vec<u8> {
        let mut bytes = vec![0; 84];
        bytes[12..16].copy_from_slice(&count.to_le_bytes());
        bytes[16..20].copy_from_slice(&(84 + 4 * count).to_le_bytes());
        bytes
    }

    #[test]
    fn aliases_plural_slots_and_default_selection() {
        let mut pool = vec![0; 28];
        pool[8] = 2;
        pool[20] = 36;
        pool.extend(0u32.to_le_bytes());
        pool.extend(4u32.to_le_bytes());
        pool.extend(b"\x01\x01a\0\x01\x01b\0");
        let mut plain = ty(3);
        for off in [0u32, 16, 32] {
            plain.extend(off.to_le_bytes());
        }
        for (kind, v) in [(1, 0x7f120001u32), (3, 0), (1, 0x7f120002)] {
            plain.extend([8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, kind]);
            plain.extend(v.to_le_bytes());
        }
        let mut plural = ty(1);
        plural.extend(0u32.to_le_bytes());
        plural.extend([16, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]);
        for (attr, index) in [(6, 1), (4, 0)] {
            plural.extend([attr, 0, 0, 1, 8, 0, 0, 3, index, 0, 0, 0]);
        }
        let d = Defaults {
            pool: &pool,
            plain: &plain,
            plural: &plural,
        };
        assert_eq!(d.resolve(None, 0x7f120000, None).as_deref(), Some("a"));
        assert_eq!(d.get(0x7f120002), None);
        assert_eq!(d.get(0x7f120003), None);
        assert_eq!(d.quantity(0x7f100000, Quantity::One).as_deref(), Some("b"));
        assert_eq!(d.quantity(0x7f100000, Quantity::Few).as_deref(), Some("a"));
    }
    #[test]
    fn counts_and_surrogates() {
        let encoded = b"\x04\x08A\xed\xa0\xbd\xed\xb8\x80B\0";
        assert_eq!(decode(encoded).as_deref(), Some("A😀B"));
        for n in 0..encoded.len() {
            assert!(decode(&encoded[..n]).is_none());
        }
        assert!(decode(b"\x01\x03\xed\xa0\xbd\0").is_none());
        assert!(decode(b"\x02\x01A\0").is_none());
        let mut long = vec![128, 128, 128, 128];
        long.extend([65; 128]);
        long.push(0);
        assert_eq!(decode(&long).unwrap().len(), 128);
    }
}
