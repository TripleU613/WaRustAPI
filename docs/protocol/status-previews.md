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

The [105 fixtures](../../crates/whatsapp-api/fixtures/status-link-vectors.txt)
use 1 for match and 0 for rejection. To reproduce, take the string at 0034
in [27N](apk/2.26.43.72-status-previews/patterns.txt), undo the disassembler's
doubled backslashes and braced Unicode escapes, and compile it with
ICU4C 78.3 RegexPattern::compile with flags zero. For each line after its two-character prefix,
use RegexMatcher::find and require a match at zero ending at the full length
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
The reader and writer share the [greedy prefix matcher](#unicode-word-boundaries).
The reader requires exact equality after the window adjustment.

**Verified offline.** OpenJDK 27 and Rust agreed on 6650 generated
combinations of user information, host labels, suffixes and tails.
The retained vectors include 22 ambiguous cases. Decoder tests separately
check supplementary characters, slash extension, body containment and
layout survival. **Unknown** Android ICU equivalence outside these cases.

## Unicode character classes

**Confirmed, Android 2.26.43.72 static.** [27N.A01](apk/2.26.43.72-status-previews/patterns.txt)
at initializer offset 0034 uses `\d{1,5}` for a port and
`xn--[\w\-]{0,58}\w` for one suffix alternative. The pattern uses
inline case-insensitive matching for the scheme.
[1af.A01](apk/2.26.43.72-status-previews/scheme.txt) 0012..002a
also checks the scheme with regionMatches ignoring case, then checks
the literal delimiter.

**Observed offline, ICU4C 78.3.** Compiling the retained pattern with
flags zero accepted `https://a.xn--例`, which the earlier OpenJDK 27
default regex rejected. The same ICU run accepted decimal digits from
multiple scripts in one port, combining marks and join controls in the
word class, and long s at the end of HTTPS. Java regionMatches also
accepted long s. Superscript two did not match the decimal class.
The fixture expectations use ICU for all 105 cases.

**Inferred Rust mapping.** ICU4X compiled properties classify decimal
digits, alphabetic characters, marks and connector punctuation. The
word class also includes U+200C and U+200D. Count characters for these
quantifiers and UTF-16 units for the outer search. Keep the separate
ASCII restrictions on percent escapes and user information. These
rules apply only to inert preview metadata.

**Verified offline.** The Rust matcher agreed with ICU4C on 9674 generated
cases including ambiguous query prefixes and Unicode hosts, ports and
tails. The ASCII slash-extension fixture reaches 4097 characters, so the
OpenAPI upper bound also admits that length. **Unknown** ICU version and
regex behavior on a particular Android installation.

## Invite category

**Confirmed, Android 2.26.43.72.** [Di6.dynamicMethod](apk/2.26.43.72-status-previews/extended.txt)
0112, 013e and 01bc distinguish inviteLinkGroupType (26) from
inviteLinkGroupTypeV2 (29, presence bit 21). [FWj.CR9](apk/2.26.43.72-status-previews/reader.txt)
00b2..00ea checks the candidate and its containment in the body. Failure
at 04cc..04d6 clears v11. On success 0188..01c6 tests mask 0x200000,
decodes the V2 value and looks up the inverse of FWj.A06. An unset bit
takes 04b4..04ba and leaves v11 null. At 0260..0270 only a non-null v11
writes 9Kb.A00. The legacy field is never consulted in this branch.

[EBD initialization](apk/2.26.43.72-status-invite/enum.txt),
[forNumber](apk/2.26.43.72-status-invite/decode.txt) and
[FWj initialization](apk/2.26.43.72-status-previews/type-map.txt)
0016..005c give the mapping below. FWj.CR9 substitutes A01 for a null
enum. [2LA.A03](apk/2.26.43.72-status-invite/inverse.txt) returns zero
when the inverse map has no entry.

| Wire integer | EBD | Local code | Rust JSON |
|---|---|---|---|
| 0 or unknown reaching the reader | A01 DEFAULT | 0 | Default |
| 1 | A03 PARENT | 1 | Parent |
| 2 | A04 SUB | 2 | Sub |
| 3 | A02 DEFAULT_SUB | 3 | DefaultSub |

**Inferred Rust mapping.** StatusLink.invite_group_type stores the
sender's category independently of PreviewKind. Missing values stay
absent in JSON, including older journal rows. Direct Rust literals
need invite_group_type set to None when unavailable. The category
does not trigger any lookup or membership action.

**Verified offline.** Literal status broadcasts cover all four values,
an unknown integer, conflicting legacy data, absence, serialization,
debug redaction and a body mismatch retaining the compact layout.
**Unknown** whether Android protobuf parsing preserves an unknown
integer's presence bit before FWj.CR9, and live display behavior.

## Remote image metadata

**Confirmed, Android 2.26.43.72.** [Di6.dynamicMethod](apk/2.26.43.72-status-previews/extended.txt)
00b4..010a and 01bc describe fields 19 through 25. Field 33 carries
[DgQ](apk/2.26.43.72-status-preview-images/favicon.txt), whose fields 1
through 7 have the same order. Both contain a direct path, plaintext
hash, encrypted hash, media key, timestamp, height and width.

[FWj.CR9](apk/2.26.43.72-status-previews/reader.txt) 02cc..038a checks
for a present nonempty path and a present hash. The hash presence bit
is sufficient to reach construction. The other five fields are optional.
The timestamp is multiplied by 1000 as a Java long. The dimensions are
stored as ints. At 0390..045e the reader repeats these checks on the
nested favicon. It attaches the [thumbnail](apk/2.26.43.72-status-preview-images/set-thumbnail.txt)
under 9Lq with flag 0x20 and the [wrapped favicon](apk/2.26.43.72-status-preview-images/icon.txt)
under [9Lp with flag 0x80](apk/2.26.43.72-status-preview-images/set-icon.txt).
Both branches follow the layout read even after the link rejection branch.

**Inferred Rust mapping.** StatusPreview.remote_thumbnail and favicon
are independent optional StatusPreviewImage values. They expose signed
dimensions, millisecond timestamp and presence flags for the encrypted
hash and media key. Opaque fields are borrowed during parsing. No path,
hash or key enters the projected metadata. No remote image is fetched.
A repeated or malformed image field drops that descriptor. Older JSON
omits these fields. Rust struct literals need both set to None when absent.

**Verified offline.** A synthetic broadcast exercises both images after
body mismatch, absent versus zero dimensions, signed overflow, empty
hash presence, independent failure, duplicate fields, legacy JSON and
spoiler exclusion. **Unknown** native duplicate handling, remote retrieval
and actual rendering. Presence alone does not authenticate image bytes.

## Offline preview writer

**Confirmed, Android 2.26.43.72.** In the [FWj.AEV trace](apk/2.26.43.72-status-preview-writer/writer.txt)
001c–0066, body text comes from 9Kb.A07 and matched text comes from
[1ae.A05](apk/2.26.43.72-status-preview-writer/match.txt) 0000–0022.
It selects the first eligible result of A03(true, true, false, true).
The last flag differs from the reader. In [1af.A00](apk/2.26.43.72-status-boundaries/adjust.txt)
0000–0066 and 00e2–01fa, check the preceding @, paired delimiters and
trailing punctuation. The writer trims trailing period, comma, exclamation
and question marks and unmatched closing parentheses.

**Confirmed.** FWj.AEV 0066–00be skips empty titles and descriptions.
00be–00e0 and 0260–0282 select defaults before invoking
[DW5.A01](apk/2.26.43.72-status-preview-writer/invite.txt) and
[DW5.A02](apk/2.26.43.72-status-preview-writer/kind.txt).
Thus Di6.29 and Di6.10 retain explicit zero values. The profile mapping
uses [2L7.A19](apk/2.26.43.72-status-preview-writer/profile.txt) for 7.
0282–0316 writes both ARGB colors, font and optional inline JPEG.
0506–0562 skips zero or unmapped layout and wraps a mapped nonzero DYC.1
in DiW.130.

**Inferred implementation.** The Rust library function
`group_send::status_preview_payload` requires a complete style because
the writer reads all three values and the Aht constructor alone does
not establish editor defaults. It derives the link locally, checks a supplied
card against it and rejects redacted remote image descriptors. The 4096-byte
text and 65536-byte payload limits are local. Tests named
`status_preview_writer` check byte presence, layouts, receive projection
and link boundaries.

**Unknown.** Full Android ICU equivalence, editor defaults, remote uploads
and live acceptance remain open. The encoder does not select an audience,
fetch links or change the posting path.

## Unicode word boundaries

**Confirmed, Android 2.26.43.72 static.** The [27N.A01 pattern](apk/2.26.43.72-status-previews/patterns.txt)
begins with a word boundary, start of input or immediate underscore.
Its end lookahead accepts a nonword character, end of input or underscore.
[1ae.A03](apk/2.26.43.72-status-previews/extract.txt) uses a search,
so a shorter eligible match can win even when a longer interpretation exists.

**Observed offline, ICU4C 78.3.** With the retained expression compiled
with flags zero, a combining acute after a space allowed the scheme to start.
The same mark after a letter prevented a match. A zero-width space after
a letter also prevented a match. A spacing vowel sign U+093E after a space
prevented it. These cases distinguish the boundary check from a simple
classification of the last character.

**Inferred Rust mapping.** Skip Grapheme_Extend and Format while looking
back for a word boundary. Check the underscore branch on the immediate
character. The shared matcher consumes bounded user information first,
keeps the latest eligible host suffix and then consumes port and path.
This avoids retrying the whole URL at every punctuation mark.

**Verified offline.** Compared first raw match start and end in UTF-16
units, including missing matches, against ICU RegexMatcher.find on 540
combinations of 15 prefixes, three scheme forms and 12 tails plus 20,000
generated authority and path cases. All agreed. The retained
`status_preview_first_match_icu_boundaries` test also exercises selection
of a subsequent link, nested parentheses and repeated malformed schemes.
**Unknown.** The comparison does not establish device ICU version parity
or cover the subsequent Android punctuation adjustment.

## Private image encoding

**Confirmed, Android 2.26.43.72 static.** [FWj.AEV](apk/2.26.43.72-status-preview-writer/writer.txt)
0128–0162 and 037e–03a4 check for a nonempty 2Go.A06 path and nonnull
2Go.A0A hash. The thumbnail branch writes Di6 fields 19–25 directly.
The favicon branch writes DgQ fields 1–7 and attaches it to Di6.33
at 04a6–04d2. Missing inputs skip that image. See the
[reader field evidence](#remote-image-metadata) for the tag order.

At 0182, 01d2, 03c4 and 0414 the hash helper
[DBg.A08](apk/2.26.43.72-status-preview-bytes/hash.txt) decodes Base64
before copying bytes. At 01aa and 03ec the key helper
[DBe.A0B](apk/2.26.43.72-status-preview-bytes/key.txt) copies the raw
array. Both use zero from [1Xl.A1X](apk/2.26.43.72-suggestion-cache/false-value.txt)
via FWj.AEV 0008. Encrypted hash and key have independent null checks.
0142 sets the divisor to 1000. At 01f2–0260 and 0434–04a6 positive
timestamps are divided before assignment, so 999 ms writes an explicit
zero. Heights and widths are independently written only when positive.

**Inferred Rust mapping.** The library function
`status_preview_with_uploads` takes decoded, borrowed 32-byte values.
That width and the 65536-byte envelope limit are local constraints.
The caller supplies original upload inputs separately from a preview
without journal image projections. Encoding writes directly into a sized
buffer. Debug hides the inputs and output. Dropping the returned wrapper
wipes its buffer. Callers retain responsibility for their own copies.

**Verified offline.** The upload round-trip regression checks the literal
path, hash and key fields, independent image presence, timestamp truncation,
layout survival, projection redaction and rejection of oversized output.
**Unknown.** Upload selection, service acceptance and handset rendering
remain unverified. This function performs no network operation.
