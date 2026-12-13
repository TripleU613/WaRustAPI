//! Numeric, offline call ranking preview.
use std::io::Read;
use whatsapp_api::{
    Error,
    model::call_log::ranking::{CachedCalls, RankingCall, StatusCallCache, StatusCallCounts},
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    start: i64,
    today: i64,
    users: Vec<i64>,
    calls: Vec<RankingCall>,
    #[serde(default)]
    cache: Vec<(i64, CachedCalls)>,
}

pub fn run(json: bool, build_cache: bool) -> Result<(), Error> {
    const MAX: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("status_call_counts", "input exceeds 8 MiB"));
    }
    let input: Input = serde_json::from_slice(&bytes).map_err(|_| {
        Error::invalid(
            "status_call_counts",
            "expected numeric status call input on stdin",
        )
    })?;
    let counts = if build_cache {
        if !input.cache.is_empty() {
            return Err(Error::invalid(
                "status_call_counts",
                "omit cache entries with --build-cache",
            ));
        }
        StatusCallCache::default().build(&input.calls, &input.users, input.start, input.today)
    } else {
        StatusCallCounts::ranked(
            &input.calls,
            &input.users,
            input.start,
            input.today,
            &input.cache,
        )
    };
    if json {
        let users: Vec<_> = input.users.iter().map(|id| counts.users.get(id)).collect();
        println!(
            "{}",
            serde_json::json!({"total":counts.total,"users":users})
        );
    } else {
        println!(
            "{} audio, {} video, {} requested users with counts",
            counts.total.audio,
            counts.total.video,
            counts.users.len()
        );
    }
    Ok(())
}
