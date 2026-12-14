//! Inspect compressed string metadata without running APK code.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use whatsapp_api::model::voice_segments::duration::{
    Quantity,
    translations::archive::{audit, inspect, unpack},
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

pub fn run(path: &Path, id: &str, audit_streams: bool, decode_text: bool) -> Result<(), String> {
    let id =
        u32::from_str_radix(id.strip_prefix("0x").unwrap_or(id), 16).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut streams = Vec::new();
    for i in 0..zip.len() {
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
        let mut pack = None;
        if audit_streams || decode_text {
            let checks =
                audit(&bytes, xz).ok_or_else(|| format!("stream audit failed for {name}"))?;
            if decode_text && checks[0].method == 1 {
                pack = Some(
                    unpack(&bytes, xz)
                        .ok_or_else(|| format!("pack verification failed for {name}"))?,
                );
            }
            for (index, c) in checks.into_iter().enumerate() {
                let blocks=c.blocks.map(|pair|pair.map(|b|serde_json::json!({"offset":b.offset,"bytes":b.bytes,"profile":b.profile})));
                streams.push(serde_json::json!({"asset":name,"index":index,"method":c.method,"bytes":c.size,"expected_xxh64":format!("{:016x}",c.checksum),"verified":c.verified,"blocks":blocks}));
            }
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
                let category = (id < 0x7f12_0000).then_some(Quantity::Other);
                let text = pack.as_ref().and_then(|p| r.lookup(p, id, category));
                if pack.is_some() && r.length.or(r.forms[0]).is_some() && text.is_none() {
                    return Err(format!("invalid translation in {name}"));
                }
                row["text"] = text.into();
            }
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Err("no translation archives".into());
    }
    let mut output = serde_json::json!({"resource":format!("{id:#010x}"),"rows":rows});
    if audit_streams {
        output["streams"] = streams.into();
    }
    println!("{output}");
    Ok(())
}
