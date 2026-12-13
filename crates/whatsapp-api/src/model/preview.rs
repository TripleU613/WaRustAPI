//! Android 2.26.43.72 last-visible queries after a main-store deletion.

/// A row from this chat's available_message_view, in supplied cursor order.
#[derive(Clone, Copy, Default)]
pub struct PreviewRow {
    /// message._id
    pub id: i64,
    /// message.sort_id
    pub sort: i64,
    /// message_type
    pub kind: i32,
    /// expire_timestamp in the same units as the query clock.
    pub expiry: Option<i64>,
    /// keep_in_chat = 1
    pub kept: bool,
    /// Matching message_system action 226 exists.
    pub system_226: bool,
    /// message.view_mode
    pub mode: Option<i32>,
    /// Fallback row loads successfully and passes 0cF.A06 if needed and DE7.A0m.
    pub fallback_eligible: bool,
}

/// Inputs to the two independent Android queries, already scoped to one chat.
#[derive(Clone, Copy)]
pub struct PreviewQuery<'a> {
    /// Available rows. Equal sort IDs preserve supplied order.
    pub rows: &'a [PreviewRow],
    /// Android query clock.
    pub now: i64,
    /// 0x9.A03(chat) selects the extended exclusions.
    pub extended: bool,
    /// 1dJ.A04() enables the mode-nine primary preview fallback.
    pub mode_nine_fallback: bool,
}

/// Android row and sort pointer. Empty queries return 1 and Long.MIN_VALUE respectively.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PreviewPointer {
    /// Last visible message row ID.
    pub id: i64,
    /// Independently queried last visible sort ID.
    pub sort: i64,
}

impl std::fmt::Debug for PreviewPointer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewPointer([redacted])")
    }
}
impl std::fmt::Debug for PreviewRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewRow([redacted])")
    }
}
impl std::fmt::Debug for PreviewQuery<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewQuery([redacted])")
    }
}

impl PreviewQuery<'_> {
    /// Replacement pointers for 0i4.A0a and A0B(), respectively. Apply only
    /// to slots previously pointing at the deleted message.
    pub fn after_delete(&self, deleted: i64) -> [PreviewPointer; 2] {
        // 0hW.A07/A05, 0hX.A0A/A08 all sort descending and limit to one.
        let visible = |r: &&PreviewRow| {
            r.id != deleted && r.kind != 128 && (r.kept || r.expiry.is_none_or(|t| t >= self.now))
        };
        let excluded = |r: &PreviewRow| matches!(r.kind, 87 | 88 | 100 | 102 | 138 | 142);
        let mut latest = None::<&PreviewRow>;
        let mut sort = i64::MIN;
        for row in self.rows.iter().filter(visible) {
            if self.extended && (excluded(row) || row.system_226) {
                continue;
            }
            // Base 0hX.A08 omits the action predicate present in 0hW.A05.
            sort = sort.max(row.sort);
            if !row.system_226 && latest.is_none_or(|prev| row.sort > prev.sort) {
                latest = Some(row);
            }
        }
        let normal = PreviewPointer {
            id: latest.map_or(1, |r| r.id),
            sort,
        };
        let mut result = [normal; 2];
        // 0wZ.A0Y 014e..01bc and A08. The first pointer alone can split.
        if self.mode_nine_fallback && normal.id != 1 && latest.is_some_and(|r| r.mode == Some(9)) {
            // A01 applies SQL LIMIT 100 before checking loaded messages.
            let mut choices: Vec<_> = self
                .rows
                .iter()
                .filter(visible)
                .filter(|r| !excluded(r) && !r.system_226 && r.mode != Some(9))
                .collect();
            choices.sort_by_key(|r| std::cmp::Reverse(r.sort));
            if let Some(row) = choices.into_iter().take(100).find(|r| r.fallback_eligible) {
                result[0] = PreviewPointer {
                    id: row.id,
                    sort: row.sort,
                };
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: i64) -> PreviewRow {
        PreviewRow {
            id,
            sort: id,
            ..Default::default()
        }
    }
    fn query(rows: &[PreviewRow]) -> PreviewQuery<'_> {
        PreviewQuery {
            rows,
            now: 100,
            extended: false,
            mode_nine_fallback: false,
        }
    }
    #[test]
    fn independent_queries_check_expiry_keeps_and_type_exclusions() {
        let rows = [
            row(10),
            PreviewRow {
                kind: 128,
                ..row(9)
            },
            PreviewRow {
                expiry: Some(99),
                ..row(8)
            },
            PreviewRow {
                system_226: true,
                ..row(7)
            },
            PreviewRow { kind: 87, ..row(6) },
            PreviewRow {
                kept: true,
                expiry: Some(90),
                ..row(5)
            },
            PreviewRow {
                expiry: Some(100),
                ..row(4)
            },
        ];
        let mut q = query(&rows);
        assert_eq!(q.after_delete(10), [PreviewPointer { id: 6, sort: 7 }; 2]);
        q.extended = true;
        assert_eq!(q.after_delete(10), [PreviewPointer { id: 5, sort: 5 }; 2]);
        assert_eq!(query(&rows[5..]).after_delete(5)[0].id, 4);
        assert_eq!(
            query(&[]).after_delete(10),
            [PreviewPointer {
                id: 1,
                sort: i64::MIN
            }; 2]
        );
    }
    #[test]
    fn special_primary_fallback_filters_after_sql_limit() {
        let mut rows: Vec<_> = (2..104).map(row).collect();
        rows[101].mode = Some(9);
        rows[0].fallback_eligible = true;
        let run = |rows: &[PreviewRow]| {
            PreviewQuery {
                mode_nine_fallback: true,
                ..query(rows)
            }
            .after_delete(104)
        };
        assert_eq!(run(&rows)[0].id, 103);
        rows[1].fallback_eligible = true;
        assert_eq!(
            run(&rows),
            [
                PreviewPointer { id: 3, sort: 3 },
                PreviewPointer { id: 103, sort: 103 }
            ]
        );
    }
}
