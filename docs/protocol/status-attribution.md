# Status attribution

Android 2.26.43.72. [Descriptor evidence](apk-analysis.md#oneof-cases)
and [reader excerpts](apk/2.26.43.72-status-attribution/reader.txt).

**Confirmed.** DiB.dynamicMethod fields 57, 64, 65 and 66 carry the
legacy attribution type, source medium, attribution list and group flag.
F2g.A05 at 282e..28fa and 2954..29a4 reads these independently. EBc
defines the legacy values. EBn.forNumber delegates to [DBi.A0C](apk/2.26.43.72-status-attribution/source-map.txt).
Unknown source numbers fall back to image. The private projection keeps
the declared category even when the internal Android representation
collapses distinctions.

**Confirmed.** [LU6.forNumber](apk/2.26.43.72-status-attribution/status-attribution-lu6-fornumber.txt)
maps wire 12 to username at ordinal 11. Wire 11 is unassigned.
[M1U.A00](apk/2.26.43.72-status-attribution/status-attribution-m1u-a00.txt)
switches on ordinals, skips unknowns and status mentions, and uses the
expected default instance for absent or mismatched oneof cases. Its list
limit is conditional. Math.min sets initial capacity and the gated branch
also caps iteration at 16 before filtering.

| Wire type | LDY case | Data reader |
|---|---|---|
| 1 reshare | 3 LDN | LfO.A00 and LDX metadata |
| 2 external share | 4 LDW | LfM.A00 |
| 3 music | 5 LDf | M1U.A00 at 0172 |
| 5 group | 6 LDI | M1U.A00 at 00f4 |
| 6 RL | 7 LDJ | LfN.A00 |
| 7 AI created | 8 LDH | LfL.A00 |
| 8, 9, 10, 12 | none | Layouts, newsletter, close sharing, username |

**Offline implementation.** Rust selects the bounded receive branch,
reads at most 16 list positions and skips malformed entries. Each credit
retains source codes as wire integers. The external share URLs remain
inert and no credit establishes identity or triggers a lookup. The LDY
outer action URL is unused in the traced switch. The optional attribution
record is redacted in Debug and omitted when empty. Tests cover the ten
credit variants, competing oneof cases, malformed records, ordinary chat
exclusion and JSON replay.

**Unknown.** Runtime gate state, exact display of source codes, duration
units, outgoing construction and live rendering remain unverified.
