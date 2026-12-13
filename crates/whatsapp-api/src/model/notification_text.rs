//! Shared Android notification text operations.

// Android 2.26.43.72 CMU.A01 0008..003e measures Java UTF-16 units.
// Match subSequence even when the high surrogate is the last retained unit.
pub(super) fn limit(input: impl IntoIterator<Item = u16>) -> (Vec<u16>, bool, bool) {
    let mut units: Vec<_> = input.into_iter().take(1025).collect();
    let shortened = units.len() > 1024;
    let split = shortened
        && matches!(units[1019], 0xd800..=0xdbff)
        && matches!(units[1020], 0xdc00..=0xdfff);
    if shortened {
        units.truncate(1020);
        units.push(0x2026);
    }
    (units, shortened, split)
}
