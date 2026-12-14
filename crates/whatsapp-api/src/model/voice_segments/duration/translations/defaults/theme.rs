//! Android application styles from the 2.26.43.72 compiled resource table.
use super::{Defaults, Screen, Threshold, integer, screen, value, word};
use std::collections::BTreeMap;

/// A selected local style and its declared parent.
#[derive(Debug, serde::Serialize)]
pub struct Style {
    /// Style resource ID.
    pub id: u32,
    /// Parent resource ID, zero for none.
    pub parent: u32,
    /// Whether night mode supplied this style.
    pub night: bool,
    /// Other qualifiers on the chosen style.
    pub threshold: Threshold,
}

/// A winning attribute before references or theme aliases are followed.
#[derive(Debug, serde::Serialize)]
pub struct Binding {
    /// Style defining this value.
    pub style: u32,
    /// Android Res_value type.
    pub kind: u8,
    /// Original data bits.
    pub data: u32,
}

/// Child-first application style chain, stopping at the framework boundary.
#[derive(Debug, Default, serde::Serialize)]
pub struct Theme {
    /// Styles in lookup order.
    pub styles: Vec<Style>,
    /// Most specific local definition for each attribute.
    pub attributes: BTreeMap<u32, Binding>,
}

impl Theme {
    /// Follow attribute aliases in the merged theme. Missing, cyclic and
    /// excessively long chains remain unresolved.
    pub fn resolve(&self, mut key: u32) -> Option<(u8, u32)> {
        for _ in 0..32 {
            let b = self.attributes.get(&key)?;
            // Android TYPE_ATTRIBUTE points back into the active theme.
            if b.kind != 2 {
                return Some((b.kind, b.data));
            }
            key = b.data;
        }
        None
    }
}

impl Defaults<'_> {
    /// Select a type-21 style for each local parent using the same display
    /// profile. A malformed local chain never yields a partial theme.
    pub fn theme(&self, mut id: u32, night: bool, window: Screen) -> Option<Theme> {
        let mut theme = Theme::default();
        while id >> 16 == 0x7f15 {
            if theme.styles.len() >= 64 || theme.styles.iter().any(|s| s.id == id) {
                return None;
            }
            let (mut row, dark, threshold) = screen::select(&self.screens, id, night, window)?;
            // 2.26.43.72 ResTable_map_entry: size, flags, key, parent and
            // count followed by pairs of attribute ID and typed value.
            if word(&mut row)? != 16 || word(&mut row)? & 1 == 0 {
                return None;
            }
            integer(&mut row)?;
            let parent = integer(&mut row)? as u32;
            let count = integer(&mut row)?;
            if count > 1024 {
                return None;
            }
            for _ in 0..count {
                let key = integer(&mut row)? as u32;
                let (kind, data) = value(&mut row)?;
                // Child entries take precedence over the same parent key.
                theme.attributes.entry(key).or_insert(Binding {
                    style: id,
                    kind,
                    data,
                });
            }
            theme.styles.push(Style {
                id,
                parent,
                night: dark,
                threshold,
            });
            id = parent;
        }
        if theme.styles.is_empty() || (id != 0 && id >> 24 != 1) {
            return None;
        }
        Some(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn load(table: &[u8]) -> Option<Theme> {
        let d = Defaults {
            screens: vec![screen::Table {
                threshold: Threshold::default(),
                night: false,
                data: table,
            }],
            display: BTreeMap::new(),
            arrays: BTreeMap::new(),
            configs: BTreeMap::new(),
            pool: &[],
            plain: &[],
            plural: &[],
        };
        d.theme(0x7f150000, false, "360x700".parse().unwrap())
    }

    #[test]
    fn local_parent_overrides_and_framework_boundary() {
        let mut table = vec![0u8; 84];
        table[8] = 21;
        table[12] = 2;
        table[16] = 92;
        for off in [0u32, 28] {
            table.extend(off.to_le_bytes());
        }
        for (parent, count, data) in [
            (0x7f150001u32, 1u32, 0xff123456u32),
            (0x01030241, 2, 0xff000000),
        ] {
            table.extend([16, 0, 1, 0, 0, 0, 0, 0]);
            table.extend(parent.to_le_bytes());
            table.extend(count.to_le_bytes());
            table.extend(1u32.to_le_bytes());
            table.extend([8, 0, 0, 0x1c]);
            table.extend(data.to_le_bytes());
        }
        table.extend(2u32.to_le_bytes());
        table.extend([8, 0, 0, 2]);
        table.extend(1u32.to_le_bytes());
        let result = load(&table).unwrap();
        assert_eq!(result.styles.len(), 2);
        assert_eq!(result.styles[1].parent, 0x01030241);
        assert_eq!(result.resolve(2), Some((28, 0xff123456)));
        assert!(load(&table[..table.len() - 1]).is_none());
        table[128..132].copy_from_slice(&0x7f150000u32.to_le_bytes());
        assert!(load(&table).is_none());
    }

    #[test]
    fn inherited_alias_uses_child_value() {
        let mut t = Theme::default();
        for (key, kind, data) in [
            (1, 2, 2),
            (2, 28, 0xffabcdef),
            (3, 2, 4),
            (4, 2, 3),
            (5, 2, 6),
        ] {
            t.attributes.insert(
                key,
                Binding {
                    style: if key == 2 { 0x7f150001 } else { 0x7f150002 },
                    kind,
                    data,
                },
            );
        }
        assert_eq!(t.resolve(1), Some((28, 0xffabcdef)));
        assert_eq!(t.resolve(3), None);
        assert_eq!(t.resolve(5), None);
    }
}
