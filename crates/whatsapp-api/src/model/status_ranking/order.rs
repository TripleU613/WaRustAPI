//! Android 2.26.43.72 I4h.CV0 resolved status presentation order.
use serde::Deserialize;

/// Inputs resolved from one HeD instance in the original list.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderKey {
    /// HeD.A0C.getType(). ICA checks types 11 and 7 before scores.
    pub jid_type: i32,
    /// Signed value returned by HeD.A08().
    pub secondary: i64,
}

/// Return original indices in presentation order. Scores are the resolved
/// I9M.A00 values for each position, including any cached or adjusted values.
/// A missing score comes after all scored ordinary rows.
pub fn presentation_order(rows: &[(OrderKey, Option<f64>)]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..rows.len()).collect();
    indices.sort_by(|&i, &j| {
        let (a, x) = rows[i];
        let (b, y) = rows[j];
        // ICA.compare 0012–0046 gives 11 precedence over 7. Android
        // does not give a consistent comparison for two of the same
        // special type. Treat them as ties to keep the sort total.
        let tier = |k: OrderKey| match k.jid_type {
            11 => 2,
            7 => 1,
            _ => 0,
        };
        tier(a).cmp(&tier(b)).then_with(|| {
            if tier(a) != 0 {
                return std::cmp::Ordering::Equal;
            }
            // I9M.compareTo uses Double.compare, including signed zero
            // and canonical NaN. ICA 0046–00b6 uses A08 for equal scores.
            let canonical = |v: f64| if v.is_nan() { f64::NAN } else { v };
            match (x, y) {
                (Some(x), Some(y)) => canonical(x).total_cmp(&canonical(y)),
                _ => x.is_some().cmp(&y.is_some()),
            }
            .then_with(|| a.secondary.cmp(&b.secondary))
        })
    });
    // I4h.CV0 081e–082c followed by NBe.get and 07X.A0U. Reverse
    // after the stable sort so equal positions are reversed too.
    indices.reverse();
    indices
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn special_rows_precede_score_then_secondary_and_reverse_ties() {
        let row = |jid_type, secondary, score| {
            (
                OrderKey {
                    jid_type,
                    secondary,
                },
                score,
            )
        };
        let rows = [
            row(0, 10, None),
            row(7, 0, None),
            row(0, 1, Some(-0.0)),
            row(0, 0, Some(0.0)),
            row(0, 1, Some(1.0)),
            row(0, 1, Some(1.0)),
            row(0, 2, Some(1.0)),
            row(11, 0, None),
            row(0, 2, None),
            row(0, 0, Some(-4.0)),
        ];
        assert_eq!(presentation_order(&rows), [7, 1, 6, 5, 4, 3, 2, 9, 0, 8]);
    }
}
