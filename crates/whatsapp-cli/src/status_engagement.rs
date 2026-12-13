//! Offline status ranking inputs.
use std::io::Read;
use whatsapp_api::{
    Error,
    model::status_ranking::{DailyRow, RefreshInput, engagement},
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    day: i64,
    week: i64,
    thirty_days: i64,
    users: Vec<i64>,
    rows: Vec<DailyRow>,
}

fn read<T: serde::de::DeserializeOwned>() -> Result<T, Error> {
    const MAX: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("status_engagement", "input exceeds 8 MiB"));
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        Error::invalid(
            "status_engagement",
            "expected numeric status engagement input on stdin",
        )
    })
}

pub fn refresh(json: bool) -> Result<(), Error> {
    let results = read::<RefreshInput>()?.preview()?;
    if json {
        serde_json::to_writer(std::io::stdout().lock(), &results).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions need refresh",
            results.iter().filter(|r| r.refresh).count(),
            results.len()
        );
    }
    Ok(())
}

pub fn run(json: bool) -> Result<(), Error> {
    let input: Input = read()?;
    let groups = engagement(&input.rows, input.day, input.week, input.thirty_days)?;
    let users: Vec<_> = input.users.iter().map(|id| groups.get(id)).collect();
    if json {
        serde_json::to_writer(std::io::stdout().lock(), &users).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions have engagement rows",
            users.iter().flatten().count(),
            users.len()
        );
    }
    Ok(())
}

pub fn cache(json: bool) -> Result<(), Error> {
    use whatsapp_api::model::status_ranking::cache::CacheInput;
    let writes = read::<CacheInput>()?.writes()?;
    if json {
        let hex: Vec<_> = writes.into_iter().map(|v| v.map(hex::encode)).collect();
        serde_json::to_writer(std::io::stdout().lock(), &hex).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions have cache writes",
            writes.iter().flatten().count(),
            writes.len()
        );
    }
    Ok(())
}
