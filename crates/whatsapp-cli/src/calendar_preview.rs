//! Local calendar diagnostics without event text in output.
use std::io::Read;
use whatsapp_api::{
    Error,
    model::calendar::{CalendarPreview, CalendarResult},
};

pub fn run(json: bool) -> Result<(), Error> {
    let mut bytes = Vec::new();
    const MAX: u64 = 8 * 1024 * 1024;
    std::io::stdin()
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("calendar_preview", "input exceeds 8 MiB"));
    }
    let input: CalendarPreview = serde_json::from_slice(&bytes).map_err(|_| {
        Error::invalid(
            "calendar_preview",
            "expected calendar preview JSON on stdin",
        )
    })?;
    let result = input.evaluate();
    if json {
        serde_json::to_writer(std::io::stdout().lock(), &result).map_err(std::io::Error::other)?;
        println!();
    } else {
        match result {
            CalendarResult::EventSummary {
                resource_id,
                kept_utf16,
                shortened,
                split_surrogate,
            } => println!(
                "Calendar summary {} ({kept_utf16} UTF-16 units, shortened {shortened}, split surrogate {split_surrogate})",
                resource_id.unwrap_or("name")
            ),
            CalendarResult::StartFire {
                display: Some(display),
                ..
            }
            | CalendarResult::Reminder {
                display: Some(display),
                ..
            } => println!("Calendar notification {display:?}"),
            CalendarResult::StartFire { decision, .. } => {
                println!("Calendar start notification {decision:?}")
            }
            CalendarResult::StartChange {
                cancel_previous,
                decision,
            } => println!("Cancel previous start {cancel_previous}, next {decision:?}"),
            CalendarResult::ReminderChange {
                cancel_previous,
                decision,
            } => println!("Cancel previous {cancel_previous}, next {decision:?}"),
            CalendarResult::Reminder { decision, .. } => println!("Calendar reminder {decision:?}"),
            CalendarResult::EventText {
                failed_check: Some(code),
            } => println!("Calendar text check {code} failed"),
            CalendarResult::EventText { failed_check: None } => {
                println!("Calendar text checks passed")
            }
            CalendarResult::Invitation {
                original,
                displayed: Some(status),
            } => println!("Original {original:?}, displayed {status:?}"),
            CalendarResult::Invitation {
                displayed: None, ..
            } => println!("Invitation feature disabled"),
        }
    }
    Ok(())
}
