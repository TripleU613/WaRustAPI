//! Android 2.26.43.72 voice timers and elapsed-time descriptions.

mod language;
pub mod plural;
pub mod translations;
use super::{cadence::Event, status_seek::Effect};

/// Quantity variant indexes in 0Pq.A01.
#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum Quantity {
    /// Default, also used for absent variants.
    Other,
    /// CLDR zero.
    Zero,
    /// CLDR one.
    One,
    /// CLDR two.
    Two,
    /// CLDR few.
    Few,
    /// CLDR many.
    Many,
}

/// Host locale settings for a selected pack row.
#[derive(Debug, Clone, Copy)]
pub struct Locale<'a> {
    /// Locale digits, zero through nine.
    pub digits: [char; 10],
    /// Integer plural rule for the active locale.
    pub quantity: fn(i32) -> Quantity,
    /// Resolved resource 0x7f125273, with the elapsed duration at %1$s.
    pub description: &'a str,
}

/// Default English rendering from the en row and 8zA.setSeekbarContentDescription.
pub const ENGLISH: Locale<'static> = Locale {
    digits: ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
    quantity: |n| {
        if n == 1 {
            Quantity::One
        } else {
            Quantity::Other
        }
    },
    description: "Voice message, %1$s elapsed",
};

/// Borrowed duration resources. The caller owns the APK language pack.
#[derive(Debug)]
pub struct Durations<'a> {
    locale: Locale<'a>,
    patterns: [&'a str; 2],
    joins: [&'a str; 3],
    units: [[Option<&'a str>; 6]; 3],
}

impl Durations<'static> {
    /// Base English keys 0xde, 0xdd, 0xf4, 0xf3, 0xee, 0x122, 0x11c and 0x117.
    pub fn english() -> Self {
        let unit = |other, one| [Some(other), None, Some(one), None, None, None];
        Self {
            locale: ENGLISH,
            patterns: ["m:ss", "h:mm:ss"],
            joins: ["%1$s, %2$s"; 3],
            units: [
                unit("%1$s seconds", "%1$s second"),
                unit("%1$s minutes", "%1$s minute"),
                unit("%1$s hours", "%1$s hour"),
            ],
        }
    }
}

impl<'a> Durations<'a> {
    /// Read assets/cldr_strings.pack in caller-specified fallback order,
    /// least to most specific (for example es, es-CL). No implicit language fallback.
    pub fn from_pack(pack: &'a [u8], tags: &[&str], locale: Locale<'a>) -> Option<Self> {
        Self::read(pack, tags, locale, false)
    }

    fn read(pack: &'a [u8], tags: &[&str], locale: Locale<'a>, automatic: bool) -> Option<Self> {
        let directory = Directory::parse(pack)?;
        if directory.encoding != 0 {
            return None;
        }
        let pool = directory.pool;
        let mut result = Self {
            locale,
            patterns: [""; 2],
            joins: [""; 3],
            units: [[None; 6]; 3],
        };
        let mut loaded = false;
        let mut joins = [[None; 3]; 3];
        let mut units = [[None; 2]; 3];
        for tag in tags {
            if tag.is_empty() {
                return None;
            }
            let Some(offset) = directory.offset(tag) else {
                if automatic {
                    continue;
                }
                return None;
            };
            let mut row = directory.rows.get(offset..)?;
            let plain = word(&mut row)?;
            let plural = word(&mut row)?;
            loaded |= plain > 0;
            // 0Pq.A00 uses key + offset + length. A01 quantity rows add
            // a one-byte count and a one-byte selector for each string.
            for _ in 0..plain {
                let key = word(&mut row)?;
                let value = string(&mut row, pool)?;
                match key {
                    0xde => result.patterns[0] = value,
                    0xdd => result.patterns[1] = value,
                    // 0Pj.<clinit> and A01 follow ID aliases only after all
                    // locale overrides are applied.
                    0xf4 => joins[0][0] = Some(value),
                    0xf2 => joins[0][1] = Some(value),
                    0xed => joins[0][2] = Some(value),
                    0xf3 => joins[1][0] = Some(value),
                    0xf1 => joins[1][1] = Some(value),
                    0xec => joins[1][2] = Some(value),
                    0xee => joins[2][0] = Some(value),
                    0xf0 => joins[2][1] = Some(value),
                    0xea => joins[2][2] = Some(value),
                    _ => {}
                }
            }
            for _ in 0..plural {
                let key = word(&mut row)?;
                let mut forms = [None; 6];
                for _ in 0..take::<1>(&mut row)?[0] {
                    let variant = usize::from(take::<1>(&mut row)?[0]);
                    *forms.get_mut(variant)? = Some(string(&mut row, pool)?);
                }
                match key {
                    // 0Pj.A03 also falls back by ID for missing unit records.
                    0x122 => units[0][0] = Some(forms),
                    0x124 => units[0][1] = Some(forms),
                    0x11c => units[1][0] = Some(forms),
                    0x11e => units[1][1] = Some(forms),
                    0x117 => units[2][0] = Some(forms),
                    0x119 => units[2][1] = Some(forms),
                    _ => {}
                }
            }
        }
        if automatic && !loaded && tags != ["en", "en-US"] {
            // 0Pj.<init> reloads US resources and changes the plural rule once.
            return Self::read(
                pack,
                &["en", "en-US"],
                Locale {
                    quantity: ENGLISH.quantity,
                    ..locale
                },
                true,
            );
        }
        for (out, choices) in result.joins.iter_mut().zip(joins) {
            *out = choices.into_iter().flatten().next()?;
        }
        for (out, choices) in result.units.iter_mut().zip(units) {
            *out = choices.into_iter().flatten().next()?;
        }
        if result.patterns.contains(&"")
            || result.joins.contains(&"")
            || result.units.iter().any(|row| row[0].is_none())
        {
            return None;
        }
        Some(result)
    }

    fn digits(&self, n: i32, pad: bool) -> String {
        let s = if pad {
            format!("{n:02}")
        } else {
            n.to_string()
        };
        s.chars()
            .map(|c| c.to_digit(10).map_or(c, |i| self.locale.digits[i as usize]))
            .collect()
    }

    /// 6qC.A07/A0M format seconds. A negative input bypasses both divisions.
    pub fn clock(&self, seconds: i32) -> String {
        let h = seconds.max(0) / 3600;
        let m = seconds.max(0) / 60 % 60;
        let s = if seconds < 0 { seconds } else { seconds % 60 };
        let mut pattern = self.patterns[usize::from(h > 0)].chars().peekable();
        let mut text = String::new();
        while let Some(c) = pattern.next() {
            let n = match c {
                'h' => h,
                'm' => m,
                's' => s,
                _ => {
                    text.push(c);
                    continue;
                }
            };
            let padded = pattern.next_if_eq(&c).is_some();
            text.push_str(&self.digits(n, padded));
        }
        text
    }

    /// Text for AeJ.A06 including the hidden half of a blinking second.
    pub fn countdown(&self, event: &Event) -> Option<String> {
        let Event::Time { seconds, .. } = event else {
            return None;
        };
        Some(self.clock(i32::try_from(*seconds).ok()?))
    }

    /// 6qC.A0C truncates milliseconds, retaining smaller units even at zero.
    pub fn description(&self, effect: Effect) -> Option<String> {
        let Effect::Describe(ms) = effect else {
            return None;
        };
        if ms < 0 {
            return None;
        }
        use translations::format::{Argument::Text, Symbols, render};
        let unit = |i: usize, n: i32| {
            let forms = &self.units[i];
            let value = forms[(self.locale.quantity)(n) as usize].or(forms[0])?;
            render(value, &[Text(&self.digits(n, false))], Symbols::default())
        };
        let join = |i: usize, a: &str, b: &str| {
            render(self.joins[i], &[Text(a), Text(b)], Symbols::default())
        };
        let s = unit(0, ms / 1000 % 60)?;
        let text = if ms >= 3600000 {
            let hm = join(1, &unit(2, ms / 3600000)?, &unit(1, ms / 60000 % 60)?)?;
            join(2, &hm, &s)?
        } else if ms >= 60000 {
            join(0, &unit(1, ms / 60000)?, &s)?
        } else {
            s
        };
        render(self.locale.description, &[Text(&text)], Symbols::default())
    }
}

// 0Pr.<init> shares the directory layout between CLDR and app text.
struct Directory<'a> {
    table: &'a [[u8; 11]],
    rows: &'a [u8],
    pool: &'a [u8],
    encoding: u8,
}
impl<'a> Directory<'a> {
    fn parse(pack: &'a [u8]) -> Option<Self> {
        let mut header = pack;
        let count = word(&mut header)?;
        let index = integer(&mut header)?;
        let [encoding] = take(&mut header)?;
        let strings = integer(&mut header)?;
        let (table, tail) = pack.get(11..index)?.as_chunks::<11>();
        if !tail.is_empty() || table.len() != count {
            return None;
        }
        Some(Self {
            table,
            rows: pack.get(index..strings)?,
            pool: pack.get(strings..)?,
            encoding,
        })
    }

    fn offset(&self, tag: &str) -> Option<usize> {
        let entry = self
            .table
            .iter()
            .find(|e| e[..7].split(|c| *c == 0).next() == Some(tag.as_bytes()))?;
        integer(&mut &entry[7..])
    }
}

fn take<const N: usize>(data: &mut &[u8]) -> Option<[u8; N]> {
    let (v, rest) = data.split_at_checked(N)?;
    *data = rest;
    v.try_into().ok()
}
fn word(data: &mut &[u8]) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(take(data)?)))
}
fn integer(data: &mut &[u8]) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(take(data)?)).ok()
}
fn string<'a>(row: &mut &[u8], pool: &'a [u8]) -> Option<&'a str> {
    let start = integer(row)?;
    let length = word(row)?;
    std::str::from_utf8(pool.get(start..)?.get(..length)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_does_not_change_timer_text() {
        let d = Durations::english();
        for (seconds, text) in [
            (0, "0:00"),
            (59, "0:59"),
            (60, "1:00"),
            (3599, "59:59"),
            (3600, "1:00:00"),
            (360000, "100:00:00"),
        ] {
            assert_eq!(
                d.countdown(&Event::Time {
                    seconds,
                    visible: false
                })
                .as_deref(),
                Some(text)
            );
        }
        assert_eq!(d.clock(-1), "0:-1");
        assert_eq!(d.countdown(&Event::Limit), None);
    }

    #[test]
    fn spoken_arguments_are_not_reinterpreted() {
        let mut d = Durations::english();
        d.locale.description = "[%s]";
        d.units[1][Quantity::Other as usize] = Some("%s %%2$s");
        d.joins[0] = "%2$s, %1$s";
        assert_eq!(
            d.description(Effect::Describe(122_000)).as_deref(),
            Some("[2 seconds, 2 %2$s]")
        );
    }

    #[test]
    fn spoken_uses_whole_seconds_and_keeps_lower_units() {
        let d = Durations::english();
        for (ms, expected) in [
            (999, "0 seconds"),
            (1000, "1 second"),
            (60000, "1 minute, 0 seconds"),
            (3600999, "1 hour, 0 minutes, 0 seconds"),
            (7261000, "2 hours, 1 minute, 1 second"),
        ] {
            assert_eq!(
                d.description(Effect::Describe(ms)),
                Some(format!("Voice message, {expected} elapsed"))
            );
        }
        assert!(d.description(Effect::Describe(-1)).is_none());
        assert!(d.description(Effect::Position(1)).is_none());
    }

    // Synthetic pack with the same 11-byte directory and typed record widths.
    fn fixture() -> Vec<u8> {
        let mut row = vec![5, 0, 3, 0];
        let mut pool = Vec::new();
        for (key, value) in [
            (0xddu16, "hh.mm.ss"),
            (0xde, "mm.ss"),
            (0xee, "%1$s + %2$s"),
            (0xf3, "%1$s / %2$s"),
            (0xf4, "%1$s & %2$s"),
            (0x117, "%1$sh"),
            (0x11c, "%1$sm"),
            (0x122, "%1$ss"),
        ] {
            row.extend(key.to_le_bytes());
            if key > 255 {
                row.extend([1, 0]);
            }
            row.extend((pool.len() as u32).to_le_bytes());
            row.extend((value.len() as u16).to_le_bytes());
            pool.extend_from_slice(value.as_bytes());
        }
        let mut pack = vec![1, 0, 22, 0, 0, 0, 0];
        pack.extend((22 + row.len() as u32).to_le_bytes());
        pack.extend(*b"xx\0\0\0\0\0\0\0\0\0");
        pack.extend(row);
        pack.extend(pool);
        pack
    }
    #[test]
    fn locale_digits_patterns_and_fallback() {
        let p = fixture();
        let d = Durations::from_pack(
            &p,
            &["xx"],
            Locale {
                digits: ['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩'],
                description: "[%1$s]",
                ..ENGLISH
            },
        )
        .unwrap();
        assert_eq!(d.clock(62), "٠١.٠٢");
        assert_eq!(d.clock(3600), "٠١.٠٠.٠٠");
        assert_eq!(
            d.description(Effect::Describe(3601000)).as_deref(),
            Some("[١h / ٠m + ١s]")
        );
    }

    #[test]
    fn missing_region_and_recursive_resource_aliases() {
        let mut pack = fixture();
        pack[11..13].copy_from_slice(b"en");
        for (offset, id) in [
            (42, 0xea_u16),
            (50, 0xec),
            (58, 0xed),
            (66, 0x119),
            (76, 0x11e),
            (86, 0x124),
        ] {
            pack[offset..offset + 2].copy_from_slice(&id.to_le_bytes());
        }
        for (language, country) in [("en", "NZ"), ("unknown", ""), ("pa", "PK")] {
            let loaded =
                Durations::localized(&pack, language, country, "", ENGLISH.digits, "[%1$s]")
                    .unwrap();
            assert_eq!(
                loaded.description(Effect::Describe(3_661_000)).unwrap(),
                "[1h / 1m + 1s]"
            );
            assert_eq!(
                loaded.description(Effect::Describe(61_000)).unwrap(),
                "[1m & 1s]"
            );
            assert!(matches!((loaded.locale.quantity)(1), Quantity::One));
        }
        assert!(Durations::from_pack(&pack, &["en", "en-NZ"], ENGLISH).is_none());
        pack[11..13].copy_from_slice(b"xx");
        assert!(Durations::localized(&pack, "en", "US", "", ENGLISH.digits, "%1$s").is_none());
    }

    #[test]
    fn incomplete_resource_rows_fail_closed() {
        let mut p = fixture();
        for end in 0..p.len() {
            assert!(Durations::from_pack(&p[..end], &["xx"], ENGLISH).is_none());
        }
        assert!(Durations::from_pack(&p, &["xy"], ENGLISH).is_none());
        p[18..22].fill(255);
        assert!(Durations::from_pack(&p, &["xx"], ENGLISH).is_none());
    }
}
