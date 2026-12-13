//! Offline status ranking inputs.
use std::io::Read;
use whatsapp_api::{
    Error,
    model::status_ranking::{DailyRow, engagement},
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

pub fn run(json: bool) -> Result<(), Error> {
    const MAX: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("status_engagement", "input exceeds 8 MiB"));
    }
    let input: Input = serde_json::from_slice(&bytes).map_err(|_| {
        Error::invalid(
            "status_engagement",
            "expected numeric status engagement input on stdin",
        )
    })?;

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
