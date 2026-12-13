//! Android 2.26.43.72 last-visible queries after deletion or hiding.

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
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PreviewPointer {
    /// Last visible message row ID.
    pub id: i64,
    /// Independently queried last visible sort ID.
    pub sort: i64,
}

/// Six chat columns written together by Android 2.26.43.72 0at.A0b.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatPreview {
    /// display_message_row_id and display_message_sort_id.
    pub display: PreviewPointer,
    /// last_message_row_id and last_message_sort_id.
    pub last: PreviewPointer,
    /// last_sticker_annotation_sort_id.
    pub last_sticker_annotation_sort_id: i64,
    /// sort_timestamp.
    pub sort_timestamp: i64,
}

impl std::fmt::Debug for ChatPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatPreview([redacted])")
    }
}

impl ChatPreview {
    /// Apply the Hidden updates from acknowledge_with_preview to the prior
    /// chat snapshot. Supply the loaded message timestamp and view mode, or
    /// None for a failed load. Returns the full write, or None for no match.
    pub fn hidden_write(
        mut self,
        updates: [Option<PreviewPointer>; 2],
        load: impl FnOnce(i64) -> Option<(i64, Option<i32>)>,
    ) -> Option<Self> {
        let [display, last] = updates;
        // Ecv.A00 00d0..00ee loads the shared replacement once, except sentinel 1.
        let pointer = display.or(last)?;
        let loaded = if pointer.id == 1 {
            None
        } else {
            load(pointer.id)
        };
        // 0at.A0Z 0010..003e, 0i4.A0e. The timestamp precedes both slot guards.
        if let Some((timestamp, _)) = loaded {
            self.sort_timestamp = timestamp;
        }
        if let Some(row) = display {
            self.display = row;
        }
        if let Some(row) = last {
            self.last = row;
            // 0at.A0Z 0052..0098 clamps only for the second slot, outside mode 9.
            if !matches!(loaded, Some((_, Some(9)))) {
                let limit = if row.id == 1 { i64::MIN } else { row.sort };
                self.last_sticker_annotation_sort_id =
                    self.last_sticker_annotation_sort_id.min(limit);
            }
        }
        Some(self)
    }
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
    fn eligible(&self, r: &PreviewRow, removed: i64, extended: bool) -> bool {
        r.id != removed
            && r.kind != 128
            && (r.kept || r.expiry.is_none_or(|t| t >= self.now))
            && !(extended && matches!(r.kind, 87 | 88 | 100 | 102 | 138 | 142))
    }

    /// Both matching slots use this pair. Persisted modes override snapshot modes.
    pub fn after_hide(
        &self,
        hidden: i64,
        modes: &std::collections::BTreeMap<i64, Option<i32>>,
    ) -> PreviewPointer {
        // 0hW.A06 and 0hX.A09 exclude action 226 and view mode 100 in both variants.
        self.rows
            .iter()
            .filter(|r| {
                self.eligible(r, hidden, self.extended)
                    && !r.system_226
                    && modes.get(&r.id).copied().unwrap_or(r.mode) != Some(100)
            })
            .min_by_key(|r| std::cmp::Reverse(r.sort))
            .map_or(
                PreviewPointer {
                    id: 1,
                    sort: i64::MIN,
                },
                |r| PreviewPointer {
                    id: r.id,
                    sort: r.sort,
                },
            )
    }

    /// Replacement pointers for 0i4.A0a and A0B(), respectively. Apply only
    /// to slots previously pointing at the deleted message.
    pub fn after_delete(&self, deleted: i64) -> [PreviewPointer; 2] {
        // 0hW.A07/A05, 0hX.A0A/A08 all sort descending and limit to one.
        let mut latest = None::<&PreviewRow>;
        let mut sort = i64::MIN;
        for row in self
            .rows
            .iter()
            .filter(|r| self.eligible(r, deleted, self.extended))
        {
            if self.extended && row.system_226 {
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
                .filter(|r| self.eligible(r, deleted, true))
                .filter(|r| !r.system_226 && r.mode != Some(9))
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

#[test]
fn hidden_preview_filters_both_queries() {
    let row = |id| PreviewRow {
        id,
        sort: id,
        ..Default::default()
    };
    let rows = [
        row(12),
        PreviewRow {
            kind: 128,
            ..row(11)
        },
        PreviewRow {
            system_226: true,
            ..row(10)
        },
        PreviewRow {
            mode: Some(100),
            ..row(9)
        },
        PreviewRow {
            expiry: Some(4),
            ..row(8)
        },
        PreviewRow {
            kind: 87,
            expiry: Some(5),
            mode: Some(9),
            ..row(7)
        },
        PreviewRow {
            kept: true,
            expiry: Some(1),
            ..row(6)
        },
        PreviewRow { sort: 6, ..row(5) },
    ];
    let mut q = PreviewQuery {
        rows: &rows,
        now: 5,
        extended: false,
        mode_nine_fallback: true,
    };
    let modes = Default::default();
    assert_eq!(q.after_hide(12, &modes), PreviewPointer { id: 7, sort: 7 });
    q.extended = true;
    assert_eq!(q.after_hide(12, &modes), PreviewPointer { id: 6, sort: 6 });
    q.rows = &rows[..6];
    assert_eq!(
        q.after_hide(12, &modes),
        PreviewPointer {
            id: 1,
            sort: i64::MIN
        }
    );
}

#[test]
fn chat_hidden_write_tracks_load_and_slot_guards() {
    let display = PreviewPointer { id: 42, sort: 101 };
    let last = PreviewPointer { id: 41, sort: 100 };
    let old = ChatPreview {
        display,
        last,
        last_sticker_annotation_sort_id: 90,
        sort_timestamp: 12345,
    };
    let row = PreviewPointer { id: 33, sort: 80 };
    assert_eq!(old.hidden_write([None, None], |_| panic!()), None);
    assert_eq!(
        old.hidden_write([Some(row), None], |id| {
            assert_eq!(id, 33);
            Some((222, None))
        }),
        Some(ChatPreview {
            display: row,
            sort_timestamp: 222,
            ..old
        })
    );
    assert_eq!(
        old.hidden_write([None, Some(row)], |_| None),
        Some(ChatPreview {
            last: row,
            last_sticker_annotation_sort_id: 80,
            ..old
        })
    );
    assert_eq!(
        old.hidden_write([None, Some(row)], |_| Some((222, Some(9)))),
        Some(ChatPreview {
            last: row,
            sort_timestamp: 222,
            ..old
        })
    );
    let higher = PreviewPointer { id: 55, sort: 105 };
    assert_eq!(
        old.hidden_write([None, Some(higher)], |_| Some((333, None))),
        Some(ChatPreview {
            last: higher,
            sort_timestamp: 333,
            ..old
        })
    );
    let empty = PreviewPointer { id: 1, sort: 77 };
    assert_eq!(
        old.hidden_write([Some(empty); 2], |_| panic!()),
        Some(ChatPreview {
            display: empty,
            last: empty,
            last_sticker_annotation_sort_id: i64::MIN,
            ..old
        })
    );
    assert_eq!(format!("{old:?}"), "ChatPreview([redacted])");
}
