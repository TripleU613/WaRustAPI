# Text status link previews

**Confirmed, Android 2.26.43.72.** [DiW.dynamicMethod](apk/2.26.43.72-quoted-status/DiW-dynamicMethod-sq.txt)
assigns bit index 106 to field 130. [FWj.CR9](apk/2.26.43.72-status-previews/reader.txt)
reads extended text (6) and independently checks bitField3 mask 0x400
at 027c. DYC.dynamicMethod field 1 selects EBF values 0 Auto, 1 Compact,
2 Full, 3 Immersive. The reader uses Auto for unrecognized enum values
that reach its switch. A missing style skips 9Kb.A0a. On a new record
9Kb.A0a may omit an explicit zero. Rust preserves explicit wire presence.

**Confirmed.** Di6.dynamicMethod gives matched text 2, description 5,
title 6, preview type 10 and JPEG thumbnail 16. At 00b2..00ea, 1ae.A09
requires one exact match and 0Cf.A0z checks containment in the body.
1ae.A03 searches up to 4096 UTF-16 units with 27N.A01. The failure path
04cc..04d6 clears the strings and type before the layout read. StringUtils.A0F
limits both display strings to 65536 code points. EBp.forNumber recognizes
0, 1, 4, 5, 6 and 7. Rust exposes those wire categories before the FWj
inverse map. DBg.A1T checks inline bytes. [Methods and enums](apk/2.26.43.72-status-previews/).

**Inferred and tested offline.** Accept a single field 130 only alongside
extended text in the status broadcast or a [marked group status](status-context.md#group-status-context). A missing or rejected link leaves
the body and any layout intact. Rust uses the candidate rules below. No URL is fetched or vouched for. Inline images
use the existing bounded signature filter. The status_preview tests cover
literal wire tags, layout presence and fallback, invalid routes and mixed
roots, text mismatch, Unicode limits and private debug output.

## Candidate matching

**Confirmed, Android 2.26.43.72.** 1ae.A09 passes true, true, false,
false to [1ae.A03](apk/2.26.43.72-status-previews/extract.txt). The second
flag selects 27N.A01 and enables the scheme list lookup at 00a0. Although that
pattern includes a www alternative, [1af.A01](apk/2.26.43.72-status-previews/scheme.txt)
requires a case-insensitive entry in 27N.A03 followed by the scheme delimiter.
The only entries are HTTP and HTTPS. The last flag is false, so at 0062
[1af.A00](apk/2.26.43.72-status-previews/bounds.txt) returns the adjusted
pair before the optional punctuation trimming loop. A09 then requires
exact equality to the supplied candidate. FWj.CR9 checks the body separately.

**Inferred and tested offline.** Rust checks exact candidate equality after applying the
[first-match bounds](#first-match-bounds). It handles the pattern's label lengths, suffix and
international ranges, port digit count, optional user information and
percent-encoded tokens. The question mark can start a query or occur in
user information. The wire text remains private and inert.

The [75 fixtures](../../crates/whatsapp-api/fixtures/status-link-vectors.txt)
use 1 for match and 0 for rejection. To reproduce, take the string at 0034
in [27N](apk/2.26.43.72-status-previews/patterns.txt), undo the disassembler's
doubled backslashes and braced Unicode escapes, and compile it with
OpenJDK 27 Pattern.compile. For each line after its two-character prefix,
use Matcher.find and require a match at zero ending at the full length
with an HTTP or HTTPS scheme as above. All fixture lines fit in the search window.
Separate Rust tests cover UTF-16 length and user information token limits.

**Unknown.** Full equivalence to Android ICU and substring boundary adjustments, remote thumbnail resolution, Android UI
rendering and live results. This change adds no status writer.

## First-match bounds

**Confirmed, Android 2.26.43.72.** [1ae.A03](apk/2.26.43.72-status-previews/extract.txt)
001c..003a truncates the regex input to 4096 UTF-16 units. At 0056
it passes the original string to [1af.A00](apk/2.26.43.72-status-previews/bounds.txt),
which extends the end by one if the following character is a slash.
[Ict.A00](apk/2.26.43.72-status-boundaries/adjust.txt) checks the outer
and inner boundary pairs. [Ict initialization](apk/2.26.43.72-status-boundaries/initial.txt),
[Icu construction](apk/2.26.43.72-status-boundaries/pairs.txt) and
[Icu.A00](apk/2.26.43.72-status-boundaries/is-pair.txt) pair parentheses,
braces, brackets and matching markup characters. No pair starts with
the first letter of an HTTP scheme or the zero sentinel at the start.
Thus a full-string candidate cannot lose punctuation through this step.
A03 00d0..00dc returns on the first accepted match with the flags from
[1ae.A09](apk/2.26.43.72-status-previews/matcher.txt). A09 compares it
with the entire supplied value.

**Inferred Rust mapping.** A 4097-unit candidate can only pass if the
last unit is a slash and the preceding window matches. An ambiguous
query such as `https://x.com?u@a.com,` first matches through the second
host because the optional user information is greedy. The comma prevents
exact equality. With `a.com1` instead, the digit prevents the suffix
boundary and the query interpretation can consume the full string.
The bounded prefix check only runs when valid user information containing
a question mark precedes a failed full host match.

**Verified offline.** OpenJDK 27 and Rust agreed on 6650 generated
combinations of user information, host labels, suffixes and tails.
The retained vectors include 22 ambiguous cases. Decoder tests separately
check supplementary characters, slash extension, body containment and
layout survival. **Unknown** Android ICU equivalence outside these cases.
