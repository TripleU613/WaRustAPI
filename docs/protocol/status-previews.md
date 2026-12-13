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

**Inferred and tested offline.** Rust checks the entire candidate without
searching substrings. It handles the pattern's label lengths, suffix and
international ranges, port digit count, optional user information and
percent-encoded tokens. The question mark can start a query or occur in
user information. The wire text remains private and inert.

The [53 fixtures](../../crates/whatsapp-api/fixtures/status-link-vectors.txt)
use 1 for match and 0 for rejection. To reproduce, take the string at 0034
in [27N](apk/2.26.43.72-status-previews/patterns.txt), undo the disassembler's
doubled backslashes and braced Unicode escapes, and compile it with
OpenJDK 27 Pattern.compile. For each line after its two-character prefix,
use Matcher.matches and require an HTTP or HTTPS scheme as above.
Separate Rust tests cover UTF-16 length and user information token limits.

**Unknown.** Full equivalence to Android ICU and substring boundary adjustments, remote thumbnail resolution, Android UI
rendering and live results. This change adds no status writer.
