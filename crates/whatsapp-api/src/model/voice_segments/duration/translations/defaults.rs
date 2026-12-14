//! Compiled text in Android 2.26.43.72 resources.arsc. Includes inert inline spans before formatting.
pub mod layout;
pub mod screen;
pub mod selector;
pub mod theme;
use super::super::{Quantity, integer, take, word};
use super::Translations;
use screen::{Screen, Threshold};
use std::collections::BTreeMap;

/// Text selected from a compiled configuration, including the default.
#[derive(Debug, PartialEq)]
pub struct Compiled {
    /// Locale tag, "night", or "default".
    pub qualifier: String,
    /// Raw template before argument substitution.
    pub text: String,
}

// Android 2.26.43.72 ResTable_config at type +20. Ignore unsupported
// qualifiers instead of treating them as generic language overrides.
fn qualifier(ty: &[u8]) -> Option<String> {
    let config = ty.get(20..84)?;
    if config[..4] != 64u32.to_le_bytes() || config[4..8] != [0; 4] {
        return None;
    }
    let mut extra = [0; 52];
    if config[29] == 0x20 && config[8..12] == [0; 4] {
        extra[17] = 0x20;
        return (config[12..] == extra).then(|| "night".to_owned());
    }
    if config[12..] != extra {
        return None;
    }
    if config[8..12] == [0; 4] {
        return Some(String::new());
    }
    if !config[8..10].iter().all(u8::is_ascii_lowercase) {
        return None;
    }
    let mut tag = std::str::from_utf8(&config[8..10]).ok()?.to_owned();
    if config[10..12] != [0; 2] {
        if !config[10..12].iter().all(u8::is_ascii_uppercase) {
            return None;
        }
        tag.push('-');
        tag.push_str(std::str::from_utf8(&config[10..12]).ok()?);
    }
    Some(tag)
}

/// Borrowed compiled configurations for text, display resources and styles.
pub struct Defaults<'a> {
    layouts: Vec<&'a [u8]>,
    screens: Vec<screen::Table<'a>>,
    display: BTreeMap<(u8, bool), &'a [u8]>,
    arrays: BTreeMap<String, &'a [u8]>,
    configs: BTreeMap<String, [Option<&'a [u8]>; 2]>,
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
    /// Parse the uncompressed resources.arsc member. Only dense
    /// text, array, display and style tables from package 0x7f are used.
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
        let mut screens = Vec::new();
        let mut layouts = Vec::new();
        let mut display = BTreeMap::new();
        let mut arrays = BTreeMap::new();
        let mut configs = BTreeMap::new();
        let mut plain = None;
        let mut plural = None;
        while !types.is_empty() {
            let (kind, header, ty) = chunk(&mut types)?;
            // ResTable_type: 20 fixed bytes then 64-byte ResTable_config.
            if kind != 513
                || header != 84
                || ty[9] != 0
                || !matches!(ty[8], 3 | 6 | 7 | 14 | 0x10 | 0x12 | 0x15)
            {
                continue;
            }
            if ty[8] == 14 {
                if layouts.len() >= 128 {
                    return None;
                }
                layouts.push(ty);
            }
            if matches!(ty[8], 6 | 7 | 14 | 0x15)
                && let Some((threshold, night)) = Threshold::read(ty)
            {
                if screens.len() >= 128 {
                    return None;
                }
                screens.push(screen::Table {
                    threshold,
                    night,
                    data: ty,
                });
            }
            if matches!(ty[8], 14 | 0x15) {
                continue;
            }
            let Some(tag) = qualifier(ty) else {
                continue;
            };
            if matches!(ty[8], 6 | 7) {
                if (tag.is_empty() || tag == "night")
                    && display.insert((ty[8], tag == "night"), ty).is_some()
                {
                    return None;
                }
                continue;
            }
            if ty[8] == 3 {
                if arrays.insert(tag, ty).is_some() {
                    return None;
                }
                continue;
            }
            if !tag.is_empty() {
                let index = usize::from(ty[8] == 0x10);
                if configs.entry(tag).or_insert([None; 2])[index]
                    .replace(ty)
                    .is_some()
                {
                    return None;
                }
                continue;
            }
            match ty[8] {
                0x12 => plain = Some(ty),
                0x10 => plural = Some(ty),
                _ => {}
            }
        }
        Some(Self {
            screens,
            layouts,
            display,
            arrays,
            configs,
            pool,
            plain: plain?,
            plural: plural?,
        })
    }

    /// Read one default string, following bounded in-package aliases.
    pub fn get(&self, id: u32) -> Option<String> {
        self.plain_from(self.plain, id)
    }
    /// Read the default string and the spans of its final alias target.
    pub fn styled(&self, id: u32) -> Option<Styled> {
        self.styled_pool(Self::plain_index(self.plain, id)?)
    }

    /// Inspect a global pool entry, including entries used only in style maps.
    pub fn styled_pool(&self, index: u32) -> Option<Styled> {
        styled(self.pool, index)
    }

    fn plain_from(&self, ty: &[u8], id: u32) -> Option<String> {
        string(self.pool, Self::plain_index(ty, id)?)
    }

    fn plain_index(ty: &[u8], mut id: u32) -> Option<u32> {
        for _ in 0..8 {
            if id >> 16 != 0x7f12 {
                return None;
            }
            let mut record = entry(ty, id)?;
            if word(&mut record)? != 8 || word(&mut record)? & 1 != 0 {
                return None;
            }
            integer(&mut record)?;
            let (kind, value) = value(&mut record)?;
            match kind {
                3 => return Some(value),
                1 => id = value,
                _ => return None,
            }
        }
        None
    }

    /// Read the selected default plural template, falling back to other.
    /// The caller supplies the category, as for Translations::quantity.
    pub fn quantity(&self, id: u32, category: Quantity) -> Option<String> {
        self.plural_from(self.plural, id, category)
    }
    fn plural_from(&self, ty: &[u8], id: u32, category: Quantity) -> Option<String> {
        if id >> 16 != 0x7f10 {
            return None;
        }
        let mut record = entry(ty, id)?;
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

    /// Look up a compiled override only, using a literal table qualifier
    /// such as "es-ES", "es" or "night". No parent lookup is performed.
    pub fn direct(&self, tag: &str, id: u32, category: Option<Quantity>) -> Option<String> {
        let tables = self.configs.get(tag)?;
        match category {
            Some(q) => self.plural_from(tables[1]?, id, q),
            None => self.plain_from(tables[0]?, id),
        }
    }

    /// Resolve compiled text after an absent pack result. Uses exact locale,
    /// APK language parents, night and default in that order. This is a
    /// bounded lookup for the observed configurations. Pass language, region
    /// and script in that order, with empty strings for absent components.
    pub fn configured(
        &self,
        locale: (&str, &str, &str),
        night: bool,
        id: u32,
        category: Option<Quantity>,
    ) -> Option<Compiled> {
        for tag in candidates(locale, night) {
            if let Some(text) = self.direct(&tag, id, category) {
                return Some(Compiled {
                    qualifier: tag,
                    text,
                });
            }
        }
        Some(Compiled {
            qualifier: "default".into(),
            text: self.resolve(None, id, category)?,
        })
    }

    /// Resolve the default or night value at each alias hop. Unsupported
    /// selectors, theme attributes and references outside this package return None.
    pub fn display_value(&self, id: u32, night: bool) -> Option<DisplayValue> {
        self.display_for_screen(id, night, None)
    }

    /// Resolve screen size and orientation at every alias hop when provided.
    pub fn display_for_screen(
        &self,
        id: u32,
        night: bool,
        screen: Option<Screen>,
    ) -> Option<DisplayValue> {
        let record = self.display_record(id, night, screen)?;
        let ty = record.path.last()?.id >> 16;
        let raw = record.data;
        let scalar = match (ty, record.kind) {
            // AAPT expands even RGB4 and RGB8 to packed ARGB.
            (0x7f06, 28..=31) => DisplayScalar::Color { argb: raw },
            (0x7f07, 5) => dimension(raw)?,
            _ => return None,
        };
        Some(DisplayValue {
            path: record.path,
            scalar,
        })
    }

    /// Follow package-local aliases and preserve the terminal Res_value,
    /// including unresolved framework IDs and global string pool indices.
    pub fn display_record(
        &self,
        mut id: u32,
        night: bool,
        screen: Option<Screen>,
    ) -> Option<DisplayRecord> {
        let mut path = Vec::new();
        // Android 2.26.43.72 resources.arsc has up to five entries per path.
        for _ in 0..8 {
            if !matches!(id >> 16, 0x7f06 | 0x7f07)
                || path.iter().any(|hop: &DisplayHop| hop.id == id)
            {
                return None;
            }
            let ty = (id >> 16) as u8;
            let lookup = |dark| entry(self.display.get(&(ty, dark))?, id);
            let (mut record, override_used, threshold) = if let Some(window) = screen {
                let (record, dark, limits) = screen::select(&self.screens, id, night, window)?;
                (record, dark, Some(limits))
            } else {
                match night.then(|| lookup(true)).flatten() {
                    Some(r) => (r, true, None),
                    None => (lookup(false)?, false, None),
                }
            };
            if word(&mut record)? != 8 || word(&mut record)? & 1 != 0 {
                return None;
            }
            integer(&mut record)?;
            let (kind, raw) = value(&mut record)?;
            path.push(DisplayHop {
                id,
                night: override_used,
                threshold,
            });
            if kind == 1 && matches!(raw >> 16, 0x7f06 | 0x7f07) {
                id = raw;
                continue;
            }
            return Some(DisplayRecord {
                path,
                kind,
                data: raw,
            });
        }
        None
    }

    /// Collect scalar values from the reference package's default color
    /// and dimension IDs. Night overrides are applied on request.
    pub fn display_values(&self, night: bool) -> Option<Vec<DisplayValue>> {
        self.display_values_for_screen(night, None)
    }

    /// Collect the supported scalars selected for the supplied window.
    pub fn display_values_for_screen(
        &self,
        night: bool,
        screen: Option<Screen>,
    ) -> Option<Vec<DisplayValue>> {
        self.collect_display(|id| self.display_for_screen(id, night, screen))
    }

    /// Inspect all selected records including non-scalar values.
    pub fn display_records(
        &self,
        night: bool,
        screen: Option<Screen>,
    ) -> Option<Vec<DisplayRecord>> {
        self.collect_display(|id| self.display_record(id, night, screen))
    }

    fn collect_display<T>(&self, lookup: impl Fn(u32) -> Option<T>) -> Option<Vec<T>> {
        let mut result = Vec::new();
        for ty in [6u8, 7] {
            let table = self.display.get(&(ty, false))?;
            let count = integer(&mut table.get(12..)?)?;
            if count > 8192 {
                return None;
            }
            for i in 0..count {
                let id = 0x7f00_0000 | (u32::from(ty) << 16) | i as u32;
                if let Some(v) = lookup(id) {
                    result.push(v);
                }
            }
        }
        Some(result)
    }

    /// Resolve a type-3 array, retaining references and their optional text.
    /// Use the matching decompressed locale pack if available.
    pub fn array(
        &self,
        id: u32,
        locale: (&str, &str, &str),
        night: bool,
        local: Option<(&Translations, &[u8])>,
    ) -> Option<ResourceArray> {
        self.array_for_screen(id, locale, night, local, None)
    }

    /// Resolve array references using the same window as the scalar preview.
    pub fn array_for_screen(
        &self,
        id: u32,
        locale: (&str, &str, &str),
        night: bool,
        local: Option<(&Translations, &[u8])>,
        screen: Option<Screen>,
    ) -> Option<ResourceArray> {
        for tag in candidates(locale, night).chain(std::iter::once(String::new())) {
            let Some(table) = self.arrays.get(&tag) else {
                continue;
            };
            let Some(record) = entry(table, id) else {
                continue;
            };
            let mut array = self.array_record(id, tag, record, |key| {
                local
                    .and_then(|(s, p)| s.get(p, key))
                    .or_else(|| self.configured(locale, night, key, None).map(|c| c.text))
            })?;
            for item in &mut array.items {
                item.display = item
                    .reference
                    .and_then(|key| self.display_for_screen(key, night, screen));
            }
            return Some(array);
        }
        None
    }

    /// Enumerate the reference build's 57 array slots across all configurations.
    /// References remain unresolved to allow independent table inspection.
    pub fn array_inventory(&self) -> Option<Vec<ResourceArray>> {
        let mut result = Vec::new();
        if self.arrays.len() > 128 {
            return None;
        }
        let mut remaining = 1024usize;
        for (tag, table) in &self.arrays {
            if integer(&mut table.get(12..)?)? != 57 {
                return None;
            }
            for id in 0x7f03_0000..=0x7f03_0038 {
                if let Some(record) = entry(table, id) {
                    let array = self.array_record(id, tag.clone(), record, |_| None)?;
                    remaining = remaining.checked_sub(array.items.len())?;
                    result.push(array);
                }
            }
        }
        Some(result)
    }

    fn array_record(
        &self,
        id: u32,
        tag: String,
        mut record: &[u8],
        mut resolve: impl FnMut(u32) -> Option<String>,
    ) -> Option<ResourceArray> {
        // Android 2.26.43.72 resources.arsc type 3: parentless
        // ResTable_map_entry followed by one-based internal array keys.
        if id >> 16 != 0x7f03 || word(&mut record)? != 16 || word(&mut record)? & 1 == 0 {
            return None;
        }
        integer(&mut record)?;
        if integer(&mut record)? != 0 {
            return None;
        }
        let count = integer(&mut record)?;
        if count > 128 {
            return None;
        }
        let mut items = Vec::with_capacity(count);
        for i in 0..count {
            if integer(&mut record)? != 0x01000001 + i {
                return None;
            }
            let item = match value(&mut record)? {
                (3, index) => ArrayItem {
                    display: None,
                    reference: None,
                    text: Some(string(self.pool, index)?),
                },
                (1, key) => ArrayItem {
                    display: None,
                    reference: Some(key),
                    text: if key >> 16 == 0x7f12 {
                        resolve(key)
                    } else {
                        None
                    },
                },
                _ => return None,
            };
            if item.text.as_ref().is_some_and(|s| s.len() > 1024) {
                return None;
            }
            items.push(item);
        }
        Some(ResourceArray {
            id,
            qualifier: if tag.is_empty() {
                "default".into()
            } else {
                tag
            },
            items,
        })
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

/// A compiled array in source order, including empty arrays.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct ResourceArray {
    /// Android array resource ID.
    pub id: u32,
    /// Selected configuration or default.
    pub qualifier: String,
    /// Literal strings and references.
    pub items: Vec<ArrayItem>,
}

/// One compiled array value.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct ArrayItem {
    /// Original resource ID, absent for literal strings.
    pub reference: Option<u32>,
    /// Resolved color or dimension in a selected list, absent in the raw inventory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplayValue>,
    /// Literal or resolved string.
    pub text: Option<String>,
}

/// A resource lookup with its selected alias path.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct DisplayValue {
    /// Starts with the requested ID and ends at the scalar entry.
    pub path: Vec<DisplayHop>,
    /// Device-independent value before any pixel conversion.
    pub scalar: DisplayScalar,
}

/// Raw terminal display value from a selected simple resource entry.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct DisplayRecord {
    /// Selected configuration for every in-package hop.
    pub path: Vec<DisplayHop>,
    /// Android Res_value dataType.
    pub kind: u8,
    /// Raw 32-bit data, preserving float bits and external references.
    pub data: u32,
}

/// One configuration choice in an alias path.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct DisplayHop {
    /// Resource ID selected at this hop.
    pub id: u32,
    /// Whether the night table supplied the value.
    pub night: bool,
    /// Chosen size and orientation qualifiers when a screen was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<Threshold>,
}

/// Scalar types used by the reference arrays.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisplayScalar {
    /// Expanded Android color.
    Color {
        /// Packed alpha, red, green, blue in descending significance.
        argb: u32,
    },
    /// Exact signed dimension as numerator divided by denominator.
    Dimension {
        /// Signed mantissa.
        numerator: i32,
        /// Positive radix scale.
        denominator: u32,
        /// Original Android unit.
        unit: &'static str,
    },
}

fn dimension(raw: u32) -> Option<DisplayScalar> {
    // Res_value TYPE_DIMENSION: signed 24-bit mantissa, radix at bits
    // 4..5 and unit in the low nibble. 2.26.43.72 uses px, dp and sp.
    let unit = match raw & 15 {
        0 => "px",
        1 => "dp",
        2 => "sp",
        _ => return None,
    };
    if raw & 0xc0 != 0 {
        return None;
    }
    let denominator = 1 << [0, 7, 15, 23][((raw >> 4) & 3) as usize];
    Some(DisplayScalar::Dimension {
        numerator: (raw as i32) >> 8,
        denominator,
        unit,
    })
}

fn candidates(locale: (&str, &str, &str), night: bool) -> impl Iterator<Item = String> {
    let (lang, region, script) = locale;
    let mut tags = super::super::language::parents(lang, region, script);
    if !tags.is_empty() {
        let base = match lang {
            "he" => "iw",
            "id" => "in",
            "fil" => "tl",
            other => other,
        };
        if !tags.iter().any(|t| t == base) {
            tags.insert(0, base.to_owned());
        }
    }
    tags.into_iter()
        .rev()
        .chain(night.then(|| "night".to_owned()))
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

/// One Android inline annotation with half-open ranges in both encodings.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Span {
    /// Uninterpreted name and attributes from the same global pool.
    pub descriptor: String,
    /// Android code units, with the inclusive last unit converted to exclusive.
    pub utf16: std::ops::Range<usize>,
    /// Safe slice of the original decoded UTF-8 text.
    pub bytes: std::ops::Range<usize>,
}

/// A raw resource and its spans in stored order, before any substitutions.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Styled {
    /// Plain text, without inserted markup.
    pub text: String,
    /// Offsets apply only to this text.
    pub spans: Vec<Span>,
}

fn styled(pool: &[u8], index: u32) -> Option<Styled> {
    let text = string(pool, index)?;
    let mut result = Styled {
        text,
        spans: Vec::new(),
    };
    // 2.26.43.72 resources.arsc global ResStringPool. Style offsets
    // immediately follow the string offsets in the 28-byte header layout.
    let mut fields = pool.get(8..)?;
    let count = integer(&mut fields)?;
    let styles = integer(&mut fields)?;
    let mut starts = pool.get(20..)?;
    let strings_start = integer(&mut starts)?;
    let styles_start = integer(&mut starts)?;
    if styles > count || count.checked_add(styles)? > strings_start.checked_sub(28)? / 4 {
        return None;
    }
    if index as usize >= styles {
        return Some(result);
    }
    let offset = integer(&mut pool.get(28 + 4 * (count + index as usize)..)?)?;
    if offset == u32::MAX as usize {
        return Some(result);
    }
    if styles_start <= strings_start || offset % 4 != 0 {
        return None;
    }
    let mut records = pool.get(styles_start..)?.get(offset..)?;
    // Mark the interior of surrogate pairs as an invalid slice boundary.
    let mut boundaries = vec![Some(0)];
    for (pos, ch) in result.text.char_indices() {
        if ch.len_utf16() == 2 {
            boundaries.push(None);
        }
        boundaries.push(Some(pos + ch.len_utf8()));
    }
    loop {
        // ResStringPool_span triples: descriptor index, inclusive first and last.
        let name = integer(&mut records)?;
        if name == u32::MAX as usize {
            return Some(result);
        }
        if result.spans.len() >= 4096 {
            return None;
        }
        let start = integer(&mut records)?;
        let end = integer(&mut records)?.checked_add(1)?;
        if start >= end {
            return None;
        }
        let first = boundaries.get(start).copied().flatten()?;
        let last = boundaries.get(end).copied().flatten()?;
        let bytes = first..last;
        let descriptor = string(pool, name as u32)?;
        if descriptor.len() > 1024 {
            return None;
        }
        result.spans.push(Span {
            descriptor,
            utf16: start..end,
            bytes,
        });
    }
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
    #[test]
    fn inclusive_styles_preserve_supplementary_characters() {
        let mut pool = vec![0; 28];
        pool[8] = 2;
        pool[12] = 1;
        pool[20] = 40;
        pool[24] = 56;
        for v in [0u32, 9, 0] {
            pool.extend(v.to_le_bytes());
        }
        pool.extend([4, 6]);
        pool.extend("a😀b".as_bytes());
        pool.extend([0, 4, 4, b's', b'p', b'a', b'n', 0]);
        for v in [1u32, 1, 2, 1, 0, 3, u32::MAX] {
            pool.extend(v.to_le_bytes());
        }
        let entry = styled(&pool, 0).unwrap();
        assert_eq!(entry.spans.len(), 2);
        assert_eq!(entry.spans[0].utf16, 1..3);
        assert_eq!(&entry.text[entry.spans[0].bytes.clone()], "😀");
        assert_eq!(entry.spans[1].bytes, 0..6);
        assert!(styled(&pool, 1).unwrap().spans.is_empty());
        assert!(styled(&pool[..80], 0).is_none());
        for (pos, v) in [
            (60, 2),
            (64, 1),
            (64, 4),
            (60, 3),
            (56, 2),
            (36, 1),
            (12, 3),
            (24, 40),
        ] {
            let mut invalid = pool.clone();
            invalid[pos] = v;
            assert!(styled(&invalid, 0).is_none());
        }
        pool[36..40].fill(255);
        assert!(styled(&pool, 0).unwrap().spans.is_empty());
    }

    #[test]
    fn signed_dimensions_and_array_alias_targets() {
        for (raw, numerator, denominator, unit) in [
            (0xe02, 14, 1, "sp"),
            (0xc02, 12, 1, "sp"),
            (0xffffc011, -64, 128, "dp"),
            (0x400030, 16384, 8388608, "px"),
        ] {
            assert_eq!(
                dimension(raw),
                Some(DisplayScalar::Dimension {
                    numerator,
                    denominator,
                    unit
                })
            );
        }
        assert!(dimension(0x0f).is_none());
    }

    fn ty(count: u32) -> Vec<u8> {
        let mut bytes = vec![0; 84];
        bytes[12..16].copy_from_slice(&count.to_le_bytes());
        bytes[16..20].copy_from_slice(&(84 + 4 * count).to_le_bytes());
        bytes
    }

    #[test]
    fn supported_qualifiers_only() {
        let mut ty = [0; 84];
        ty[20] = 64;
        assert_eq!(qualifier(&ty).as_deref(), Some(""));
        ty[49] = 32;
        assert_eq!(qualifier(&ty).as_deref(), Some("night"));
        ty[28..32].copy_from_slice(b"frCA");
        assert_eq!(qualifier(&ty), None);
        ty[49] = 0;
        assert_eq!(qualifier(&ty).as_deref(), Some("fr-CA"));
        ty[32] = 1;
        assert_eq!(qualifier(&ty), None);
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
        let mut local = ty(1);
        local.extend(0u32.to_le_bytes());
        local.extend([8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3, 1, 0, 0, 0]);
        let mut d = Defaults {
            screens: Vec::new(),
            layouts: Vec::new(),
            display: BTreeMap::new(),
            arrays: BTreeMap::new(),
            configs: BTreeMap::new(),
            pool: &pool,
            plain: &plain,
            plural: &plural,
        };
        let mut colors = ty(2);
        for off in [0u32, 16] {
            colors.extend(off.to_le_bytes());
        }
        for (kind, v) in [(1, 0x7f060001u32), (28, 0x80123456)] {
            colors.extend([8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, kind]);
            colors.extend(v.to_le_bytes());
        }
        let payload = colors.len() - 4;
        let mut dark = colors.clone();
        dark[84..88].fill(255);
        dark[payload..].copy_from_slice(&0xffabcdefu32.to_le_bytes());
        let mut cycle = colors.clone();
        cycle[payload - 1] = 1;
        cycle[payload..].copy_from_slice(&0x7f060000u32.to_le_bytes());
        d.display.insert((6, false), &colors);
        d.display.insert((6, true), &dark);
        let v = d.display_value(0x7f060000, true).unwrap();
        assert_eq!(v.scalar, DisplayScalar::Color { argb: 0xffabcdef });
        assert!(!v.path[0].night && v.path[1].night);
        // Framework color references in the 2.26.43.72 API 31 table
        // terminate local resolution and remain inspectable.
        let mut external = colors.clone();
        external[payload - 1] = 1;
        external[payload..].copy_from_slice(&0x01060001u32.to_le_bytes());
        d.display.insert((6, true), &external);
        let raw = d.display_record(0x7f060000, true, None).unwrap();
        assert_eq!((raw.kind, raw.data, raw.path.len()), (1, 0x01060001, 2));
        assert!(d.display_value(0x7f060000, true).is_none());
        d.display.insert((6, true), &cycle);
        assert!(d.display_value(0x7f060000, true).is_none());
        let mut array = ty(1);
        array.extend(0u32.to_le_bytes());
        array.extend([16, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0]);
        for (i, (kind, v)) in [(3, 1u32), (1, 0x7f120000), (1, 0x7f060001)]
            .into_iter()
            .enumerate()
        {
            array.extend((0x01000001 + i as u32).to_le_bytes());
            array.extend([8, 0, 0, kind]);
            array.extend(v.to_le_bytes());
        }
        let mut broken = array.clone();
        broken[104] = 0;
        d.arrays.insert(String::new(), &array);
        d.arrays.insert("night".into(), &broken);
        let result = d.array(0x7f030000, ("en", "US", ""), false, None).unwrap();
        assert_eq!(result.items[0].text.as_deref(), Some("b"));
        assert_eq!(result.items[1].text.as_deref(), Some("a"));
        assert_eq!(result.items[2].reference, Some(0x7f060001));
        assert!(result.items[2].text.is_none());
        assert_eq!(
            result.items[2].display.as_ref().unwrap().scalar,
            DisplayScalar::Color { argb: 0x80123456 }
        );
        assert!(d.array(0x7f030000, ("en", "US", ""), true, None).is_none());
        assert!(d.array(0x7f120000, ("en", "US", ""), false, None).is_none());
        assert_eq!(d.styled(0x7f120000).unwrap().text, "a");
        assert!(d.styled(0x7f120002).is_none());
        for tag in ["night", "fr", "fr-CA", "zh-CN", "zh-TW", "iw"] {
            d.configs.insert(tag.into(), [Some(&local), None]);
        }
        for (locale, night, expected) in [
            (("fr", "CA", ""), true, "fr-CA"),
            (("fr", "BE", ""), true, "fr"),
            (("he", "IL", ""), false, "iw"),
            (("zh", "TW", "Hans"), false, "zh-CN"),
            (("en", "US", ""), true, "night"),
            (("en", "US", ""), false, "default"),
        ] {
            let result = d.configured(locale, night, 0x7f120000, None).unwrap();
            assert_eq!(result.qualifier, expected);
            assert_eq!(result.text, if expected == "default" { "a" } else { "b" });
        }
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
