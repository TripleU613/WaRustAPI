//! Compiled Android color state lists in 2.26.43.72.
use super::{Defaults, Screen, chunk, integer, string, value, word};

/// Typed XML attribute with its original resource ID and value bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Attribute {
    /// Framework or application attribute ID.
    pub id: u32,
    /// Res_value dataType.
    pub kind: u8,
    /// Unmodified Res_value payload.
    pub data: u32,
}

/// Ordered color state list. Each item contains color, optional alpha and predicates.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Selector {
    /// Rules in XML order.
    pub items: Vec<Vec<Attribute>>,
}

// Framework android:color and android:alpha in the APK XML resource maps.
const COLOR: u32 = 0x010101a5;
const ALPHA: u32 = 0x0101031f;

impl Selector {
    /// Decode a bounded UTF-8 Android binary XML selector.
    pub fn parse(mut xml: &[u8]) -> Option<Self> {
        if xml.len() > 65536 {
            return None;
        }
        let (3, 8, file) = chunk(&mut xml)? else {
            return None;
        };
        if !xml.is_empty() {
            return None;
        }
        let mut rest = file.get(8..)?;
        let (1, 28, pool) = chunk(&mut rest)? else {
            return None;
        };
        if integer(&mut pool.get(16..)?)? & 256 == 0 {
            return None;
        }
        let (384, 8, map) = chunk(&mut rest)? else {
            return None;
        };
        let mut items = Vec::new();
        let mut stack = Vec::new();
        let mut seen = false;
        while !rest.is_empty() {
            let (kind, 16, node) = chunk(&mut rest)? else {
                return None;
            };
            // ResXMLTree_node + line/comment, namespace and name.
            if matches!(kind, 256 | 257) {
                continue;
            }
            let mut ext = node.get(20..)?;
            let name = integer(&mut ext)? as u32;
            if kind == 259 {
                if stack.pop() != Some(name) {
                    return None;
                }
                continue;
            }
            if kind != 258 {
                return None;
            }
            let tag = string(pool, name)?;
            match (stack.len(), tag.as_str()) {
                (0, "selector") if !seen => seen = true,
                (1, "item") if items.len() < 128 => {}
                _ => return None,
            }
            stack.push(name);
            // ResXMLTree_attrExt offsets and ResXMLTree_attribute stride.
            if word(&mut ext)? != 20 || word(&mut ext)? != 20 {
                return None;
            }
            let n = word(&mut ext)?;
            if n > 32 {
                return None;
            }
            let mut raw = node.get(36..)?;
            if raw.len() != n * 20 {
                return None;
            }
            if stack.len() == 1 {
                continue;
            }
            let mut row = Vec::new();
            for _ in 0..n {
                integer(&mut raw)?;
                let index = integer(&mut raw)?;
                integer(&mut raw)?;
                let offset = index.checked_mul(4)?.checked_add(8)?;
                let id = integer(&mut map.get(offset..)?)? as u32;
                let (kind, data) = value(&mut raw)?;
                if id == 0 || row.iter().any(|a: &Attribute| a.id == id) {
                    return None;
                }
                match (id, kind) {
                    (COLOR, 1 | 2 | 28..=31) | (ALPHA, 1 | 2 | 4) => {}
                    (COLOR | ALPHA, _) => return None,
                    (_, 18) if matches!(data, 0 | u32::MAX) => {}
                    _ => return None,
                }
                row.push(Attribute { id, kind, data });
            }
            if !row.iter().any(|a| a.id == COLOR) {
                return None;
            }
            items.push(row);
        }
        (seen && stack.is_empty() && !items.is_empty()).then_some(Self { items })
    }

    /// First rule whose required and prohibited states match the supplied IDs.
    pub fn select(&self, active: &[u32]) -> Option<usize> {
        self.items.iter().position(|row| {
            row.iter()
                .all(|a| matches!(a.id, COLOR | ALPHA) || active.contains(&a.id) == (a.data != 0))
        })
    }

    /// Apply direct or referenced color and alpha. Supply theme attributes
    /// as concrete typed values. Unavailable inputs leave the result unresolved.
    pub fn argb(
        &self,
        index: usize,
        defaults: &Defaults<'_>,
        night: bool,
        screen: Option<Screen>,
        theme: impl Fn(u32) -> Option<(u8, u32)>,
    ) -> Option<u32> {
        let mut color = None;
        let mut alpha = 1.0f32;
        for a in self.items.get(index)? {
            if !matches!(a.id, COLOR | ALPHA) {
                continue;
            }
            let (mut kind, mut data) = if a.kind == 2 {
                theme(a.data)?
            } else {
                (a.kind, a.data)
            };
            if kind == 1 {
                let record = defaults.display_record(data, night, screen)?;
                kind = record.kind;
                data = record.data;
            }
            match (a.id, kind) {
                (COLOR, 28..=31) => color = Some(data),
                (ALPHA, 4) => alpha = f32::from_bits(data),
                _ => return None,
            }
        }
        modulate(color?, alpha)
    }
}

// Android ColorStateList.modulateColor rounds the alpha channel only.
fn modulate(color: u32, alpha: f32) -> Option<u32> {
    if !alpha.is_finite() {
        return None;
    }
    let a = ((color >> 24) as f32 * alpha + 0.5).clamp(0.0, 255.0) as u32;
    Some((a << 24) | (color & 0xffffff))
}

impl Defaults<'_> {
    /// Return the APK member named by a terminal color string pool index.
    pub fn selector_path(&self, index: u32) -> Option<String> {
        let path = string(self.pool, index)?;
        (path.starts_with("res/") && path.ends_with(".xml") && path.len() <= 256).then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiled_item_uses_resource_map_and_rejects_bad_offsets() {
        // Synthetic ResXMLTree with the 2.26.43.72 selector/item structure.
        let mut file = Vec::new();
        for n in [0x80003u32, 0, 0x1c0001, 68, 3, 0, 256, 40, 0, 0, 8, 19] {
            file.extend(n.to_le_bytes());
        }
        file.extend(b"\x05\x05color\0\x08\x08selector\0\x04\x04item\0\0\0");
        for n in [0x80180u32, 12, COLOR] {
            file.extend(n.to_le_bytes());
        }
        for (tag, attrs) in [(1u32, 0u32), (2, 1)] {
            for n in [
                0x100102,
                36 + 20 * attrs,
                0,
                u32::MAX,
                u32::MAX,
                tag,
                0x140014,
                attrs,
                0,
            ] {
                file.extend(n.to_le_bytes());
            }
        }
        let index = file.len() + 4;
        for n in [u32::MAX, 0, u32::MAX, 0x1c000008, 0xff123456] {
            file.extend(n.to_le_bytes());
        }
        for tag in [2u32, 1] {
            for n in [0x100103, 24, 0, u32::MAX, u32::MAX, tag] {
                file.extend(n.to_le_bytes());
            }
        }
        let size = file.len() as u32;
        file[4..8].copy_from_slice(&size.to_le_bytes());
        let parsed = Selector::parse(&file).unwrap();
        assert_eq!(
            parsed.items[0][0],
            Attribute {
                id: COLOR,
                kind: 28,
                data: 0xff123456
            }
        );
        for end in 0..file.len() {
            assert!(Selector::parse(&file[..end]).is_none());
        }
        file[index] = 1;
        assert!(Selector::parse(&file).is_none());
    }

    #[test]
    fn first_matching_item_preserves_negative_states() {
        let c = Attribute {
            id: COLOR,
            kind: 28,
            data: 0xff112233,
        };
        let enabled = 0x0101009e;
        let pressed = 0x010100a7;
        let s = Selector {
            items: vec![
                vec![
                    c,
                    Attribute {
                        id: enabled,
                        kind: 18,
                        data: 0,
                    },
                ],
                vec![
                    c,
                    Attribute {
                        id: pressed,
                        kind: 18,
                        data: u32::MAX,
                    },
                ],
                vec![c],
            ],
        };
        assert_eq!(s.select(&[pressed]), Some(0));
        assert_eq!(s.select(&[pressed, enabled]), Some(1));
        assert_eq!(s.select(&[enabled]), Some(2));
        assert_eq!(modulate(c.data, 0.5), Some(0x80112233));
        assert_eq!(modulate(c.data, f32::NAN), None);
        assert!(Selector::parse(&[3, 0, 8, 0, 8, 0, 0, 0]).is_none());
    }
}
