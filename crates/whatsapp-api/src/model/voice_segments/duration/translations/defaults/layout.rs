//! Explicit android:theme scopes in Android 2.26.43.72 binary layout XML.
use super::{Defaults, Screen, chunk, integer, screen, string, theme::Theme, value, word};

/// A theme declaration and its subtree in start-tag order.
#[derive(Debug, serde::Serialize)]
pub struct Scope {
    /// First start tag, indexed from zero.
    pub start: usize,
    /// Exclusive end of the subtree.
    pub end: usize,
    /// Element declaring the theme.
    pub element: String,
    /// Reference (1) or attribute (2).
    pub kind: u8,
    /// Style ID or attribute ID.
    pub data: u32,
}

/// Explicit theme declarations in one layout member.
#[derive(Debug, serde::Serialize)]
pub struct Layout {
    /// Number of start tags, including non-view XML elements.
    pub nodes: usize,
    /// Theme scopes in document order.
    pub scopes: Vec<Scope>,
}

impl Layout {
    /// Parse UTF-8 binary XML using the resource map rather than attribute spelling.
    pub fn parse(mut xml: &[u8]) -> Option<Self> {
        if xml.len() > 1_048_576 {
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
        let mut scopes: Vec<Scope> = Vec::new();
        let mut nodes = 0;
        let mut stack: Vec<(usize, Option<usize>)> = Vec::new();
        while !rest.is_empty() {
            let (kind, 16, node) = chunk(&mut rest)? else {
                return None;
            };
            if matches!(kind, 256 | 257 | 260) {
                continue;
            }
            let mut ext = node.get(20..)?;
            let name = integer(&mut ext)?;
            if kind == 259 {
                let (open, scope) = stack.pop()?;
                if name != open {
                    return None;
                }
                if let Some(i) = scope {
                    scopes[i].end = nodes;
                }
                continue;
            }
            if kind != 258 || stack.len() >= 128 || (stack.is_empty() && nodes != 0) {
                return None;
            }
            if word(&mut ext)? != 20 || word(&mut ext)? != 20 {
                return None;
            }
            let count = word(&mut ext)?;
            let mut attrs = node.get(36..)?;
            if count * 20 != attrs.len() {
                return None;
            }
            let mut scope = None;
            for _ in 0..count {
                integer(&mut attrs)?;
                let key = integer(&mut attrs)?;
                integer(&mut attrs)?;
                let (kind, data) = value(&mut attrs)?;
                let off = key.checked_mul(4)?.checked_add(8)?;
                // Framework android:theme in the layout's ResXMLTree resource map.
                if map.get(off..).and_then(|mut b| integer(&mut b)) != Some(0x01010000) {
                    continue;
                }
                if scope.is_some() || !matches!(kind, 1 | 2) || scopes.len() >= 256 {
                    return None;
                }
                scope = Some(scopes.len());
                scopes.push(Scope {
                    start: nodes,
                    end: 0,
                    element: string(pool, name as u32)?,
                    kind,
                    data,
                });
            }
            stack.push((name, scope));
            nodes += 1;
        }
        (stack.is_empty() && nodes > 0).then_some(Self { nodes, scopes })
    }

    /// Apply enclosing styles from outermost to innermost. A missing attribute
    /// fails the preview rather than silently reusing an unrelated base theme.
    pub fn apply(
        &self,
        node: usize,
        mut base: Theme,
        defaults: &Defaults<'_>,
        night: bool,
        window: Screen,
    ) -> Option<Theme> {
        if node >= self.nodes {
            return None;
        }
        for scope in &self.scopes {
            if !(scope.start..scope.end).contains(&node) {
                continue;
            }
            let style = match scope.kind {
                1 => scope.data,
                2 => match base.resolve(scope.data)? {
                    (1, id) => id,
                    _ => return None,
                },
                _ => return None,
            };
            if style == 0 {
                continue;
            }
            let mut overlay = defaults.theme(style, night, window)?;
            // ContextThemeWrapper.initializeTheme copies the base and applies
            // the local style with force=true. Resolve aliases after merging.
            base.attributes.append(&mut overlay.attributes);
            overlay.styles.append(&mut base.styles);
            base.styles = overlay.styles;
        }
        Some(base)
    }
}

impl Defaults<'_> {
    /// Resolve a compiled layout path using the display qualifier order.
    pub fn layout_path(&self, id: u32, night: bool, window: Screen) -> Option<String> {
        if id >> 16 != 0x7f0e {
            return None;
        }
        let (mut row, _, _) = screen::select(&self.screens, id, night, window)?;
        if word(&mut row)? != 8 || word(&mut row)? & 1 != 0 {
            return None;
        }
        integer(&mut row)?;
        let (3, index) = value(&mut row)? else {
            return None;
        };
        self.selector_path(index)
    }

    /// Distinct file paths across all supported layout configurations.
    pub fn layout_files(&self) -> Option<std::collections::BTreeSet<String>> {
        let mut files = std::collections::BTreeSet::new();
        for t in &self.layouts {
            let n = integer(&mut t.get(12..)?)?;
            if n > 16384 {
                return None;
            }
            for i in 0..n {
                let Some(row) = super::entry(t, i as u32) else {
                    continue;
                };
                let (kind, index) = value(&mut row.get(8..)?)?;
                if kind == 3 {
                    files.insert(self.selector_path(index)?);
                }
                if files.len() > 8192 {
                    return None;
                }
            }
        }
        Some(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_includes_children_and_excludes_next_sibling() {
        // Synthetic binary XML, intentionally using a different local string
        // for android:theme. The resource map carries the authoritative ID.
        let mut file = Vec::new();
        for n in [0x80003u32, 0, 0x1c0001, 68, 3, 0, 256, 40, 0, 0, 8, 19] {
            file.extend(n.to_le_bytes());
        }
        file.extend(b"\x05\x05local\0\x08\x08RootView\0\x04\x04View\0\0\0");
        for n in [0x80180u32, 12, 0x01010000] {
            file.extend(n.to_le_bytes());
        }
        for (tag, attrs) in [
            (1u32, 0i32),
            (2, 1),
            (2, 0),
            (2, -1),
            (2, -1),
            (2, 0),
            (2, -1),
            (1, -1),
        ] {
            if attrs < 0 {
                for n in [0x100103, 24, 0, u32::MAX, u32::MAX, tag] {
                    file.extend(n.to_le_bytes());
                }
                continue;
            }
            for n in [
                0x100102,
                36 + 20 * attrs as u32,
                0,
                u32::MAX,
                u32::MAX,
                tag,
                0x140014,
                attrs as u32,
                0,
            ] {
                file.extend(n.to_le_bytes());
            }
            if attrs == 1 {
                for n in [u32::MAX, 0, u32::MAX, 0x01000008, 0x7f1505b6] {
                    file.extend(n.to_le_bytes());
                }
            }
        }
        let size = file.len() as u32;
        file[4..8].copy_from_slice(&size.to_le_bytes());
        let layout = Layout::parse(&file).unwrap();
        assert_eq!(layout.nodes, 4);
        assert_eq!(layout.scopes.len(), 1);
        let scope = &layout.scopes[0];
        assert_eq!(
            (scope.start, scope.end, scope.element.as_str(), scope.data),
            (1, 3, "View", 0x7f1505b6)
        );
        let last = file.len() - 4;
        file[last] = 2;
        assert!(Layout::parse(&file).is_none());
    }
}
