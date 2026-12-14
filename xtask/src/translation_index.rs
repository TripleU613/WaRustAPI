//! Inspect compressed string metadata without running APK code.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use whatsapp_api::model::status_privacy::coordinator::PostingTime;
use whatsapp_api::model::status_privacy::reuse::{
    LegacyReturn, Probe as AudienceProbe, early::Early, fresh::Lookup as AudienceLookup,
};
use whatsapp_api::model::voice_segments::duration::{
    Quantity, plural,
    translations::{
        Translations,
        archive::{audit, inspect, unpack},
        defaults::{Defaults, layout::Layout, screen::Screen, selector::Selector},
        format::{Argument, Formatted, Symbols, render_with_fallback},
    },
};

fn xz(input: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut child = Command::new("xz")
        .env_remove("XZ_DEFAULTS")
        .env_remove("XZ_OPT")
        .args([
            "--format=xz",
            "--decompress",
            "--stdout",
            "--threads=1",
            "--memlimit-decompress=128MiB",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let mut output = Vec::new();
    let ok = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input));
        let read = stdout.take(size as u64 + 1).read_to_end(&mut output);
        read.ok() == Some(size) && matches!(writer.join(), Ok(Ok(())))
    });
    (child.wait().ok()?.success() && ok).then_some(output)
}

fn selection(tag: &str) -> Result<(&str, &str, &str), String> {
    let parts: Vec<_> = tag.split('-').collect();
    let (lang, script, region) = match parts.as_slice() {
        [l] => (*l, "", ""),
        [l, s] if s.len() == 4 => (*l, *s, ""),
        [l, r] => (*l, "", *r),
        [l, s, r] if s.len() == 4 && r.len() == 2 => (*l, *s, *r),
        _ => return Err(format!("invalid locale {tag}")),
    };
    if !(2..=3).contains(&lang.len())
        || !lang.bytes().all(|c| c.is_ascii_lowercase())
        || (!script.is_empty()
            && (!script.as_bytes()[0].is_ascii_uppercase()
                || !script.as_bytes()[1..].iter().all(u8::is_ascii_lowercase)))
        || (parts.len() > 1 && script.is_empty() && region.is_empty())
        || (!region.is_empty()
            && (region.len() != 2 || !region.bytes().all(|c| c.is_ascii_uppercase())))
    {
        return Err(format!("invalid locale {tag}"));
    }
    Ok((lang, region, script))
}

pub struct Choice<'a> {
    pub layout_themes: bool,
    pub view_theme: Option<&'a str>,
    pub activity_themes: bool,
    pub selector_theme: Option<&'a str>,
    pub selector_states: Option<&'a str>,
    pub display_records: bool,
    pub screen_dp: Option<Screen>,
    pub display_values: bool,
    pub arrays: bool,
    pub styled_pool: Option<u32>,
    pub privacy_bindings: Option<&'a Path>,
    pub privacy_lists: &'a [u32],
    pub privacy_flags: Option<&'a str>,
    pub status_privacy: Option<&'a str>,
    pub channel_intro: bool,
    pub call_wave: Option<&'a Path>,
    pub form: Option<&'a str>,
    pub count: Option<i32>,
    pub decimal: Option<&'a str>,
    pub format_json: Option<&'a Path>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatInput {
    arguments: Vec<serde_json::Value>,
    zero_digit: Option<char>,
    decimal_separator: Option<char>,
    #[serde(default)]
    english_fallback: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedPrivacy {
    early: Option<Early>,
    saved_early: Option<Early>,
    legacy_return: Option<LegacyReturn>,
    saved_legacy_return: Option<LegacyReturn>,
    posting_time: Option<PostingTime>,
    saved_posting_time: Option<PostingTime>,
    fresh: Option<Vec<Option<AudienceLookup>>>,
    saved_fresh: Option<Vec<Option<AudienceLookup>>>,
    reuse: Option<AudienceProbe>,
    saved_reuse: Option<AudienceProbe>,
    posting_history: Option<Vec<whatsapp_api::model::status_privacy::composer::history::Entry>>,
    coordinator: Option<Vec<whatsapp_api::model::status_privacy::coordinator::Event>>,
    guard: Option<whatsapp_api::model::status_privacy::composer::Guard>,
    saved_guard: Option<whatsapp_api::model::status_privacy::composer::Guard>,
    composer: Option<whatsapp_api::model::status_privacy::composer::Composer>,
    saved_composer: Option<whatsapp_api::model::status_privacy::composer::Composer>,
    values: whatsapp_api::model::status_privacy::preferences::Preferences,
    selected: Vec<u32>,
    counts: whatsapp_api::model::status_privacy::LoadedCounts,
    record_mode: Option<i32>,
    save_modes: Option<Vec<i32>>,
    valid_members: Option<std::collections::BTreeMap<u32, u32>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PrivacyInput {
    cache: Option<CachedPrivacy>,
    #[serde(default)]
    refresh_counts:
        std::collections::BTreeMap<usize, whatsapp_api::model::status_privacy::RefreshCounts>,
    #[serde(default)]
    extra_latched: bool,
    #[serde(default)]
    steps: Vec<whatsapp_api::model::status_privacy::SelectionStep>,
    state: whatsapp_api::model::status_privacy::BindingState,
    #[serde(default)]
    list_models: std::collections::BTreeMap<
        u32,
        whatsapp_api::model::status_privacy::composer::history::CustomList,
    >,
    member_contacts: Option<std::collections::BTreeMap<String, Option<u32>>>,
    #[serde(default)]
    lists: std::collections::BTreeMap<u32, whatsapp_api::model::status_privacy::SavedList>,
    zero_digit: Option<char>,
}

impl PrivacyInput {
    fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(1048577)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 1048576 {
            return Err("privacy JSON exceeds 1 MiB".into());
        }
        let mut data: Self = serde_json::from_slice(&bytes).map_err(|_| "invalid privacy JSON")?;
        if data.member_contacts.is_some() && data.list_models.is_empty() {
            return Err("member_contacts requires list_models".into());
        }
        for (id, row) in std::mem::take(&mut data.list_models) {
            let (list, converted) = row.into_saved_list(data.member_contacts.as_ref())?;
            if data.lists.insert(id, list).is_some() {
                return Err("duplicate privacy list source".into());
            }
            if let (Some(cache), Some(n)) = (&mut data.cache, converted) {
                let counts = cache.valid_members.get_or_insert_with(Default::default);
                if counts.insert(id, n).is_some_and(|old| old != n) {
                    return Err("conflicting filtered privacy member count".into());
                }
            }
        }
        Ok(data)
    }
}

fn formatted(
    template: &str,
    path: &Path,
    english: impl FnOnce() -> Option<String>,
) -> Result<Formatted, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(1048577)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1048576 {
        return Err("format JSON exceeds 1 MiB".into());
    }
    let input: FormatInput = serde_json::from_slice(&bytes).map_err(|_| "invalid format JSON")?;
    let args = input
        .arguments
        .iter()
        .map(|v| match v {
            serde_json::Value::String(s) => Some(Argument::Text(s)),
            serde_json::Value::Number(n) if n.is_f64() => n.as_f64().map(Argument::Float),
            serde_json::Value::Number(n) => n.as_i64().map(Argument::Integer),
            serde_json::Value::Null => Some(Argument::Null),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("unsupported format argument")?;
    let symbols = Symbols {
        zero: input.zero_digit.unwrap_or('0'),
        decimal: input.decimal_separator.unwrap_or('.'),
    };
    let fallback = if input.english_fallback {
        english()
    } else {
        None
    };
    render_with_fallback(template, fallback.as_deref(), &args, symbols)
        .map_err(|e| format!("template formatting failed: {e:?}"))
}

// 0Fc.A0U compares the long to one. A0S compares the original
// spelling against "1", so even "1.0" uses the English other form.
fn english_form(n: Number<'_>) -> Quantity {
    match n {
        Number::Integer(1) | Number::Decimal("1") => Quantity::One,
        _ => Quantity::Other,
    }
}

fn slot(q: Quantity) -> &'static str {
    ["other", "zero", "one", "two", "few", "many"][q as usize]
}

#[derive(Clone, Copy)]
enum Number<'a> {
    Integer(i32),
    Decimal(&'a str),
}
fn automatic(tag: &str, count: Number<'_>) -> Result<Quantity, String> {
    let (lang, region, _) = selection(tag)?;
    match count {
        Number::Integer(n) => plural::integer(lang, region, n)
            .ok_or_else(|| format!("no integer plural rule for {tag}")),
        Number::Decimal(s) => plural::decimal(lang, region, s)
            .ok_or_else(|| format!("invalid decimal or unknown plural rule for {tag}")),
    }
}

pub fn run(
    path: &Path,
    id: &str,
    audit_streams: bool,
    decode_text: bool,
    locale: Option<&str>,
    night: bool,
    choice: Choice<'_>,
) -> Result<(), String> {
    let id =
        u32::from_str_radix(id.strip_prefix("0x").unwrap_or(id), 16).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let in_pack = matches!(id,0x7f120000..=0x7f12565f|0x7f100000..=0x7f100373);
    if !in_pack && (!decode_text || !matches!(id,0x7f120000..=0x7f125c09|0x7f100000..=0x7f10037c)) {
        return Err("unsupported resource ID or compiled-only ID without --decode-text".into());
    }
    let parts = locale.map(selection).transpose()?;
    let selected = parts
        .filter(|_| in_pack)
        .and_then(|(l, r, s)| Translations::for_locale(l, r, s));
    let Choice {
        layout_themes,
        view_theme,
        activity_themes,
        selector_theme,
        selector_states,
        display_records,
        screen_dp,
        display_values,
        arrays,
        styled_pool,
        privacy_flags,
        privacy_lists,
        privacy_bindings,
        status_privacy,
        channel_intro,
        call_wave,
        form,
        count,
        decimal,
        format_json,
    } = choice;
    let count = count
        .map(Number::Integer)
        .or_else(|| decimal.map(Number::Decimal));
    let category = if let Some(n) = count {
        if id >> 16 != 0x7f10 {
            return Err("numeric selection requires a plural ID".into());
        }
        Some(automatic(
            locale.ok_or("numeric selection requires --locale")?,
            n,
        )?)
    } else if id >> 16 == 0x7f10 {
        Some(match form.unwrap_or("other") {
            "other" => Quantity::Other,
            "zero" => Quantity::Zero,
            "one" => Quantity::One,
            "two" => Quantity::Two,
            "few" => Quantity::Few,
            "many" => Quantity::Many,
            _ => return Err("invalid category".into()),
        })
    } else if form.is_some() {
        return Err("--category requires a plural ID".into());
    } else {
        None
    };
    let mut translated = None;
    let mut list_pack = None;
    let list_locale = parts
        .filter(|_| channel_intro || call_wave.is_some() || arrays || status_privacy.is_some())
        .and_then(|(l, r, s)| Translations::for_locale(l, r, s));
    let mut matched = false;
    let mut rows = Vec::new();
    let mut streams = Vec::new();
    for i in 0..zip.len() {
        if !in_pack && !audit_streams && list_locale.is_none() {
            break;
        }
        let file = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = file.name().map_err(|e| e.to_string())?.into_owned();
        if !name.starts_with("assets/compressed/strings/strings_") || !name.ends_with(".spo") {
            continue;
        }
        drop(file);
        let mut bytes = Vec::new();
        zip.by_index(i)
            .map_err(|e| e.to_string())?
            .take(1048577)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 1048576 {
            return Err("translation archive exceeds 1 MiB".into());
        }
        let pack = if decode_text {
            Some(unpack(&bytes, xz).ok_or_else(|| format!("pack verification failed for {name}"))?)
        } else {
            None
        };
        if list_locale.as_ref().is_some_and(|s| s.asset() == name) {
            list_pack = pack.clone();
        }
        if let Some((selection, bytes)) = selected
            .as_ref()
            .filter(|s| s.asset() == name)
            .zip(pack.as_ref())
        {
            matched = true;
            translated = match category {
                Some(q) => selection.quantity(bytes, id, q),
                None => selection.get(bytes, id),
            };
        }
        if audit_streams {
            let checks =
                audit(&bytes, xz).ok_or_else(|| format!("stream audit failed for {name}"))?;
            for (index, c) in checks.into_iter().enumerate() {
                let blocks=c.blocks.map(|pair|pair.map(|b|serde_json::json!({"offset":b.offset,"bytes":b.bytes,"profile":b.profile})));
                streams.push(serde_json::json!({"asset":name,"index":index,"method":c.method,"bytes":c.size,"decoded_bytes":c.decoded_bytes,"expected_xxh64":format!("{:016x}",c.checksum),"verified":c.verified,"blocks":blocks}));
            }
        }
        if !in_pack {
            continue;
        }
        for r in inspect(&bytes, id, xz)
            .ok_or_else(|| format!("check ID, xz and archive format for {name}"))?
        {
            let mut row = serde_json::json!({"asset":name,"locale":r.tag,"plain":r.plain,"plural":r.plural,"encoded_bytes":r.length});
            if id < 0x7f12_0000 {
                row["forms"] = serde_json::json!({"other":r.forms[0],"zero":r.forms[1],"one":r.forms[2],"two":r.forms[3],"few":r.forms[4],"many":r.forms[5]});
            }
            if decode_text {
                row["pack_verified"] = pack.is_some().into();

                let direct = if let Some(n) = count {
                    let q = automatic(&r.tag, n)?;
                    row["category"] = slot(q).into();
                    Some(q)
                } else {
                    category
                };
                let text = pack.as_ref().and_then(|p| r.lookup(p, id, direct));
                if pack.is_some() && r.length.or(r.forms[0]).is_some() && text.is_none() {
                    return Err(format!("invalid translation in {name}"));
                }
                row["text"] = text.into();
            }
            rows.push(row);
        }
    }
    if in_pack && rows.is_empty() {
        return Err("no translation archives".into());
    }
    let mut output = serde_json::json!({"resource":format!("{id:#010x}"),"rows":rows});
    if audit_streams {
        output["streams"] = streams.into();
    }
    if decode_text {
        let mut bytes = Vec::new();
        const LIMIT: u64 = 32 * 1024 * 1024;
        zip.by_name("resources.arsc")
            .map_err(|e| e.to_string())?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("resources.arsc exceeds 32 MiB".into());
        }
        let defaults = Defaults::parse(&bytes).ok_or("unsupported resources.arsc")?;
        let mut budget = 64 * 1024 * 1024usize;
        let mut layout_xml = |path: &str| -> Result<Layout, String> {
            let mut xml = Vec::new();
            zip.by_name(path)
                .map_err(|e| e.to_string())?
                .take(1_048_577)
                .read_to_end(&mut xml)
                .map_err(|e| e.to_string())?;
            budget = budget
                .checked_sub(xml.len())
                .ok_or("layout inventory exceeds 64 MiB")?;
            Layout::parse(&xml).ok_or_else(|| format!("invalid layout {path}"))
        };
        let mut scope_keys = std::collections::BTreeSet::new();
        if layout_themes {
            let files = defaults.layout_files().ok_or("invalid layout tables")?;
            let mut nodes = 0;
            let mut scopes = std::collections::BTreeMap::new();
            for path in &files {
                let layout = layout_xml(path)?;
                nodes += layout.nodes;
                if !layout.scopes.is_empty() {
                    scope_keys.extend(layout.scopes.iter().filter(|s| s.kind == 2).map(|s| s.data));
                    scopes.insert(path, layout);
                }
            }
            output["layout_themes"] =
                serde_json::json!({"files":files.len(),"nodes":nodes,"layouts":scopes});
        }
        let view = if let Some(spec) = view_theme {
            let (id, node) = spec.split_once(':').ok_or("expected layout ID:index")?;
            let id = u32::from_str_radix(id.strip_prefix("0x").unwrap_or(id), 16)
                .map_err(|_| "invalid layout ID")?;
            let node = node.parse::<usize>().map_err(|_| "invalid node index")?;
            let path = defaults
                .layout_path(id, night, screen_dp.ok_or("missing screen")?)
                .ok_or("missing layout")?;
            let layout = layout_xml(&path)?;
            output["view_theme"] =
                serde_json::json!({"id":id,"file":path,"node":node,"layout":&layout});
            Some((layout, node))
        } else {
            None
        };
        let privacy = if let Some(input) = status_privacy {
            use whatsapp_api::model::status_privacy::Branch;
            let branch = if input == "dynamic" {
                Branch::Dynamic
            } else {
                Branch::Configured(
                    input
                        .parse()
                        .map_err(|_| "expected dynamic or signed configuration")?,
                )
            };
            let window = screen_dp.ok_or("missing screen")?;
            let locale = parts.ok_or("missing locale")?;
            if list_locale.is_some() && list_pack.is_none() {
                return Err("missing selected pack".into());
            }
            let lookup = |key| {
                list_locale
                    .as_ref()
                    .zip(list_pack.as_ref())
                    .and_then(|(s, p)| s.get(p, key))
                    .or_else(|| {
                        defaults
                            .configured(locale, night, key, None)
                            .map(|c| c.text)
                    })
            };
            if let Some(input) = privacy_flags {
                if branch != Branch::Dynamic {
                    return Err("--privacy-flags requires --status-privacy dynamic".into());
                }
                let flags = if input == "none" {
                    Vec::new()
                } else {
                    input
                        .split(',')
                        .map(str::parse)
                        .collect::<Result<Vec<_>, _>>()?
                };
                let (handles, rows): (Vec<_>, Vec<_>) =
                    whatsapp_api::model::status_privacy::audience_rows(
                        &flags,
                        privacy_lists,
                        lookup,
                    )
                    .map_err(|key| format!("missing row label {key:#010x}"))?
                    .into_iter()
                    .unzip();
                let mut files = Vec::new();
                for row in &rows {
                    let path = defaults
                        .layout_path(row.layout, night, window)
                        .ok_or("missing privacy row layout")?;
                    layout_xml(&path)?;
                    files.push(path);
                }
                output["privacy_rows"] = serde_json::json!({"rows":rows,"files":files});
                if let Some(path) = privacy_bindings {
                    let data = PrivacyInput::read(path)?;
                    if !data.steps.is_empty() {
                        output["privacy_rows"]["history"] = serde_json::json!(
                            whatsapp_api::model::status_privacy::selection_history(
                                &flags,
                                privacy_lists,
                                data.extra_latched,
                                &data.steps
                            )
                        );
                    }
                    let symbols = Symbols {
                        zero: data.zero_digit.unwrap_or('0'),
                        ..Default::default()
                    };
                    let quantity = |key, n| {
                        let q = plural::integer(locale.0, locale.1, n)?;
                        let template = list_locale
                            .as_ref()
                            .zip(list_pack.as_ref())
                            .and_then(|(s, p)| s.quantity(p, key, q))
                            .or_else(|| {
                                defaults
                                    .configured(locale, night, key, Some(q))
                                    .map(|c| c.text)
                            })?;
                        whatsapp_api::model::voice_segments::duration::translations::format::render(
                            &template,
                            &[Argument::Integer(n.into())],
                            symbols,
                        )
                    };
                    if let Some(cache) = data.cache {
                        use whatsapp_api::model::status_privacy::{
                            RefreshCounts, SelectionStep, preferences::Preferences,
                            selection_history,
                        };
                        let mut values = cache.values;
                        let first_valid_members = cache.selected.first().and_then(|id| {
                            // LX/8cl.invoke case 45 only filters LX/8DN.A01 entries.
                            // A zero displayed count guarantees an empty converted list.
                            if data.lists.get(id).is_some_and(|list| list.members == 0) {
                                Some(0)
                            } else {
                                cache.valid_members.as_ref()?.get(id).copied()
                            }
                        });
                        if let Some(valid) = &cache.valid_members {
                            for (id, n) in valid {
                                if *n > i32::MAX as u32
                                    || data.lists.get(id).is_some_and(|list| *n > list.members)
                                {
                                    return Err("invalid filtered privacy member count".into());
                                }
                            }
                        }
                        use whatsapp_api::model::status_privacy::composer::{Composer, Guard};
                        if cache.saved_guard.is_some() && cache.save_modes.is_none() {
                            return Err("saved_guard requires save_modes".into());
                        }
                        if (cache.fresh.is_some() && cache.reuse.is_none())
                            || (cache.saved_fresh.is_some() && cache.saved_reuse.is_none())
                        {
                            return Err("fresh lookups require a corresponding reuse probe".into());
                        }
                        if (cache.posting_time.is_some() && cache.reuse.is_none())
                            || (cache.saved_posting_time.is_some() && cache.saved_reuse.is_none())
                        {
                            return Err("posting time requires a corresponding reuse probe".into());
                        }
                        if (cache.legacy_return.is_some() && cache.reuse.is_none())
                            || (cache.saved_legacy_return.is_some() && cache.saved_reuse.is_none())
                        {
                            return Err("legacy return requires a corresponding reuse probe".into());
                        }
                        if (cache.early.is_some() && cache.reuse.is_none())
                            || (cache.saved_early.is_some() && cache.saved_reuse.is_none())
                        {
                            return Err(
                                "early validation requires a corresponding reuse probe".into()
                            );
                        }
                        if cache.saved_reuse.is_some() && cache.save_modes.is_none() {
                            return Err("saved_reuse requires save_modes".into());
                        }
                        if cache.saved_composer.is_some() && cache.save_modes.is_none() {
                            return Err("saved_composer requires save_modes".into());
                        }
                        let readback = |values: &Preferences,
                                        composer: Option<&Composer>,
                                        guard: Option<&Guard>,
                                        reuse: Option<AudienceProbe>,
                                        fresh: Option<Vec<Option<AudienceLookup>>>,
                                        early: Option<Early>,
                                        (legacy_return, timing): (
                            Option<LegacyReturn>,
                            Option<PostingTime>,
                        )|
                         -> Result<_, String> {
                            let modes = values.modes(&flags);
                            let counts = RefreshCounts {
                                included: cache.counts.included,
                                excluded: cache.counts.excluded,
                                fallback_mode: values.previous_my_contacts_status_distribution,
                            };
                            let labels = counts
                                .labels(&flags, &modes, data.state.suffix, lookup, quantity)
                                .map_err(|key| {
                                    format!("cannot bind cached resource {key:#010x}")
                                })?;
                            let steps = [
                                SelectionStep::Load {
                                    status_distribution: values.status_distribution,
                                    counts: None,
                                },
                                SelectionStep::Refresh {
                                    modes: modes.clone(),
                                    selected: cache.selected.clone(),
                                },
                            ];
                            let history = selection_history(
                                &flags,
                                privacy_lists,
                                data.extra_latched,
                                &steps,
                            );
                            let checks = values.audience_checks(
                                &flags,
                                cache.counts.included,
                                cache.selected.len(),
                                first_valid_members,
                            );
                            let mut projected = serde_json::json!({
                                "modes":modes,
                                "usage_order":values.usage_order(),
                                "loading":history[0],
                                "refreshed":history[1],
                                "labels":labels,
                                "audience_checks":checks
                            });
                            if let Some(input) = composer {
                                projected["composer"] =
                                    serde_json::json!(input.dispatch(checks.legacy_snapshot)?);
                            }
                            if let Some(input) = reuse {
                                let validate = || {
                                    input.posting(
                                        &flags,
                                        checks.legacy_snapshot,
                                        guard,
                                        early,
                                        fresh.as_deref(),
                                    )
                                };
                                let post = if let Some(clock) = timing {
                                    let entry = guard
                                        .ok_or("posting time requires guard")?
                                        .preview(&flags, checks.legacy_snapshot)?;
                                    let (post, budgets) = clock.project(
                                        entry,
                                        checks.legacy_snapshot,
                                        legacy_return,
                                        &modes,
                                        cache.counts.included,
                                        validate,
                                    )?;
                                    projected["budgets"] = serde_json::json!(budgets);
                                    post
                                } else {
                                    let mut post = validate()?;
                                    if let Some(result) = legacy_return {
                                        post.finish_legacy(result, &modes, cache.counts.included)?;
                                    }
                                    post
                                };
                                if let serde_json::Value::Object(fields) = serde_json::json!(post) {
                                    for (name, value) in fields {
                                        projected[name] = value;
                                    }
                                }
                            } else if let Some(input) = guard {
                                projected["guard"] = serde_json::json!(
                                    input.preview(&flags, checks.legacy_snapshot)?
                                );
                            }
                            Ok(projected)
                        };
                        let mut preview = readback(
                            &values,
                            cache.composer.as_ref(),
                            cache.guard.as_ref(),
                            cache.reuse,
                            cache.fresh,
                            cache.early,
                            (cache.legacy_return, cache.posting_time),
                        )?;
                        if let Some(requested) = cache.save_modes {
                            let saved = values.preview_save(&flags, &requested);
                            let restored = readback(
                                &saved,
                                cache.saved_composer.as_ref(),
                                cache.saved_guard.as_ref(),
                                cache.saved_reuse,
                                cache.saved_fresh,
                                cache.saved_early,
                                (cache.saved_legacy_return, cache.saved_posting_time),
                            )?;
                            preview["save"] =
                                serde_json::json!({"values":saved,"restored":restored});
                        }
                        if let Some(mode) = cache.record_mode {
                            let changed = values.record_mode(mode);
                            preview["record"] =
                                serde_json::json!({"changed":changed,"values":values});
                        }
                        if let Some(entries) = cache.posting_history {
                            preview["posting_history"] = serde_json::json!(
                                whatsapp_api::model::status_privacy::composer::history::project(
                                    entries, &flags
                                )?
                            );
                        }
                        if let Some(events) = cache.coordinator {
                            let mut state =
                                whatsapp_api::model::status_privacy::coordinator::State::default();
                            let steps = events
                                .into_iter()
                                .map(|event| state.apply(event, &flags))
                                .collect::<Result<Vec<_>, _>>()?;
                            preview["coordinator"] = serde_json::json!(steps);
                        }
                        output["privacy_rows"]["cache"] = preview;
                    }
                    for (index, step) in data.steps.iter().enumerate() {
                        use whatsapp_api::model::status_privacy::{
                            Flag, SelectionStep, load_labels,
                        };
                        if let SelectionStep::Load {
                            status_distribution,
                            counts,
                        } = step
                        {
                            if counts.is_some() && flags.contains(&Flag::Single) {
                                return Err("load counts require a three-row layout".into());
                            }
                            let loading = load_labels(
                                &flags,
                                *status_distribution,
                                counts.as_ref(),
                                data.state.suffix,
                                lookup,
                                quantity,
                            )
                            .map_err(|key| format!("cannot bind loading resource {key:#010x}"))?;
                            output["privacy_rows"]["history"][index]["loading"] =
                                serde_json::json!(loading);
                        }
                    }
                    for (index, counts) in &data.refresh_counts {
                        use whatsapp_api::model::status_privacy::SelectionStep;
                        let Some(SelectionStep::Refresh { modes, .. }) = data.steps.get(*index)
                        else {
                            return Err(
                                "refresh_counts requires a refresh step at the given index".into(),
                            );
                        };
                        let labels = counts
                            .labels(&flags, modes, data.state.suffix, lookup, quantity)
                            .map_err(|key| format!("cannot bind refresh resource {key:#010x}"))?;
                        output["privacy_rows"]["history"][*index]["labels"] =
                            serde_json::json!(labels);
                    }
                    let mut bindings = Vec::new();
                    for id in &handles {
                        let binding = if let Some(id) = id {
                            let list = data.lists.get(id).ok_or("missing privacy list handle")?;
                            Some(list.bind(&data.state, &flags, lookup, quantity).map_err(
                                |key| format!("cannot bind privacy resource {key:#010x}"),
                            )?)
                        } else {
                            None
                        };
                        bindings.push(binding);
                    }
                    output["privacy_rows"]["bindings"] = serde_json::json!(bindings);
                }
                if !privacy_lists.is_empty() {
                    output["privacy_rows"]["handles"] = serde_json::json!(handles);
                }
            }
            let preview = branch
                .preview(lookup)
                .ok_or("missing status privacy title")?;
            let file = defaults
                .layout_path(preview.layout, night, window)
                .ok_or("missing options layout")?;
            Some((preview, layout_xml(&file)?, file, window))
        } else {
            None
        };
        let facts = if activity_themes
            || privacy.is_some()
            || selector_theme.is_some_and(|s| s == "app" || s.starts_with("activity:"))
        {
            let mut manifest = Vec::new();
            zip.by_name("AndroidManifest.xml")
                .map_err(|e| e.to_string())?
                .take(8_388_609)
                .read_to_end(&mut manifest)
                .map_err(|e| e.to_string())?;
            if manifest.len() > 8_388_608 {
                return Err("manifest exceeds 8 MiB".into());
            }
            Some(crate::axml::parse_manifest(&manifest)?)
        } else {
            None
        };
        if let Some((preview, layout, file, window)) = privacy {
            let f = facts.as_ref().ok_or("missing manifest")?;
            let activity = f
                .activity_themes
                .lookup(
                    whatsapp_api::model::status_privacy::ACTIVITY,
                    f.application_theme,
                )
                .ok_or("missing privacy activity")?;
            let mut overlays = Vec::new();
            for scope in &layout.scopes {
                let base = defaults
                    .theme(activity.id, night, window)
                    .ok_or("missing activity style")?;
                let applied = layout
                    .apply(scope.start, base, &defaults, night, window)
                    .ok_or("missing radio style")?;
                overlays.push(serde_json::json!({"node":scope.start,"style":applied.styles[0].id}));
            }
            output["status_privacy"] = serde_json::json!({"preview":preview,"activity":activity,"file":file,"overlays":overlays});
        }
        if activity_themes {
            let f = facts.as_ref().ok_or("missing manifest")?;
            let entries = f
                .activity_themes
                .inventory(f.application_theme)
                .ok_or("invalid activity themes")?;
            let mut chains = std::collections::BTreeMap::new();
            for item in &entries {
                if item.framework || chains.contains_key(&item.id) {
                    continue;
                }
                if chains.len() >= 512 {
                    return Err("too many activity styles".into());
                }
                let theme = defaults
                    .theme(item.id, night, screen_dp.ok_or("missing screen")?)
                    .ok_or_else(|| format!("invalid activity style {:#010x}", item.id))?;
                let mut chain = serde_json::json!({"styles":theme.styles,"attribute_count":theme.attributes.len()});
                if layout_themes {
                    let mut bindings = std::collections::BTreeMap::new();
                    for &key in &scope_keys {
                        if let Some((1, id)) = theme.resolve(key)
                            && id >> 16 == 0x7f15
                        {
                            bindings.insert(key, id);
                        }
                    }
                    chain["layout_styles"] = serde_json::json!(bindings);
                }
                chains.insert(item.id, chain);
            }
            output["activity_themes"] = serde_json::json!({"entries":entries,"chains":chains});
        }
        if display_values {
            if display_records {
                let records = defaults
                    .display_records(night, screen_dp)
                    .ok_or("invalid display resource records")?;
                if let Some(states) = selector_states {
                    let theme = if let Some(request) = selector_theme {
                        let id = if request == "app" {
                            facts
                                .as_ref()
                                .and_then(|f| f.application_theme)
                                .ok_or("missing application theme")?
                        } else if let Some(name) = request.strip_prefix("activity:") {
                            let f = facts.as_ref().ok_or("missing manifest")?;
                            let selected = f
                                .activity_themes
                                .lookup(name, f.application_theme)
                                .ok_or("unknown activity or theme")?;
                            output["selector_activity"] = serde_json::json!(&selected);
                            selected.id
                        } else {
                            u32::from_str_radix(request.strip_prefix("0x").unwrap_or(request), 16)
                                .map_err(|_| "invalid style ID")?
                        };
                        if id >> 16 == 0x0103 && request.starts_with("activity:") {
                            if view.is_some() {
                                return Err("framework base theme unavailable".into());
                            }
                            output["selector_theme"] = serde_json::Value::Null;
                            None
                        } else {
                            let theme = defaults
                                .theme(id, night, screen_dp.ok_or("missing screen")?)
                                .ok_or("invalid application style chain")?;
                            let theme = if let Some((layout, node)) = &view {
                                layout
                                    .apply(
                                        *node,
                                        theme,
                                        &defaults,
                                        night,
                                        screen_dp.ok_or("missing screen")?,
                                    )
                                    .ok_or("invalid node or unresolved view theme")?
                            } else {
                                theme
                            };
                            output["selector_theme"] = serde_json::json!(&theme);
                            Some(theme)
                        }
                    } else {
                        None
                    };
                    let mut active = Vec::new();
                    if states != "none" {
                        for raw in states.split(',') {
                            let id = u32::from_str_radix(raw.strip_prefix("0x").unwrap_or(raw), 16)
                                .map_err(|_| "invalid selector state ID")?;
                            if id == 0 || active.len() >= 64 {
                                return Err("expected up to 64 nonzero selector state IDs".into());
                            }
                            active.push(id);
                        }
                    }
                    let mut selectors = std::collections::BTreeMap::new();
                    for record in &records {
                        if record.kind != 3
                            || record.path[0].id >> 16 != 0x7f06
                            || selectors.contains_key(&record.data)
                        {
                            continue;
                        }
                        if selectors.len() >= 512 {
                            return Err("too many color selectors".into());
                        }
                        let path = defaults
                            .selector_path(record.data)
                            .ok_or("invalid color selector path")?;
                        let mut xml = Vec::new();
                        zip.by_name(&path)
                            .map_err(|e| e.to_string())?
                            .take(65537)
                            .read_to_end(&mut xml)
                            .map_err(|e| e.to_string())?;
                        let selector = Selector::parse(&xml)
                            .ok_or_else(|| format!("invalid color selector {path}"))?;
                        let index = selector.select(&active);
                        let argb = index.and_then(|i| {
                            selector.argb(i, &defaults, night, screen_dp, |key| {
                                theme.as_ref()?.resolve(key)
                            })
                        });
                        selectors.insert(record.data,serde_json::json!({"file":path,"items":selector.items,"selected":index,"argb":argb}));
                    }
                    output["color_selectors"] =
                        serde_json::json!({"active":active,"by_pool_index":selectors});
                }
                output["display_records"] = serde_json::json!(records);
            }
            if let Some(window) = screen_dp {
                output["screen_dp"] = serde_json::json!(window);
            }
            output["display_values"] = serde_json::json!(
                defaults
                    .display_values_for_screen(night, screen_dp)
                    .ok_or("invalid display resource tables")?
            );
        }
        let fallback = defaults.resolve(None, id, category);
        if let Some((tag, parts)) = locale.zip(parts) {
            if selected.is_some() && !matched {
                return Err(format!("missing selected pack for {tag}"));
            }
            if arrays {
                if list_locale.is_some() && list_pack.is_none() {
                    return Err(format!("missing array pack for {tag}"));
                }
                let local = list_locale.as_ref().zip(list_pack.as_deref());
                let inventory = defaults
                    .array_inventory()
                    .ok_or("invalid array inventory")?;
                let selected = (0x7f03_0000..=0x7f03_0038)
                    .map(|key| {
                        defaults
                            .array_for_screen(key, parts, night, local, screen_dp)
                            .ok_or_else(|| format!("invalid array {key:#010x}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                output["arrays"] = serde_json::json!({"inventory":inventory,"selected":selected});
            }
            if let Some(path) = call_wave {
                use whatsapp_api::model::call_orientation::{order::Input, publish::wave_tile};
                if list_locale.is_some() && list_pack.is_none() {
                    return Err(format!("missing wave pack for {tag}"));
                }
                let mut data = Vec::new();
                std::fs::File::open(path)
                    .map_err(|e| e.to_string())?
                    .take(1048577)
                    .read_to_end(&mut data)
                    .map_err(|e| e.to_string())?;
                if data.len() > 1048576 {
                    return Err("wave JSON exceeds 1 MiB".into());
                }
                let inputs: Vec<Input> =
                    serde_json::from_slice(&data).map_err(|_| "invalid wave order array")?;
                if inputs.len() > 1024 {
                    return Err("wave preview exceeds 1024 inputs".into());
                }
                let items = inputs
                    .into_iter()
                    .map(|input| {
                        wave_tile(input, |key| {
                            list_locale
                                .as_ref()
                                .zip(list_pack.as_ref())
                                .and_then(|(s, p)| s.get(p, key))
                                .or_else(|| {
                                    defaults.configured(parts, night, key, None).map(|c| c.text)
                                })
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                output["call_wave"] = serde_json::json!(items);
            }
            if channel_intro {
                if list_locale.is_some() && list_pack.is_none() {
                    return Err(format!("missing introduction pack for {tag}"));
                }
                let sheet = whatsapp_api::model::channel_status::Intro::resolve(|key| {
                    list_locale
                        .as_ref()
                        .zip(list_pack.as_ref())
                        .and_then(|(s, p)| s.get(p, key))
                        .or_else(|| defaults.configured(parts, night, key, None).map(|c| c.text))
                })
                .map_err(|key| format!("missing introduction resource {key:#010x}"))?;
                output["channel_intro"] = serde_json::json!({"content":&sheet});
                output["channel_intro"]["on_primary"] = serde_json::json!(sheet.activate());
            }
            let compiled = defaults.configured(parts, night, id, category);
            let source = match (&translated, &compiled) {
                (Some(_), _) => "pack",
                (_, Some(c)) if c.qualifier == "default" => "default",
                (_, Some(_)) => "compiled",
                _ => "missing",
            };
            let template = translated
                .as_deref()
                .or_else(|| compiled.as_ref().map(|c| c.text.as_str()));
            output["selection"] = serde_json::json!({"locale":tag,"night":night,"asset":selected.as_ref().map(Translations::asset),"source":source,
            "qualifier":compiled.as_ref().filter(|_|translated.is_none()).map(|c|&c.qualifier),"text":template});
            if let Some(path) = format_json {
                let result = formatted(template.ok_or("no selected template")?, path, || {
                    if category.is_some() {
                        defaults.quantity(id, english_form(count?))
                    } else {
                        defaults.get(id)
                    }
                })?;
                output["selection"]["rendered"] = result.text.into();
                output["selection"]["used_english_fallback"] = result.used_english.into();
            }
        }
        if let Some((n, q)) = count.zip(category) {
            match n {
                Number::Integer(i) => output["count"] = i.into(),
                Number::Decimal(s) => output["decimal"] = s.into(),
            }
            output["category"] = slot(q).into();
        }
        if let Some(form) = form {
            output["category"] = form.into();
        }
        if category.is_none() && fallback.is_some() {
            let raw = defaults.styled(id).ok_or("invalid default string spans")?;
            output["default_spans"] = serde_json::json!(raw.spans);
        }
        if let Some(index) = styled_pool {
            let raw = defaults
                .styled_pool(index)
                .ok_or("invalid styled pool entry")?;
            output["styled_pool"] =
                serde_json::json!({"index":index,"text":raw.text,"spans":raw.spans});
        }
        output["default_text"] = fallback.into();
    }
    println!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_retry_form() {
        assert!(matches!(english_form(Number::Integer(1)), Quantity::One));
        assert!(matches!(english_form(Number::Integer(21)), Quantity::Other));
        assert!(matches!(
            english_form(Number::Decimal("1.0")),
            Quantity::Other
        ));
    }
    #[test]
    fn locale_selection() {
        assert_eq!(selection("en-US").unwrap(), ("en", "US", ""));
        assert_eq!(selection("zh-Hans-CN").unwrap(), ("zh", "CN", "Hans"));
        for bad in ["en-", "EN", "es-es", "zh-hans", "en--GB", "en-US-x"] {
            assert!(selection(bad).is_err());
        }
    }
}
