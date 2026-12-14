//! Android 2.26.43.72 CLDR parent selection.
use super::{Durations, Locale, plural};

// 0Pt.<clinit>, shared by 0GL.A01 and 0Q6.A00.
pub(super) fn european_portuguese(region: &str) -> bool {
    matches!(
        region,
        "AO" | "CV" | "GQ" | "FR" | "GW" | "LU" | "MO" | "MZ" | "PT" | "ST" | "CH" | "TL"
    )
}

// 0P8.A02 only infers scripts for five languages.
pub(super) fn inferred(language: &str, region: &str) -> &'static str {
    match (language, region) {
        ("az", "IQ" | "IR") | ("pa", "PK") | ("uz", "AF" | "CN") => "Arab",
        ("az" | "uz", "RU") => "Cyrl",
        ("az" | "uz", _) | ("sr", "ME") => "Latn",
        ("sr", _) => "Cyrl",
        ("pa", _) => "Guru",
        ("zh", "" | "CN" | "SG") => "Hans",
        ("zh", _) => "Hant",
        _ => "",
    }
}

// 0P8.A05 gates resource loading. 0GL.A01 uses the original language
// for CLDR, with its own legacy aliases and the CLDR flag set by 0Pj.A00.
pub(super) fn parents(lang: &str, region: &str, script: &str) -> Vec<String> {
    let script = if script.is_empty() {
        inferred(lang, region)
    } else {
        script
    };
    let required = match lang {
        "az" | "uz" => "Latn",
        "pa" => "Guru",
        "sr" => "Cyrl",
        _ => script,
    };
    if script != required {
        return vec![];
    }
    let lang = match lang {
        "he" => "iw",
        "yi" => "ji",
        "id" => "in",
        "fil" => "tl",
        _ if lang.len() == 3 => return vec![],
        _ => lang,
    };
    let base = match lang {
        "pt" if !european_portuguese(region) => Some("pt-BR"),
        "zh" => match script {
            "Hans" => Some("zh-CN"),
            "Hant" => Some("zh-TW"),
            _ => None,
        },
        _ if script == inferred(lang, "") => Some(lang),
        _ => None,
    };
    let mut tags: Vec<_> = base.map(str::to_owned).into_iter().collect();
    if region.len() == 2 && script == inferred(lang, region) {
        let tag = format!("{lang}-{region}");
        if base != Some(&tag) {
            tags.push(tag);
        }
    }
    tags
}

impl<'a> Durations<'a> {
    /// Load Android CLDR rows for a lowercase language, uppercase country and
    /// title-case script. Pass "" for a missing country or script. The host
    /// supplies decimal digits and the surrounding accessibility phrase.
    pub fn localized(
        pack: &'a [u8],
        language: &str,
        country: &str,
        script: &str,
        digits: [char; 10],
        description: &'a str,
    ) -> Option<Self> {
        let tags = parents(language, country, script);
        let names: Vec<_> = tags.iter().map(String::as_str).collect();
        // 0Pj.<init> searches country, language, then root.
        let quantity =
            plural::rule(&format!("{language}_{country}")).or_else(|| plural::rule("root"))?;
        Self::read(
            pack,
            &names,
            Locale {
                digits,
                quantity,
                description,
            },
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cldr_parents() {
        for (lang, region, script, want) in [
            ("zh", "HK", "", "zh-TW zh-HK"),
            ("zh", "HK", "Hans", "zh-CN"),
            ("zh", "SG", "", "zh-CN zh-SG"),
            ("pt", "BR", "", "pt-BR"),
            ("pt", "AO", "", "pt pt-AO"),
            ("pt", "US", "", "pt-BR pt-US"),
            ("sr", "ME", "", ""),
            ("sr", "ME", "Cyrl", "sr"),
            ("pa", "PK", "", ""),
            ("uz", "RU", "", ""),
            ("az", "IR", "", ""),
            ("fil", "PH", "", "tl tl-PH"),
            ("id", "ID", "", "in in-ID"),
            ("he", "IL", "", "iw iw-IL"),
            ("yi", "", "", "ji"),
            ("ast", "ES", "", ""),
            ("en", "GB", "", "en en-GB"),
            ("es", "419", "", "es"),
        ] {
            assert_eq!(
                parents(lang, region, script).join(" "),
                want,
                "{lang} {region} {script}"
            );
        }
    }
}
