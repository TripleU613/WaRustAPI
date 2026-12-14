# Received sticker pack manifests

**Confirmed in Android 2.26.43.72.** [Retained readers](apk/2.26.43.72-sticker-packs/).
DiW field 86 carries Di2. FPu.CR7 at 0020 checks setting 0x2630 and
returns a placeholder with code 0x2714 when disabled. Di2.dynamicMethod
at 0146 assigns ID, name, publisher and ordered Dg3 entries to fields 1–4.

FPu.CR7 at 00a2..015c and Exc.A00 require 32 bytes for a supplied key
and each supplied archive digest. The ordinary branch requires the key
and plaintext digest. The alternative branch depends on F2D.A06 and
18U.A0a. The key timestamp in field 13 is multiplied by 1000 as a
Java long. File length 5 is rejected if negative as a signed long.
Pack size 21 is a separate sender declaration.

FPu.CR7 at 01ee..0222 maps EAR values 0, 1 and 2 to first-party,
third-party and user-created origins. Unknown values fall back to
first-party. The raw code is preserved so that fallback carries no trust.
The thumbnail branch checks nonempty path 15 and presence of both
hashes 16 and 17 before copying dimensions 18 and 19.

Dg3.dynamicMethod at 0070 defines the six item fields. FgC.invoke at
0184..01d8 joins the emoji list using a comma and space. FPu.CR7 at
02ae..02da passes EIi.A00's configured limit to Ept.A00, which keeps
the first entries up to that limit. A nonpositive value means unlimited.

**Implemented offline.** Rust accepts the ordinary branch in a single
pack root with optional message context and a local 64 KiB envelope
bound. It keeps the full ordered list. Use `visible_stickers(limit)` for
the configured prefix and `emoji_label()` for Android display text.
Caption 10 is retained as wire metadata. Nested context 11 uses existing
quote and expiry checks. Keys, archive digests and paths stay out of
events. Sender file labels are inert. No media selector is issued.

**Unknown.** Live flag and limit values, alternate keyless contexts,
delivery and handset rendering. Archive retrieval, pack installation and
sending are separate work.

### Local sticker archives

**Confirmed in Android 2.26.43.72.** [9IM constructor](apk/2.26.43.72-sticker-archive/preview9IMinit.txt)
converts setting 0x76c from KiB to bytes and multiplies by 65 for the pack.
[9IM.A00](apk/2.26.43.72-sticker-archive/preview9IMA00.txt) checks room for
another 8192 bytes before reads and counts accepted files. KbG.A08, 8t2.A19
and 0Cf.A0a select the final extension without case folding. PNG is checked
against the signature in 9iw's static initializer. A2b.A05 delegates WebP
through [9KC](apk/2.26.43.72-sticker-validation/preview9KCinit.txt) and
2L9.A1W to verifyWebpFile. WAS uses 9KD.A00 and ACs.A03.
[90t.A00](apk/2.26.43.72-sticker-archive/preview90tA00.txt) resolves the tray
and sticker filenames. [9eU.A00](apk/2.26.43.72-sticker-archive/preview9eUA00.txt)
requires existence and compares the canonical parent with the pack directory.

**Inferred mapping.** Enable the sticker-archives feature and pass authenticated
plaintext ZIP bytes, the KiB limit and a WebP/WAS validator to
`StickerPack::read_archive`. The result holds bytes in memory in manifest
order, sharing repeated references. No path is written. The strict reader rejects the
whole pack on an unresolved reference, failed validation or incomplete file.
Android can leave individual entries unavailable. Local limits include
256 ZIP records and 64 MiB each for input and accepted output. A PNG signature
alone does not establish that the image decodes.

**Unknown.** Runtime setting, native validator equivalence and handset behavior.
Retrieval and installation remain outside this reader.

### Partial sticker pack previews

**Confirmed in Android 2.26.43.72.** [90t.A00](apk/2.26.43.72-sticker-archive/preview90tA00.txt)
sets v19 to null at 0040. After a failed 9eU.A00 child check it clears
the sticker file at 016e, then appends the mapped sticker at 0278. Missing
filenames take the same path via 029a. A failed tray check branches to 02a2
and resumes at 0100 without assigning the tray path. Later stickers retain
their original positions.

**Inferred mapping.** Under `sticker-archives`, use `StickerPack::preview_archive`
for local display. Zip the original manifest entries with `PackArchive::sticker_slots()`
to keep labels and emoji associated with unavailable files. Missing or non-child
references yield `None`. Archive and media validation errors still stop the
reader. `read_archive` continues to require all named files.

**Unknown.** Handset rendering of unavailable slots and native decoder results.

### Sticker file metadata

**Confirmed in Android 2.26.43.72.** [90t.A00](apk/2.26.43.72-sticker-archive/preview90tA00.txt)
passes registers v18 through v46 to [AHF's constructor](apk/2.26.43.72-sticker-file-digest/previewAHFinit.txt).
The receiver becomes v1. The two 0x200 inputs become A02 and A05.
File length goes to A00 and the v21 digest to A0I. At 0288 a missing file
sets length to zero and digest to null. [MXA.A03](apk/2.26.43.72-sticker-file-info/previewMXAA03.txt)
gets SHA-256 from [Kls.A14](apk/2.26.43.72-sticker-file-digest/previewKlsA14.txt).
[MXA.A04](apk/2.26.43.72-sticker-file-digest/previewMXAA04.txt) calls
[MXA.A06](apk/2.26.43.72-sticker-digest-stream/previewMXAA06.txt) to hash the
file in 8192-byte reads to EOF, then encodes the digest with Android Base64
flag 2 (no wrapping, standard alphabet and padding).

**Inferred mapping.** Under `sticker-archives`, `PackArchive::sticker_info`
reports 512 by 512 as nominal dimensions. It does not measure image pixels.
Rust caches the digest on first access per file and returns no record for
an out-of-range index. An unavailable preview slot retains its record.

**Unknown.** The separate A0F value from [A2b.A03](apk/2.26.43.72-sticker-file-info/previewA2bA03.txt)
depends on the handler described below. Handset display remains unverified.

### Sticker content hashes

**Confirmed in Android 2.26.43.72.** [90t.A00](apk/2.26.43.72-sticker-archive/preview90tA00.txt)
passes A1K.A05 to [1wO.A00](apk/2.26.43.72-sticker-archive/preview1wOA00.txt).
The MIME type selects the handler for AHF.A0F independently of the archive
extension. [A2b.A03](apk/2.26.43.72-sticker-file-info/previewA2bA03.txt)
dispatches the two formats.

* [WebpUtils.A01](apk/2.26.43.72-sticker-content-hash/previewWebpUtilsA01.txt)
  skips eight bytes and delays digest updates by one four-byte block to
  recognize EXIF across boundaries. It returns SHA-256 in padded Base64.
  [A00](apk/2.26.43.72-sticker-handler-info/previewWebpUtilsA00.txt) searches
  the last 4096 Latin-1 bytes for the last quoted sound-sha256 key preceded by
  EXIF. It removes backslashes and limits the value to 64 characters.
  [9ey.A00](apk/2.26.43.72-sticker-content-hash/preview9eyA00.txt) hashes
  the decoded visual digest followed by decoded audio bytes. Decode failure
  retains the visual digest. [8t2.A1D](apk/2.26.43.72-sticker-hash-encoding/preview8t2A1D.txt)
  uses flag 2.
* [9Hy.A02](apk/2.26.43.72-sticker-was-source/preview9HyA02.txt) delegates
  to [9Hy.A03](apk/2.26.43.72-sticker-was-input/preview9HyA03.txt).
  [9IN.A02](apk/2.26.43.72-sticker-was-entries/preview9INA02.txt) sends
  animation/animation.json to the first stream and overrides to a separate
  stream. The first string becomes 9zN.A00. [ABT.A0A](apk/2.26.43.72-sticker-handler-info/previewABTA0A.txt)
  runs [ABT.A01](apk/2.26.43.72-sticker-content-hash/previewABTA01.txt)
  for metadata then userMetadata. It strips whitespace even inside strings
  and counts literal braces to remove the first matching object each time.
  2LD.A1X encodes UTF-8. MXA.A05 uses DBb.A0x and DBg.A0f for SHA-256 and
  unwrapped padded Base64.

**Inferred mapping.** Enable sticker-archives and call
`PackArchive::content_sha256_base64(index, was_limit_bytes)` on already
validated media. [9IN.A00](apk/2.26.43.72-sticker-was-budget/preview9INA00.txt)
reserves another 8192 bytes before each read. Rust requires the whole entry,
caps expanded animation text at 8 MiB and uses physical ZIP order for the
first 21 entries. An unsupported MIME type or unavailable input yields None.
The manifest supplies a string, so an empty string follows the unsupported
branch. Android's separate null MIME fallback is unreachable here.

**Unknown.** Runtime WAS budget, malformed input equivalence, unusual Unicode
whitespace, malformed ZIP headers, and handset
results. These digests do not establish media validity.

### WAS animation properties

**Confirmed in Android 2.26.43.72.** [9IN.A02](apk/2.26.43.72-sticker-was-entries/preview9INA02.txt)
checks the initial ZIP entry and up to 20 successors. [9Hy.A03](apk/2.26.43.72-sticker-was-input/preview9HyA03.txt)
decodes animation/animation.json and its .overridden_metadata sibling as UTF-8.
[0Cf.A0q](apk/2.26.43.72-sticker-animation-metadata/preview0CfA0q.txt)
and [0Fv.A01](apk/2.26.43.72-sticker-animation-text/preview0FvA01.txt)
test the override for blank text. Nonblank text passes through
[3q0.A1B](apk/2.26.43.72-sticker-animation-metadata/preview3q0A1B.txt)
as a JSONObject. The object becomes the sole customProps value in a new wrapper.
The JSONException handler returns null, so a rejected override can prevent
loading even though valid overrides are excluded from the content digest.

For absent or blank overrides, [9f1.A00](apk/2.26.43.72-sticker-animation-metadata/preview9f1A00.txt)
finds the first quoted customProps key followed by a colon and opening brace.
It counts literal braces until depth zero or end of text, then wraps the
[substring](apk/2.26.43.72-sticker-animation-text/preview2LBA11.txt) in braces.
This can include text inside strings. The output is not guaranteed valid JSON.

**Inferred mapping.** With sticker-archives enabled, call
`PackArchive::animation(index, was_limit_bytes)` on validated WAS media.
`PackAnimation` keeps animation_json, metadata and overridden separate. Reading
and hashing use the same loader. Both streams independently reserve an extra
8192 bytes and have a local 8 MiB expansion cap. Rust preserves the override
object spelling inside the wrapper and accepts strict JSON. Android serializes
a JSONObject. Local header offsets supply physical entry order.

**Unknown.** Exact compatibility for lenient JSON, malformed UTF-8, mismatched
ZIP ordering, cached Android entries, runtime limits and rendered output.

### Sticker display metadata

**Confirmed in Android 2.26.43.72.** FgC.invoke sends isLottie as the
second Boolean of [A1K](apk/2.26.43.72-sticker-property-inputs/previewA1Kinit.txt).
[90t.A00](apk/2.26.43.72-sticker-archive/preview90tA00.txt) carries A1K.A01
through v45 to AHF.A0T. [AHF.A06](apk/2.26.43.72-sticker-pack-properties/previewAHFA06.txt)
accepts that flag or application/was. AHF.A01 then directs
[8uD.A03](apk/2.26.43.72-sticker-pack-display/preview8uDA03.txt) to
[ABT.A09](apk/2.26.43.72-sticker-pack-properties/previewABTA09.txt)
for customProps or to native WebP metadata extraction. This selection is
independent of the MIME-only content hash path.

[A6o.A02](apk/2.26.43.72-sticker-pack-properties/previewA6oA02.txt) rejects
WebP metadata over 2048 bytes. 08u.A0E is UTF-8. [1sp.A08](apk/2.26.43.72-sticker-property-parser/preview1spA08.txt)
requires an object and [1UO.nextValue](apk/2.26.43.72-sticker-property-depth/preview1UOnextValue.txt)
counts nested arrays and objects up to depth four including the root.

[A6o.A01](apk/2.26.43.72-sticker-property-parser/previewA6oA01.txt)
reads both formats. Emoji arrays skip nulls and empty strings. The string
form drops the outer UTF-16 units and splits on commas, omitting blank
elements. A2v.A00 converts labels to code points. A6o.A00 delegates to
[StringUtils.A0D](apk/2.26.43.72-sticker-property-values/previewStringUtilsA0D.txt)
for UTF-16 prefixes. Pack strings and IDs allow 256 units, links 512,
avatar style 64 and accessibility text 255. A sound label over 64 units
is discarded. Integer flags use equality with one via 2L9.A1O.

**Inferred mapping.** With sticker-archives enabled, use
`PackArchive::sticker_metadata` with validated media and a supplied WebP
metadata extractor, or `StickerMetadata::from_webp_metadata` on extracted
bytes. File claims stay separate from manifest fields and convey no trust.
Rust uses a local 64 KiB WAS property wrapper limit, strict JSON, and a
replacement character for a split surrogate.

**Unknown.** Native WebP extraction, unusual JSON coercions, lenient
Android syntax and handset rendering have not been verified.

### Sticker metadata output

**Confirmed in Android 2.26.43.72.** [ABC.A02](apk/2.26.43.72-sticker-metadata-writer/previewABCA02.txt)
adds pack fields, accessibility text, links, emoji and integer claims to
a JSONObject in a fixed sequence. [ABC.A00](apk/2.26.43.72-sticker-metadata-strings/previewABCA00.txt)
omits empty accessibility text, avatar style and revision, origin ID and
sound label. The pack strings, links and avatar template can remain empty.
[ABC's constructor](apk/2.26.43.72-sticker-metadata-writer/previewABCinit.txt)
limits accessibility text to 255 UTF-16 units. [8uA.toString](apk/2.26.43.72-sticker-metadata-strings/preview8uAtoString.txt)
delegates to [A2v.A01](apk/2.26.43.72-sticker-emoji-output/previewA2vA01.txt),
which appends code points in order. True flags become integer ones. Nonzero
premium and maker-source values pass through even when [ABC.A01](apk/2.26.43.72-sticker-metadata-writer/previewABCA01.txt)
returns null for a maker source outside 1 through 6. 2L7.A1L calls toString,
then 2LD.A1X encodes UTF-8.

**Inferred mapping.** Under sticker-archives, `StickerMetadata::metadata_bytes`
uses [Android JSONStringer conventions](mex.md) including escaped slashes.
An empty emoji vector represents an absent array. The writer has no 2048-byte
reader limit. `recognized_maker_source` reports only the six known numbers.
These bytes contain private labels and are returned locally.

**Unknown.** Native WebP insertion and extraction, handset byte comparison,
and handling of split surrogate pairs. Rust replaces an unmatched UTF-16
unit with the replacement character.

### WAS metadata rewriting

**Confirmed in Android 2.26.43.72.** [ABT.A0B](apk/2.26.43.72-sticker-was-writer/previewABTA0B.txt)
can dispatch to the direct [AAL.A02](apk/2.26.43.72-sticker-was-writer/previewAALA02.txt)
writer. At 0070..0086 it parses a UTF-8 object. At 00ec..011a the entry
counter starts at one. An existing override or a counter of 20 exits the
copy loop. The writer therefore copies at most 19 preceding entries, then
appends animation/animation.json.overridden_metadata. [8t3.A1U](apk/2.26.43.72-sticker-was-output/preview8t3A1U.txt)
creates fresh entries by name. The copy loop checks 5,000,000 bytes per
entry. [AAL.A00](apk/2.26.43.72-sticker-was-writer/previewAALA00.txt)
checks 1 MiB for the override. Both check accumulated bytes around block reads.

**Inferred mapping.** With sticker-archives, `PackArchive::rewrite_animation_metadata`
returns a separate WAS file. `PackAnimationRewrite::omitted_entries` counts
excluded source entries except the old override. The original pack stays
unchanged. The reader and writer follow local header offsets because Android
uses ZipInputStream. Rust rejects over-budget files instead of truncating,
caps aggregate and output bytes at 64 MiB, reads the new animation back and
requires caller validation before returning bytes. A missing animation
after the copy cutoff fails the operation. ZIP timestamps and compression
details are not preserved.

**Unknown.** Handset results, runtime branch selection, alternate writers
and native validation equivalence. No outer pack installation or transmission.

### Refreshing sticker display properties

**Confirmed in Android 2.26.43.72.** [ABT.A08](apk/2.26.43.72-sticker-original-properties/previewABTA08.txt)
passes original animation text from 9zN.A00 through 9f1.A00 to find customProps.
[ABT.A09](apk/2.26.43.72-sticker-pack-properties/previewABTA09.txt) instead
reads the effective wrapper from 9zN.A01. Both parse the inner object with
A6o.A01. [8uD.A05](apk/2.26.43.72-sticker-property-refresh/preview8uDA05.txt)
uses A08 for WAS premium at 0056 and 018e. For WebP it reads ABC.A07
from display metadata. Only integer one sets AHF.A04. The received pack
mapper initializes this field to zero.

At 0000..0034 and 006e..009a, attached metadata fills empty accessibility
and emoji fields. At 0122..01ba, newly extracted metadata replaces the
accessibility field only with nonblank text and replaces emoji when the
array exists. [ABj.A00](apk/2.26.43.72-sticker-property-refresh/previewABjA00.txt)
joins emoji with one space via 2LD.A0g. Manifest labels use comma and space.
The refresh copies the avatar template and five flags for avatar, AI,
country, instant and social variants.

**Inferred mapping.** With sticker-archives enabled, use
`PackAnimation::original_metadata` and `effective_metadata` to compare the
two sources. `PackArchive::display_properties` applies one refresh to a
snapshot of each manifest label. Supply attached metadata for the same slot
or pass None to read it from the validated file. A missing file with no
attached data keeps the manifest labels. Premium is a local display flag.
No archive or account state changes.

**Unknown.** Handset presentation, Android cache timing, prior edits to an
existing sticker record and native WebP metadata extraction.

### Pack display refresh

**Confirmed in Android 2.26.43.72.** [ABM.A04](apk/2.26.43.72-sticker-list-loading/previewABMA04.txt)
loads a list for an existing pack, passes it through
[8uD.A06](apk/2.26.43.72-sticker-pack-refresh/preview8uDA06.txt), then
[ABK.A03](apk/2.26.43.72-sticker-list-loading/previewABKA03.txt) assigns
that list to the pack. [6og.A1Z](apk/2.26.43.72-sticker-pack-refresh/preview6ogA1Z.txt)
checks for an empty list. At 002a..0046 the loop skips entries with
attached metadata (AHF.A07) or no usable local path (AHF.A0E).
[8uD.A05](apk/2.26.43.72-sticker-property-refresh/preview8uDA05.txt)
stores a successfully parsed object at 0122. A failed read leaves the
slot eligible on a later pass. There is no removal or sorting in this loop.

**Inferred mapping.** With sticker-archives, create a view with
`PackArchive::display_batch()`, then call `refresh(was_limit_bytes, extract_webp)`.
The returned count includes newly attached metadata only. Iterate `entries()`
for each display and its optional file metadata in manifest order.
The Rust view starts from manifest labels and uses available archive bytes
as the local path equivalent. Repeated references retain separate state.
The view borrows its archive and dropping it discards the attached metadata.
Only an explicit refresh retries failed reads.

**Unknown.** Android database hydration, cache lifetime and actual rendering.

### Status sticker reaction grid

**Confirmed in Android 2.26.43.72.** StickerReactionRepository.[A01](apk/2.26.43.72-status-sticker-grid/previewReactionA01.txt) combines retained and incoming lists in that order via 07Z.A15, invokes [A00](apk/2.26.43.72-status-sticker-grid/previewReactionA00.txt), then takes the requested prefix via 07Z.A1L. A00 compares each candidate with retained records only. [A8N.equals](apk/2.26.43.72-status-sticker-equality/previewA8Nequals.txt) and [A8N.A00](apk/2.26.43.72-status-sticker-equality/previewA8NA00.txt) accept any corresponding nonblank exact match across AHF fields A0L, A0J, A0E, A0G, A0I, A0D and A0F. The array call at 007a compares emoji array identity. A discarded candidate cannot cause a later rejection through a different field.

**Confirmed in Android 2.26.43.72.** [A02](apk/2.26.43.72-status-sticker-grid/previewReactionA02.txt) at 0470–056c tries the preferred discovery pack (zero-based setting 0x51aa) when space remains. The metadata refresh touches a prefix, but selection receives the full list. If still short, each pack in order gets a trial against the retained prefix. The branch at 0564 jumps back to 04f8 when short, skipping the assignment at 0568. Thus short trials never accumulate. The first full trial fixes the result because later merges preserve the prefix. At 05d6–05fa, 8t2.A05 supplies 9TJ placeholders for missing cells.

**Inferred mapping.** ReactionGrid accepts already ordered local sources through append and discovery packs through discover. ReactionSticker represents shared emoji arrays by shared nonempty slices. slots yields empty cells as None.

**Unknown.** Runtime settings and handset presentation remain unverified. Earlier source loading and metadata refresh side effects are outside this selector.

### Local reaction pack sources

**Confirmed in Android 2.26.43.72.** [StickerReactionRepository.A02](apk/2.26.43.72-status-sticker-grid/previewReactionA02.txt) at 01ca–03bc bypasses both local lists when setting 0x52e7 is true. Otherwise 0x52e5 enables the first list (0gb.A0E). The second (0gb.A0G) runs if space remains. Each pass concatenates ABK.A0A lists in pack order via [07W.A0M](apk/2.26.43.72-status-sticker-sources/preview07WA0M.txt) and removes nulls via [07Z.A1D](apk/2.26.43.72-status-sticker-sources/preview07ZA1D.txt).

At 027c–02aa and 035c–038a [3q0.A1b](apk/2.26.43.72-status-sticker-sources/preview3q0A1b.txt) puts AHF.A0L first and AHF.A0J (empty when absent) second. [2LD.A1B](apk/2.26.43.72-status-sticker-sources/preview2LDA1B.txt) appends only when the new integer from Arrays.hashCode enters the set. Distinct strings such as Aa and BB can therefore collide. Each pass creates its own set. 07Z.A1L takes up to the full grid capacity before A01 matches the retained prefix. A rejected record still uses a source slot.

**Inferred mapping.** ReactionGrid::append_local_packs accepts borrowed pack lists. Skip the call for the bypass setting and omit the first list when disabled. Java hashes use UTF-16 units and wrapping 32-bit arithmetic. Discovery can follow on the same grid.

**Unknown.** The caller supplies settings and database order. Actual device selections and the database queries behind 0gb.A0E and A0G remain unverified.

### Installed reaction pack order

**Confirmed in Android 2.26.43.72.** [0gb.A0E](apk/2.26.43.72-sticker-installed/preview0gbA0E.txt) assigns order values before fetching third-party packs. [A3b.A01](apk/2.26.43.72-sticker-installed/previewA3bA01.txt) applies Java URLEncoder to the first pair member with [08u.A0C](apk/2.26.43.72-sticker-pack-fields/preview08uclinit.txt) (UTF-8 at 01da–01ee). [3q7.A0O](apk/2.26.43.72-sticker-positions/preview3q7A0O.txt) concatenates that result, a space and the unchanged second member. [Ak6.compare](apk/2.26.43.72-sticker-rank/previewAk6compare.txt) case 10 calls [Alx.invoke](apk/2.26.43.72-sticker-rank/previewAlxinvoke.txt) case 43, which subtracts the left rank from the right at 132c. Failed provider reads leave ranks in place.

**Confirmed in Android 2.26.43.72.** On a cache miss [0gb.A0G](apk/2.26.43.72-sticker-installed/preview0gbA0G.txt) loads installed first-party rows, skips duplicate ID hydration and assigns ABK.A00 by installed ID. [Ak5.compare](apk/2.26.43.72-sticker-installed/previewAk5compare.txt) puts ABK.A0T true first, then sorts by descending rank. [AEC.A05](apk/2.26.43.72-sticker-pack-fields/previewAECA05.txt) stores installed_is_avatar_pack in column register v25 at 0148–0154 and reads it into 9vQ.A0V at 03e2–03f2. [ABK construction](apk/2.26.43.72-sticker-pack-fields/previewABKinit.txt) copies this into A0T at 00f2. Both Collections.sort calls preserve ties.

**Confirmed in Android 2.26.43.72.** [ABM.A02](apk/2.26.43.72-sticker-installed/previewABMA02.txt) delegates to [9sb.A00](apk/2.26.43.72-sticker-positions/preview9sbA00.txt). Existing IDs retain pack_order. A missing ID gets MAX(pack_order) plus one. The fallback base 1000 at 00bc applies when the aggregate cursor has no readable row. A returned row goes through [1Xl.A02](apk/2.26.43.72-sticker-pack-fields/preview1XlA02.txt) and Cursor.getInt.

**Inferred mapping.** ReactionGrid::append_installed takes enabled rows in source order and a shared map of all ranks. An empty successful aggregate is modeled as zero. Unavailable provider contents are absent, duplicate unhydrated rows contribute no stickers and the second list is untouched if the first fills the grid. Rust orders signed ranks directly to keep comparison transitive if Android subtraction would overflow.

**Unknown.** Actual database values, cache hits, provider reads, storage failures, metadata hydration and handset presentation remain unverified. The caller owns persistence.

### Recent and starred reaction stickers

**Confirmed in Android 2.26.43.72.** [StickerReactionRepository.A02](apk/2.26.43.72-status-sticker-grid/previewReactionA02.txt) at 0078–016c takes recent stickers first. [8tK.A05](apk/2.26.43.72-sticker-starred-storage/preview8tKA05.txt) and [A06](apk/2.26.43.72-sticker-recents/preview8tKA06.txt) take the configured prefix in repository order. [8up.A0E(true)](apk/2.26.43.72-sticker-starred/preview8upA0E.txt) fills an absent AHF.A0I from 9w4.A02, attempts path and metadata resolution, then requires AHF.A07 before copying. [AHF.A00](apk/2.26.43.72-sticker-recents/previewAHFA00.txt) copies the metadata reference and omits A0J.

**Confirmed in Android 2.26.43.72.** [A2A.A00](apk/2.26.43.72-sticker-starred/previewA2AA00.txt) orders starred_stickers by descending timestamp and limits to the full grid size. Only then does the loop skip a null plaintext_hash (v22, v24 at 012c–0144). [9hY.A00](apk/2.26.43.72-sticker-starred-merge/preview9hYA00.txt) returns null if the resolved file is absent. Otherwise it creates a fresh record, sets the [absolute path](apk/2.26.43.72-sticker-history-copy/preview8t2A1S.txt), leaves A0J unset and loads metadata.

[9ev.A00](apk/2.26.43.72-sticker-starred/preview9evA00.txt) rechecks [file existence](apk/2.26.43.72-sticker-starred-merge/preview8t4A1a.txt). A02 passes stale hashes to [ABI.A04](apk/2.26.43.72-sticker-starred/previewABIA04.txt), which calls [A2A.A02](apk/2.26.43.72-sticker-starred-storage/previewA2AA02.txt) to remove by plaintext_hash. [2LC.A1A](apk/2.26.43.72-sticker-starred/preview2LCA1A.txt) and [07Z.A1M](apk/2.26.43.72-sticker-starred-merge/preview07ZA1M.txt) subtract stale records before A01 merges survivors after recents. The first capacity check follows cleanup.

**Inferred mapping.** ReactionGrid::from_history returns the grid and stale ReactionSticker.index values. Supply resolved recent metadata and paths, an absent starred file for a failed initial lookup, and still_present for the recheck. Call append_installed and discover on the returned grid. No local data is deleted.

**Unknown.** Equal timestamps have no SQL tie breaker. Rust preserves supplied order. Runtime limits, file recovery, database effects and handset presentation remain unverified.

### Status reaction cache

**Confirmed in Android 2.26.43.72.** StickerReactionRepository [static initialization](apk/2.26.43.72-sticker-cache/previewReactionclinit.txt) builds six 9TK loading entries. The [constructor](apk/2.26.43.72-sticker-cache/previewReactioninit.txt) assigns that list to A00. [A03](apk/2.26.43.72-sticker-cache/previewReactionA03.txt) presents A00 to a reachable observer, then schedules a six-slot refresh on the first entry outside 9TI. The scan still runs if the weak reference is gone. [Arh case 11](apk/2.26.43.72-sticker-cache-delivery/previewArhinvokeSuspend.txt) passes the count to [A02](apk/2.26.43.72-status-sticker-grid/previewReactionA02.txt), which wraps selected records in 9TI and pads with 9TJ failures. At 0600 it selects [Ari case 27](apk/2.26.43.72-sticker-cache-delivery/previewAriinvokeSuspend.txt). The callback at 1426 precedes the write to A00 at 142c. A cleared reference skips the callback and still reaches the write.

**Confirmed in Android 2.26.43.72.** [APD.A00](apk/2.26.43.72-sticker-cache/previewAPDA00.txt) requires setting 0x3ecd and either A0Y false or A0g true. It checks the direct grid before the mounted pager grid. [92L.A01](apk/2.26.43.72-sticker-cache-view/preview92LA01.txt) reads the previous cache. All failures give only EMOJI. Otherwise the [adapter order](apk/2.26.43.72-sticker-cache-pages/preview92Lclinit.txt) is EMOJI then RECENT_STICKERS per [9an](apk/2.26.43.72-sticker-cache-view/preview9anclinit.txt). A restored sticker page can therefore be absent during the completion callback and available at the next open.

[StatusReplyActivity.A5i](apk/2.26.43.72-sticker-cache-view/previewReplyA5i.txt) requires six entries and six children. Six errors with an adapter hide the grid and type controls and select emoji when a pager exists. Other results bind via [A4J.A01](apk/2.26.43.72-sticker-cache-layout/previewA4Jclinit.txt) at 0120–01c8. With 0x3ecd enabled individual errors hide their image, loading cells use drawable 0x7f080c78 and 9TI supplies the sticker.

**Inferred mapping.** ReactionCache::open reports refresh demand. The caller passes a completed ReactionGrid to complete. The cache retains stable caller indices and emits display operations synchronously. It rejects a grid with a capacity other than six at the Rust boundary. Use None for an expired observer.

**Unknown.** Runtime activity flag meanings, callback timing, widget mutations between callbacks and handset rendering remain unverified. A ReactionView snapshots both targets for one delivery.

### Sticker screen-reader labels

**Confirmed in Android 2.26.43.72.** [StatusReplyActivity.A5i](apk/2.26.43.72-sticker-cache-view/previewReplyA5i.txt) calls [A3c.A00](apk/2.26.43.72-sticker-accessibility/previewA3cA00.txt) at 02ee and sets the image content description at 02f6. At 000a–0072 the selector uses nonempty AHF.A09 first. Only an absent or empty value allows ABC.A09. It then requires more than five Java UTF-16 units. A short record value therefore prevents a longer file description from winning. Whitespace is counted.

At 0072–00b8 [ABj.A00](apk/2.26.43.72-sticker-accessibility/previewABjA00.txt) joins the metadata emoji array with spaces via [2LD.A0g](apk/2.26.43.72-sticker-accessibility/preview2LDA0g.txt). An absent array permits AHF.A0C. A present array joining to an empty string proceeds to attribution. At 00b8–010a [ABC.A02 and A03](apk/2.26.43.72-sticker-metadata-writer/previewABCA02.txt) supply pack name then publisher. [0Cf.A0q](apk/2.26.43.72-sticker-accessibility/preview0CfA0q.txt) rejects blank strings using [0Fv.A01](apk/2.26.43.72-sticker-spoken-helpers/preview0FvA01.txt). Accepted labels retain their spacing.

**Confirmed default resources.** Android build-tools 35.0.0 aapt2 dump resources on the same APK gives 0x7f124866 “Sticker”, 0x7f124867 “Sticker with %1$s” and 0x7f124868 “Sticker from %1$s”. The text branch appends a literal space, hyphen and space before the description via [1Xl.A0x](apk/2.26.43.72-sticker-spoken-format/preview1XlA0x.txt). The other two substitutions use [2L8.A1I](apk/2.26.43.72-sticker-spoken-format/preview2L8A1I.txt).

**Inferred mapping.** StickerDescription preserves the wording choice separately from English rendering. PackDisplay::descriptions reads resolved labels and attached metadata in manifest order. An empty parsed emoji vector represents an absent array.

**Unknown.** Localized resource variants, TalkBack pronunciation and handset rendering remain unverified.

### Reaction image sizing and playback

**Confirmed in Android 2.26.43.72.** [StatusReplyActivity.A5i](apk/2.26.43.72-sticker-cache-view/previewReplyA5i.txt) at 01c8–01ea checks 0x6ca0 before the cell type. With the setting enabled, [1p2.A01](apk/2.26.43.72-sticker-reaction-size/preview1p2A01.txt) rounds 72 times densityDpi divided by 160. [6ok.A0n](apk/2.26.43.72-sticker-reaction-size/preview6okA0n.txt) updates both layout dimensions. At 024c the same size goes into both image request dimensions. Otherwise 02b4–02e4 uses getDimensionPixelSize separately for 0x7f070f91 and 0x7f070f8f, [adds the results](apk/2.26.43.72-sticker-reaction-size/preview8t1A04.txt) and doubles the sum. Android build-tools 35.0.0 aapt2 dump resources on this APK gives defaults of 64 dp and 24 dp respectively.

Only 9TI constructs [A8T](apk/2.26.43.72-sticker-reaction-size/previewA8Tinit.txt). [16y.A0G](apk/2.26.43.72-sticker-reaction-loader/preview16yA0G.txt) reads the two dimensions from A03 and A00. Its same-tag drawable hit calls CIz(true) while an absent identity calls CIz(false). [Aes.CIz case 3](apk/2.26.43.72-sticker-reaction-loader/previewAesCIz.txt) sets the [indefinite loop flag](apk/2.26.43.72-sticker-view-settings/previewViewgetLoopIndefinitely.txt) only on success.

**Confirmed in Android 2.26.43.72.** [StickerView.setImageDrawable](apk/2.26.43.72-sticker-view-playback/previewViewsetImageDrawable.txt) uses matrix scaling for 8wP. Only Nj9 and BitmapDrawable can select center crop. [Attachment](apk/2.26.43.72-sticker-view-lifecycle/previewViewonAttachedToWindow.txt) and [window visibility](apk/2.26.43.72-sticker-view-lifecycle/previewViewonWindowVisibilityChanged.txt) require A05 and A03 for automatic start. [A04](apk/2.26.43.72-sticker-view-playback/previewViewA04.txt) checks media settings and the disabled flag before [setRepeatCount](apk/2.26.43.72-sticker-view-lifecycle/previewViewsetRepeatCount.txt). A running 8wP only increases its limit, resetting the counter on that increase. Nj9 receives -1 for indefinite repeat. On hide or detach [A05](apk/2.26.43.72-sticker-view-playback/previewViewA05.txt) sets a running Nj9 repeat count to zero and stops other running standalone animations when media animation is enabled.

**Inferred mapping.** ReactionUpdate::images expands enabled grid bindings. ReactionSizing::from_dpi assumes default resources and normal display metrics. Use resources for resolved device overrides. StickerPlayback reports operations for standalone views, with caller-supplied drawable and running state.

**Unknown.** Device settings, decoding, actual playback timing, shared animation hosts and handset presentation remain unverified.

### Shared sticker tray

**Confirmed in Android 2.26.43.72.** [StickerView.A04](apk/2.26.43.72-sticker-view-playback/previewViewA04.txt) at 0072–00aa registers a shared 8wP drawable when the holder has A06 false and an animation host. It removes the old holder registration via [9ur.A00](apk/2.26.43.72-sticker-tray-schedule/preview9urA00.txt), installs the shared callback and appends a [9on entry](apk/2.26.43.72-sticker-tray-schedule/preview9oninit.txt). [StickerView.onDraw](apk/2.26.43.72-sticker-tray-holder/previewViewonDraw.txt) suppresses individual drawing while shared. [StickerViewHolder.A0P](apk/2.26.43.72-sticker-tray-rebind/previewHolderA0P.txt) calls [Cr0](apk/2.26.43.72-sticker-tray-holder/previewHolderCr0.txt) on rebind to unregister, stop a running drawable and clear shared flags.

[8wP.Byb](apk/2.26.43.72-sticker-tray-draw/preview8wPByb.txt) records frame time and index before invoking the shared callback. [9ur initialization](apk/2.26.43.72-sticker-tray-schedule/preview9urinit.txt) assigns [Ajn.run](apk/2.26.43.72-sticker-tray-schedule/previewAjnrun.txt) cases 32 and 33. Case 32 posts only on a [false to true transition](apk/2.26.43.72-sticker-tray-schedule/preview2L9A1Z.txt). Case 33 clears the flag before checking the current registration list and invalidates the RecyclerView only if it still has entries.

[92b.A03](apk/2.26.43.72-sticker-tray-draw/preview92bA03.txt) visits entries in registration order, skipping other parents and zero dimensions. It transforms child bounds into tray coordinates. [8wP.draw](apk/2.26.43.72-sticker-tray-draw/preview8wPdraw.txt) selects a decoded bitmap only when running and available. [8wP.A00](apk/2.26.43.72-sticker-tray-rebind/preview8wPA00.txt) checks the fallback shape even when drawing a decoded frame. A square fallback with A09 false uses the whole rectangle. Otherwise it centers the selected bitmap using the smaller scale ratio, switching to the larger ratio when A09 and A0A are both true.

**Inferred mapping.** StickerTray serializes registration, frame notification and callback events. Supply stable local object identities, call unbind when recycling, post one tick when frame_ready returns true and use draw on host redraws. The caller supplies current parent membership and transformed coordinates. A tick can redraw a replacement holder even when the original requester has left.

**Unknown.** Decoder timing, actual canvas clipping, device frame pacing and the runtime source of the holder selection flag remain unverified.

### Sticker picker selection

**Confirmed in Android 2.26.43.72.** ExpressionsTrayView.A0O and A0Q request
selection mode on entry and exit. [StickerExpressionsFragment.A0G](apk/2.26.43.72-sticker-picker-mode/previewPickerA0G.txt)
skips a missing adapter or unchanged mode. After requesting toolbar visibility
it tests inflation. Only the inflated branch updates 91b.A05 and clears A0L
on exit. Both changed branches notify the grid. 91b.A0x enables toolbar
items when the map has entries.

[Af1.CJA](apk/2.26.43.72-sticker-picker-selection/previewAf1CJA.txt) at 007c
removes an existing sticker by key alone or calls [1Xl.A1T](apk/2.26.43.72-sticker-picker-map/preview1XlA1T.txt)
to store its integer section. [91b.BlZ](apk/2.26.43.72-sticker-picker-bind/preview91bBlZ.txt)
at 063c checks the value against [9eB.A00](apk/2.26.43.72-sticker-picker-entry/preview9eBA00.txt).
Recent and starred resolve to 3 and 4, 9EW and 9ER to 14 and 18, others to
91b.A06. Thus the same sticker in another section can appear unselected.
91X.BlZ uses individual playback and set membership. 91a.BlZ passes two false flags.
StickerViewHolder.A0P releases the previous shared binding before StickerView.A04
routes eligible frames directly or through the [shared tray](#shared-sticker-tray).

**Inferred mapping.** StickerPicker represents one attached adapter. The host
supplies stable sticker keys, resolved section codes and post-visibility toolbar
state. PickerCell models frame rebinding with an available tray.

**Unknown.** Handset timing and rendered selection feedback remain unverified.
The alternate CJA callback branch, fragment lifecycle and menu actions remain outside this model.

### Picker selection summary

**Confirmed in Android 2.26.43.72.** After a toggle, [Af1.CJA](apk/2.26.43.72-sticker-picker-selection/previewAf1CJA.txt)
reads the map size at 00a0, then filters the adapter list to [9EN rows](apk/2.26.43.72-sticker-picker-count/preview9ENinit.txt).
At 0152 it looks up each A01 sticker and compares the saved value with
9eB.A00 for that row. At 018a it creates a [LinkedHashSet](apk/2.26.43.72-sticker-picker-count/preview2L6A1G.txt)
and adds matching A02 strings in list order. At 01c2 it stores the result in
2Wd.A06. The callback passes the original map count to
[StickerExpressionsFragment.A0A](apk/2.26.43.72-sticker-picker-count/previewPickerA0A.txt).
Zero uses 0x7f1257b9 or a null title without context. Positive counts select
0x7f1001cd with the same integer as [format argument](apk/2.26.43.72-sticker-picker-count/preview2LEA1Z.txt).
[A09](apk/2.26.43.72-sticker-picker-count/previewPickerA09.txt) also requests
the zero title when its toolbar is already inflated.

**Inferred mapping.** StickerPicker.selection accepts the host's ordered sticker
rows after a toggle. A membership set plus ordered vector reproduces first-match
ordering. Filtering can leave a positive toolbar count with no visible IDs.
The host applies title requests when the toolbar exists.

**Unknown.** Localized rendering, asynchronous A09 effects and refresh timing
on a handset remain unverified.

### Custom pack picker

**Confirmed in Android 2.26.43.72.** The [91X constructor](apk/2.26.43.72-sticker-custom-selection/preview91Xinit.txt)
creates A07 through 2L6.A1G, a linked hash set. [Af1.CJA](apk/2.26.43.72-sticker-picker-selection/previewAf1CJA.txt)
at 0048 toggles membership. A removed sticker returns at the end on reselection.
[91X.BlZ](apk/2.26.43.72-sticker-picker-bind/preview91XBlZ.txt) passes membership
and individual playback to the holder.

[EditCustomPackAddStickersBottomSheet.A03](apk/2.26.43.72-sticker-custom-picker/previewSheetA03.txt)
returns without a pack and treats a missing adapter as an empty selection.
It adds the selected count to ABK.A0A.size. [2LD.A1K](apk/2.26.43.72-sticker-custom-picker/preview2LDA1K.txt)
returns true only above 60. The empty title uses 0x7f12175f and the selected
title uses 0x7f1001cd with the new count via 2LE.A0W. Subtitle 0x7f1001cb
uses the total for quantity and [2L9.A1b](apk/2.26.43.72-sticker-custom-picker/preview2L9A1b.txt)
formats total followed by 60. The color changes from 0x7f06085e to 0x7f0601b4
above 60. Add requires at least one new selection and a total at most 60.

**Inferred mapping.** CustomPackPicker accepts stable local sticker keys and
an optional existing list length. Its ordered vector retains excess selections
so the host can display the warning and allow deselection. Counts saturate
for host inputs beyond the representable range.

**Unknown.** Theme colors, translated text, handset rendering and persistence
after Add remain unverified.

### Custom pack additions

**Confirmed in Android 2.26.43.72.** [Aks.invoke](apk/2.26.43.72-sticker-pack-callback/previewAksinvoke.txt)
installs Alx case 10 at 03d6. [EditCustomPackAddStickersBottomSheet.A2b](apk/2.26.43.72-sticker-pack-callback/previewSheetA2b.txt)
copies the selected set through 07Z.A1H and calls the editor with the list and
optional updated pack before dismissal. [Alx.invoke](apk/2.26.43.72-sticker-pack-callback/previewAlxinvoke.txt)
at 0572 replaces the current pack and calls EditCustomStickerPackBottomSheet.A06
when supplied. Otherwise it schedules [Ajs.run case 31](apk/2.26.43.72-sticker-custom-worker/previewAjsrun.txt)
which checks for a null ABH.A04 result and then reads the added count.

[ABH.A04](apk/2.26.43.72-sticker-custom-add/previewABHA04.txt) returns null if
[ABH.A00](apk/2.26.43.72-sticker-custom-worker/previewABHA00.txt) fails preparation.
At 005e [2LD.A1B](apk/2.26.43.72-sticker-custom-add/preview2LDA1B.txt) adds only
the first candidate for each AHF.A0F to a list using a HashSet. At 0094..00e4
nullable equality against existing A0F excludes already present content.
Positions start at the old size and [07Z.A15](apk/2.26.43.72-sticker-custom-add/preview07ZA15.txt)
appends accepted rows after the old ones. ABK.A03 updates the in-memory list.

At 01d4 AEC.A08 gates insertion of the entire merged list. A nonpositive
A8a.A02 result exits the loop without the 0230 transaction success call.
Both paths notify AEC.A07 with different flags and continue to 0260.
Non-null A0I values of accepted additions select matching 9zw.A00 records
via 2LD.A1C for ABH.A01. The returned pair carries the number of additions
even on the failed write branch. This count cannot establish persistence.

**Inferred mapping.** CustomPackPicker.add_callback dispatches a local snapshot
or supplied pack. CustomPackMerge borrows the AHF fields already represented by
ReactionSticker. The caller supplies successfully prepared rows and manages the
database transaction. PackWrite distinguishes rejection from a commit request.
The returned follow-up indices preserve input order and multiplicity.

**Unknown.** Media preparation, derived pack metadata, the host database schema,
post-write work and actual device persistence remain outside this offline port.

### Custom pack header

**Confirmed in Android 2.26.43.72.** [ABH.A04](apk/2.26.43.72-sticker-custom-add/previewABHA04.txt)
recomputes the header after merging. [AEC.A00](apk/2.26.43.72-sticker-custom-metadata/previewAECA00.txt)
uses each nonzero AHF.A00, otherwise the file length at A0E when present.
It adds the optional ABK.A06 tray length. File lengths narrow to signed
32-bit integers before wrapping addition. IOException returns zero for the
whole size. ABH.A04 at 017c sign-extends the result into ABK.A02.

[AEC.A04](apk/2.26.43.72-sticker-custom-metadata/previewAECA04.txt) concatenates
AHF.A0I in merged order using 3q6.A0i and no delimiter. [00M.A05](apk/2.26.43.72-sticker-custom-metadata/preview00MA05.txt)
hashes default-charset bytes with SHA-256. 00M.A07 converts each nibble to
lowercase hex. 2LD.A1X uses 08Q.A05 (UTF-8), then 8t2.A1D applies Android
Base64 flag 2 to that text. [AEC.A09](apk/2.26.43.72-sticker-custom-header/previewAECA09.txt)
accepts AHF.A06 (A0T or exact application/was) or more than one WebP frame.
The first animated sticker sets the pack flag. An empty list clears it.

[AEC.A08](apk/2.26.43.72-sticker-custom-header/previewAECA08.txt) receives false
and true at 01d4 in ABH.A04. This updates installed_image_data_hash,
installed_size and installed_animated_pack in installed_sticker_packs by
installed_id. Exactly one affected row permits sticker insertion.

**Inferred mapping.** CustomPackMerge.header uses UTF-8 for Android's default
charset and literal null for a missing string appended by StringBuilder.
The host supplies sizes, file lengths and decoder facts. CustomPackMerge.write_pack
accepts a host update callback bound to the target pack in the same transaction
as the inserts.

**Unknown.** On-device storage and decoder behavior remain unverified. The
host still owns transaction commit, rollback and reopening the database.

### Encrypted custom pack storage

**Confirmed in Android 2.26.43.72.** [A8a.A02](apk/2.26.43.72-sticker-pack-storage/previewA8aA02.txt)
builds sticker values from AHF. The first fields describe hashes, media
metadata, dimensions and the owning pack. At 0080..00dc it stores file and
image details, then flags, avatar and accessibility fields. At 0154 it writes
A03 into order_in_pack. [AHF.A06](apk/2.26.43.72-sticker-pack-storage/previewAHFA06.txt)
determines is_lottie from A0T or the exact MIME type application/was.
[ABH.A04](apk/2.26.43.72-sticker-pack-storage/previewABHA04.txt) opens a transaction
at 01c8, requires [AEC.A08](apk/2.26.43.72-sticker-pack-storage/previewAECA08.txt)
to update one header and calls A8a.A02 for every merged row. Failure bypasses
the transaction success call at 0230.

**Inferred mapping.** InstalledPack uses one encrypted account checkpoint per
blinded pack ID. The parent holds the ID and the ordered vector supplies dense
row positions. Prepare imports existing rows in order. Append reuses the
[prepared merge](#custom-pack-additions) and [header](#custom-pack-header).
Compute media facts outside the write transaction. Save with no prior snapshot
only on first installation. For an edit, supply the snapshot read before
preparation. A mismatch returns false without writing. Propagate errors to
abort the transaction. Reopen with the same account and key and read by ID.

**Observed locally.** The redb fixture checks rollback across reopen, committed
header and row recovery, stale saves, missing IDs and absence of two fixture
strings from raw database bytes and debug formatting.

**Unknown.** Android SQLite conflict resolution, sparse imported positions,
device database interchange, media preparation and cross-device synchronization
remain unverified. Metadata-only snapshots remain supported. See [stored media](#stored-sticker-media) for attached files.

### Stored sticker media

**Confirmed in Android 2.26.43.72.** [90t.A00](apk/2.26.43.72-sticker-stored-media/preview90tA00.txt)
resolves archive labels for stickers and tray. [9eU.A00](apk/2.26.43.72-sticker-stored-media/preview9eUA00.txt)
checks file containment. [A8a.A02](apk/2.26.43.72-sticker-stored-media/previewA8aA02.txt)
records the full file hash, pack ID, file path, size and order.
[AEC.A00](apk/2.26.43.72-sticker-stored-media/previewAECA00.txt) sums per-row
lengths and adds the tray length once.

**Inferred mapping.** The Rust store uses encrypted files addressed by a blinded
pack ID and SHA-256 digest. The optional index in InstalledPack preserves repeated
positions. PackInstallation.prepare receives validated bytes in row order,
checks any supplied plain file digest and computes exact lengths. With
sticker-archives, from_archive accepts a validated PackArchive and rejects
missing sticker slots. Hosts supply matching ordered metadata, including
content hashes. Labels never become local paths.

Prepare outside the transaction. Pass the prior snapshot to PackInstallation.save
or None for a new pack. Propagate errors out of ProtocolStore.write to roll back
all changes. Success stages the index, files and header and removes unreferenced
files within that pack. InstalledPack.save rejects attached media to prevent
accidental detachment. Use one read snapshot for metadata and byte lookups.
An indexed file that is missing or fails digest verification raises an error.
A missing tray or out-of-range sticker returns None.

**Unknown.** Device file lifecycle, native cache eviction and Android database
interchange remain unverified. The encrypted file layout is local to WaRustAPI.

### Archive installation

**Confirmed in Android 2.26.43.72.** [FgC.invoke](apk/2.26.43.72-sticker-archive-install/previewFgCinvoke.txt)
at 0190..01d6 joins emojis with comma and space and passes accessibility,
MIME and Lottie values to [A1K](apk/2.26.43.72-sticker-archive-install/previewA1Kinit.txt).
[90t.A00](apk/2.26.43.72-sticker-archive-install/preview90tA00.txt) at 017e..0244
selects a content handler by MIME and sets both nominal dimensions to 512.
The [AHF constructor](apk/2.26.43.72-sticker-archive-install/previewAHFinit.txt)
maps the emoji string to A0C, accessibility to A09, MIME to A0H and Lottie
to A0T. [A8a.A02](apk/2.26.43.72-sticker-archive-install/previewA8aA02.txt)
writes the resolved sticker columns.

**Inferred mapping.** With sticker-archives enabled, authenticate the source,
then call StickerPack.read_archive with a media validator. PackArchive.installation
uses the captured manifest and validated files to prepare a PackInstallation
without a parallel list of rows. Supply the WAS extraction budget in bytes
and a WebP frame count callback. Call PackInstallation.save in the account
write transaction. Missing named tray or sticker slots reject installation.
The same file may occur in multiple slots with distinct labels and handlers.
Full-file hashes are shared and content hashes are cached per file and handler.
Unsupported MIME types retain the original string and have no content digest.

**Observed locally.** An encrypted reopen test verifies repeated slots, two
different handlers for one file, ordered labels, tray and exact sticker bytes.

**Unknown.** Native media decoding, device cache integration and handset
display remain unverified. The local fixture uses synthetic file contents.

### Installed pack catalog and removal

**Confirmed in Android 2.26.43.72.** [90t.A00](apk/2.26.43.72-sticker-pack-details/preview90tA00.txt)
maps origins 0, 1 and 2 to first_party, third_party and user_created. The
[ABK constructor](apk/2.26.43.72-sticker-pack-details/previewABKinit.txt)
transfers builder fields into the ID, name, publisher, description and type.
[AEC.A0B](apk/2.26.43.72-sticker-pack-catalog/previewAECA0B.txt) records those
columns alongside flags, preview and avatar template IDs. [ABK.A02](apk/2.26.43.72-sticker-pack-catalog/previewABKA02.txt)
keeps a non-null explicit type. Otherwise local creation takes precedence
over the third-party flag, then first_party is the fallback.

[9sb.A00](apk/2.26.43.72-sticker-pack-catalog/preview9sbA00.txt) reuses an
existing position or adds one to the maximum. If the maximum query has no
usable cursor row it uses 1000 before incrementing. [ABM.A01](apk/2.26.43.72-sticker-pack-catalog/previewABMA01.txt)
deletes the installed header, calls [A8a.A01](apk/2.26.43.72-sticker-pack-catalog/previewA8aA01.txt)
for rows and [9ww.A01](apk/2.26.43.72-sticker-pack-catalog/preview9wwA01.txt)
for the unseen marker. A true final argument keeps the order. Success needs
positive header and sticker counts and, if deleting order, a positive order
count per 2L9.A1N. A false native result can accompany actual deletion.

**Inferred mapping.** Archive installation copies manifest name, publisher,
description and resolved origin. Ownership stays unknown unless supplied.
Rust uses one encrypted order checkpoint with initial position one and exact
IDs. Native LIKE wildcard matching is deliberately excluded. Each save registers
the pack, including older snapshots on their next save. Earlier packs remain
readable by ID before registration. Set unseen explicitly. Removal compares the
current snapshot, clears its indexed files and metadata and optionally retains
a hidden order entry for reinstallation. PackRemoval distinguishes stale input
from local deletion and reports the native count predicate separately. Propagate
errors to abort the enclosing write transaction.

**Unknown.** Native fallback labels, migration of order from Android SQLite,
device filesystem cleanup and automatic unseen notifications remain unverified.

### Reordering installed packs

**Confirmed in Android 2.26.43.72.** [Ak5.compare](apk/2.26.43.72-sticker-pack-order/previewAk5compare.txt)
puts an avatar pack before a non-avatar pack and otherwise subtracts the
first ABK.A00 from the second. [91L.A09](apk/2.26.43.72-sticker-pack-order/preview91LA09.txt)
rejects negative and out-of-range positions. Adjacent swaps shift intervening
rows without changing their relative order. Both valid directions, including
equal positions, reach the A03 dirty flag and adapter notification.

[StickerStoreMyTabFragment.A26](apk/2.26.43.72-sticker-pack-order/previewMyTabA26.txt)
requires a list and the dirty flag. It assigns list size minus zero-based index
to ABK.A00 and dispatches case 23. [Ajp.run](apk/2.26.43.72-sticker-pack-order/previewAjprun.txt)
at 0c02..0c76 clears the order table, writes each ID and assigned position
and marks the transaction successful. Omitted order rows disappear.

**Inferred mapping.** PackOrder.read projects the encrypted catalog into
display order. InstalledPack.catalog retains its ascending storage order.
Unknown avatar flags are treated as false. Drag changes only the local list.
Save replaces positions in one write transaction and drops hidden reservations.
It rejects changed membership, order or avatar grouping while preserving current
unseen markers. Propagate transaction errors and reread after commit to apply
avatar priority. The caller can distinguish unchanged, stale and staged writes.

**Unknown.** Device gesture handling, refresh notifications and the ordering
of equal positions from imported Android databases remain unverified.

### Sticker section visibility

**Confirmed in Android 2.26.43.72.** [Aje.run](apk/2.26.43.72-sticker-unseen-storage/previewAjerun.txt) exits on copy failure. After storing the header and any rows it calls [9ww.A02](apk/2.26.43.72-sticker-unseen-storage/preview9wwA02.txt) to insert the pack ID before assigning order. 9ww.A00 queries the unseen set and 9ww.A01 removes an ID.

[StickerExpressionsFragment.A0B](apk/2.26.43.72-sticker-section-seen/previewPickerA0B.txt) counts all adapter rows until the first 9EM header matching [9d9.A00](apk/2.26.43.72-sticker-section-seen/preview9d9A00.txt). A miss falls back to position zero and still schedules selection. AI1.onClick passes true and Ajs.run passes false. In the 9Di branch of [As4.invokeSuspend](apk/2.26.43.72-sticker-section-seen/previewAs4invokeSuspend.txt), an empty 9vq.A01 list returns early. At 0658–069a only a 9EX section with the flag set calls 9ww.A01. The argument comes from the pack (A00.A0P). Scrolling uses the separate A01 key.

**Inferred mapping.** PackInstallation::from_archive marks successful saves and replacements unseen in the encrypted catalog. Ordinary edits preserve the marker. TraySection::scroll_position and select_ready take separate adapter and ready-list inputs. Rust checks the stored snapshot before clearing a marker. A stale selection leaves the replacement untouched.

**Unknown.** Handset timing and selection during other view-model states remain unverified.

### Uninstall routing

**Confirmed in Android 2.26.43.72.** [0gb.A0O](apk/2.26.43.72-sticker-uninstall/preview0gbA0O.txt) compares the exact ID meta-avatar and cause 02X.A01 at 000a–0028. The diagnostic names automatic avatar 360 teardown. It returns true before lookup even when the one-time log is suppressed. Ordinary local removal clears the unseen marker and calls ABM.A01 with keep-order false.

An ASCII space selects the provider path. [A3b.A00](apk/2.26.43.72-sticker-uninstall/previewA3bA00.txt) splits at the first space and decodes only the prefix. [A3b.A01](apk/2.26.43.72-sticker-uninstall/previewA3bA01.txt) encodes that prefix with Java form encoding and 08u.A0C (UTF-8). [A8k.A05](apk/2.26.43.72-sticker-uninstall/previewA8kA05.txt) binds the two arguments to authority and sticker_pack_id in that order. [A8w.A07](apk/2.26.43.72-sticker-uninstall/previewA8wA07.txt) cleans provider files and emoji mappings and reports whether a whitelist row was removed.

**Inferred mapping.** InstalledPack::uninstall returns PreservedAvatar before any write. Local removal uses the encrypted snapshot check. ProviderPackId reuses reaction ordering's encoder. A decoded pair is returned for separate provider handling. Malformed escapes and invalid UTF-8 leave local records intact. Rust rejects invalid UTF-8 even if a platform decoder might replace it.

**Unknown.** Android provider storage, callbacks, and device-level deletion outcomes remain unverified. Apply the returned key with ProviderPackId::uninstall to delete the local provider records.

### Provider catalog and cache

**Confirmed in Android 2.26.43.72.** [Dvq.onCreate](apk/2.26.43.72-sticker-provider-emoji/previewDvqonCreate.txt) keys packs by authority and identifier. Emoji mappings use plaintext_hash alone. [A8k.A04](apk/2.26.43.72-sticker-provider-catalog/previewA8kA04.txt) writes the pair, name, publisher, image data hash, avoid-cache and animated flags with conflict mode 5. A8k.A00 normalizes null name and publisher to empty. A8k.A01–A03 read one pack, all packs and pairs.

[A8w.A01](apk/2.26.43.72-sticker-provider-emoji/previewA8wA01.txt) skips media and mapping writes for avoid-cache unless flag 0x3319 is enabled. After caching, rows with a hash and metadata emoji array supply mappings. ABj.A00 joins labels with spaces. A8w.A04 reads by plaintext hash. [A8w.A07](apk/2.26.43.72-sticker-provider-catalog/previewA8wA07.txt) removes cache files and mappings for the pair and returns whether its whitelist deletion affected any rows.

[ADu.A07](apk/2.26.43.72-sticker-provider-cache/previewADuA07.txt) branches at size >= 100 (001a–0022) despite a diagnostic saying more than 100. ADu.A04 passes a 1 MiB limit to [9ex.A00](apk/2.26.43.72-sticker-provider-cache/preview9exA00.txt), which rejects empty or oversized files. MXA.A05 uses DBb.A0x and DBg.A0f to compare SHA-256 with standard Base64 without line wrapping.

**Inferred mapping.** ProviderPackId::install takes caller-validated final bytes after metadata insertion. An encrypted index holds the catalog, ordered file digests and global hash mappings. Blinded slot keys separate pack media. A write transaction replaces the cache atomically. ProviderMapping::lookup returns the current hash owner. Uninstalling an earlier owner preserves reassigned mappings. ProviderPackId::reaction_pack passes the decoded pair to reaction ordering. Cached reads recheck the digest.

**Unknown.** Device provider discovery, metadata insertion, Android cache recovery and UI callbacks remain unverified. Local tests use synthetic media.

### Provider cursor import

**Confirmed in Android 2.26.43.72.** [AB7.A02](apk/2.26.43.72-sticker-provider-input/previewAB7A02.txt) reads the first metadata row, matches the requested ID and checks authority, identifier and tray labels with KmE.A0Y. Identifier, tray, name and publisher have a 128 UTF-16 unit ceiling. Optional metadata columns use positive indices. [ABy.A01](apk/2.26.43.72-sticker-provider-version/previewAByA01.txt) requires the literal HTTP or HTTPS prefix, accepted store host and slash. AB7.A02 03ee–0414 joins the A3b key, package versionName and image_data_version with slashes. [00M.A05](apk/2.26.43.72-sticker-provider-version/preview00MA05.txt) and A07 yield lowercase SHA-256 hex. A missing version column contributes an empty suffix. A present empty string fails.

[AB7.A01](apk/2.26.43.72-sticker-provider-input/previewAB7A01.txt) checks inclusive settings 0x42e4 and 0x43af. The animated column sets 9vQ.A0S and A0U, copied by ABK into A0C and A0V. Present accessibility text must contain 1–125 UTF-16 units for static stickers or 1–250 for animated ones. Comma splitting discards trailing empty fields, retains internal empty fields and accepts up to three entries. A2v.A00 converts each string to code points.

[ABy.A02](apk/2.26.43.72-sticker-provider-input/previewAByA02.txt) checks a verified 512 by 512 image, classifies more than one frame as animated and requires the matching pack type. Frame minimum 8 ms and total duration 10,000 ms pass at equality. Integer KiB division and the AB7.A01 byte guard allow 103,423 static or 513,023 animated source bytes.

**Inferred mapping.** ProviderImport::prepare accepts resolved cursor fields and verifier results. ProviderImport::install writes through the existing encrypted cache transaction. The caller supplies the configured count range, source facts and canonical bytes. Empty row sets are rejected locally. The label predicate approximates the Android word and whitespace classes with Rust Unicode predicates.

**Unknown.** Exact Unicode class parity, Android content resolver discovery, native WebP decoding, metadata insertion and device behavior remain unverified.

### Provider tray and source media

**Confirmed in Android 2.26.43.72.** [AB7.A03](apk/2.26.43.72-sticker-provider-tray/previewAB7A03.txt) requests 51,201 bytes once and rejects a full read. It checks PNG first. [ABy static initialization](apk/2.26.43.72-sticker-provider-tray/previewAByclinit.txt) supplies the other signatures. [AB7 static initialization](apk/2.26.43.72-sticker-provider-tray/previewAB7clinit.txt) includes JPEG, GIF and WebP in the non-PNG set. The optional native review consumes a result with error state, score and MIME type. The fallback checks exact MIME membership via [8t6.A1V](apk/2.26.43.72-sticker-provider-tray-mime/preview8t6A1V.txt). After bitmap decoding AB7.A03 checks width and height independently in the inclusive range 24–512. [AB7.A02](apk/2.26.43.72-sticker-provider-input/previewAB7A02.txt) calls A03 at 0468 and ignores the returned bytes.

**Inferred mapping.** With sticker-archives enabled, ProviderImport::prepare_media accepts complete byte slices. ProviderTray::decode checks the supplied review outcome and decodes a bounded bitmap. Rust rejects oversized complete input even if an Android stream might short-read. It supports the four identified formats. ProviderWebp::decode checks the 512 by 512 source canvas before allocating pixels, then decodes static pixels or iterates the animation and applies [ABy.A02](apk/2.26.43.72-sticker-provider-input/previewAByA02.txt) timing and class checks. The import replaces caller-supplied WebP facts and preserves separate canonical media for cache verification. The 16 MiB decoder memory budget is a local choice.

**Unknown.** Exact decoder behavior on unusual or malformed files, runtime review availability, content resolver discovery and metadata insertion require separate verification. Rust consumes a host review result when requested. It does not implement the native classifier.

### Provider metadata insertion

**Confirmed in Android 2.26.43.72.** [AB7.A01](apk/2.26.43.72-sticker-provider-metadata/previewAB7A01.txt) constructs ABC at 0274–02ec with the A3b key, pack name, publisher, store links, accessibility text and emoji array. The other optional labels are null and flags zero. It hashes the original file into AGV, serializes [ABC.A02](apk/2.26.43.72-sticker-provider-metadata/previewABCA02.txt) and asks WamediaManager to insert the bytes. [WebpUtils](apk/2.26.43.72-sticker-provider-metadata/previewWebpinsertWebpMetadataToTempFile.txt) passes two paths and the payload to a [native method](apk/2.26.43.72-sticker-provider-metadata/previewWebpinsertWebpMetadata.txt). Failed insertion exits before computing AHF.A0I. [MXA.A04](apk/2.26.43.72-sticker-provider-file-hash/previewMXAA04.txt) encodes the resulting SHA-256 digest with Base64 flag 2. AB7 then asks the available content handler for AHF.A0F.

**Inferred mapping.** With sticker-archives, ProviderInstallation::prepare validates original provider assets and reuses the existing JSON writer. The local mux wraps JSON in a little-endian TIFF entry (tag 0x5741, type 7, payload offset 22), updates VP8X and RIFF lengths, replaces EXIF and preserves frame data. The local 2,048-byte JSON cap matches the existing reader. ProviderFile exposes the input, output and image-part digests separately. Installation uses the existing encrypted transaction. ProviderImport::prepare_media remains available for host-produced bytes.

**Observed locally.** With identical EXIF payloads libwebpmux produced byte-identical output for static lossy, lossless with alpha and animated fixtures. Pillow recovered labels, pixels and frame times. These checks exercise the container and JSON. They do not establish which TIFF layout Android writes.

**Unknown.** Exact native EXIF framing and byte parity with Android remain unverified. The reference APK's 4,508 WebP assets yielded no EXIF sample. Device provider discovery remains open.

### Provider resolution and streams

**Confirmed in Android 2.26.43.72.** [AB7.A02](apk/2.26.43.72-sticker-provider-fetch/previewAB7A02.txt) resolves the requested authority with flag 0x80. It checks the declared com.whatsapp.sticker.READ permission, obtains the application package versionName and queries metadata for the requested identifier. The first row supplies the header. [2LB.A13](apk/2.26.43.72-sticker-provider-fetch/preview2LBA13.txt) requires a named column and then reads its string. Optional metadata indices must be positive. [6of.A0y](apk/2.26.43.72-sticker-provider-fetch/preview6ofA0y.txt) rejects null when the version column is read.

[AB7.A03](apk/2.26.43.72-sticker-provider-fetch/previewAB7A03.txt) opens the tray before [AB7.A01](apk/2.26.43.72-sticker-provider-fetch/previewAB7A01.txt) queries stickers. The two queries use nine and three columns respectively, with no selection or sort. Asset URIs append stickers_asset, identifier and filename as individual path segments. Accessibility can be at column zero. Invalid accessibility text and filenames fail before opening that file.

**Inferred mapping.** ProviderInstallation::fetch accepts a host ProviderResolver with package lookup, cursor query, stream open and tray review. It processes the requested pair in cursor order. A bounded read stops one byte beyond each asset limit, including when the stream yields short reads. The importer releases the source stream before staging the next row. The caller receives a complete installation or an error before opening a write transaction. The separate install method applies the encrypted cache policy.

**Unknown.** Package discovery on a real Android device, provider-specific numeric conversions and OS-specific availability failures remain unverified. Tests supply local package facts, cursors and streams.

### Provider cache refresh

**Confirmed in Android 2.26.43.72.** [A8w.A04](apk/2.26.43.72-sticker-provider-refresh/previewA8wA04.txt) returns AB7.A01 directly for an absent whitelist entry. For an installed pack it probes AB7.A02, catching Exception only around that probe. A fresh avoid-cache flag without override 0x3319 also selects direct retrieval. Missing probe data or equal stored A03 and incoming A04 values clear the refresh flag at 0224. [ADu.A06](apk/2.26.43.72-sticker-provider-refresh/previewADuA06.txt) reads under a monitor and [ADu.A02](apk/2.26.43.72-sticker-provider-refresh/previewADuA02.txt) returns an empty list on a digest mismatch.

An empty list or a changed version triggers AB7.A01 and ADu.A07. A changed version also updates the tray via [A8w.A00](apk/2.26.43.72-sticker-provider-refresh/previewA8wA00.txt) and the stored header via A8k.A04. A8w.A04 looks up existing emoji mappings by hash. The changed branch schedules [Ajp.run variant 28](apk/2.26.43.72-sticker-provider-refresh/previewAjprun.txt), which delegates to 8tD.A0L.

**Inferred mapping.** ProviderPackId::refresh returns Transient for direct retrieval without installing. Cached and Offline require nonempty verified files. Repaired replaces only the files. Updated also replaces the header and encrypted tray. The existing hash mapping lookup stays independent. ProviderInstallation saves the validated tray with its files, while older installations may have no tray. Rust compares the pack, ordered digests and tray before committing, and reports Stale on conflicting changes. All host calls happen outside the store transaction. Storage read failures propagate.

**Unknown.** Native filesystem migration, device observer timing, exact tray read timing and device refresh behavior remain unverified.

### Provider pack observers

**Confirmed in Android 2.26.43.72.** The version change in [A8w.A04](apk/2.26.43.72-sticker-provider-refresh/previewA8wA04.txt) schedules Ajp.run variant 28. [8tD.A0L](apk/2.26.43.72-sticker-provider-observers/observer8tDA0L.txt) passes selector 6 to [APN.A00](apk/2.26.43.72-sticker-provider-observers/observerAPNA00.txt). [APN.CbC](apk/2.26.43.72-sticker-provider-observers/observerAPNCbC.txt) only lists cases 0 through 5, so 6 takes the default B18.CJ7(ABK) branch.

[APH.CJ7](apk/2.26.43.72-sticker-provider-observers/observerAPHCJ7.txt) variant zero maps StickerPackFlow rows in order. It compares 9vb.A01() with ABK.A0P. On a match, if the incoming ABK.A00 is zero it copies the old row's value into the shared incoming object before calling A9U.A00. Nonmatching entries pass through. [APG.CJ7](apk/2.26.43.72-sticker-provider-observers/observerAPGCJ7.txt) includes separate editor, list and preview paths. [3c7.CJ7](apk/2.26.43.72-sticker-provider-observers/observer3c7CJ7.txt) returns immediately.

**Inferred mapping.** ProviderResolver::pack_updated borrows the committed installation once after Updated, outside the transaction. A host may dispatch to multiple listeners. ProviderFlowRow::apply_update projects headers using the full provider ID and the numeric value supplied by the host. It preserves row order and models the value at each conversion, including duplicate matches. The host owns display conversion and publication.

**Unknown.** Later aliasing of converted rows, concrete Android observer registration, UI scheduling and device rendering are unverified.

### Provider picker publication

**Confirmed in Android 2.26.43.72.** [APH.A00](apk/2.26.43.72-sticker-flow-publication/flowAPHA00.txt) passes a 9Tq list to [StickerPackFlow.A00](apk/2.26.43.72-sticker-flow-publication/flowStickerPackFlowA00.txt). [2L6.A1F](apk/2.26.43.72-sticker-flow-publication/flow2L6A1F.txt) creates a HashSet. [2LD.A1B](apk/2.26.43.72-sticker-flow-publication/flow2LDA1B.txt) appends only when adding 9vb.A01() to the set succeeds. Thus a later duplicate loses even if its sort key would have placed it first.

[Fez.compare selector 32](apk/2.26.43.72-sticker-flow-publication/flowFezcompare.txt) evaluates selectors in order until [1lN.A00](apk/2.26.43.72-sticker-flow-publication/flow1lNA00.txt) returns nonzero. [Alq.invoke selector 49](apk/2.26.43.72-sticker-flow-publication/flowAlqinvoke.txt) boxes ABK.A00 as Integer. [AlA.invoke selector zero](apk/2.26.43.72-sticker-flow-publication/flowAlAinvoke.txt) reads the ID. The flow stores the sorted view before invoking Cu9.

In [APH.CJ4](apk/2.26.43.72-sticker-flow-publication/flowAPHCJ4.txt), [07Z.A17](apk/2.26.43.72-sticker-flow-rows/row07ZA17.txt) appends a 9Tt with value zero. [CJ3](apk/2.26.43.72-sticker-flow-publication/flowAPHCJ3.txt) replaces only matching 9Tt rows. [CJ1](apk/2.26.43.72-sticker-flow-publication/flowAPHCJ1.txt) sets A0F, filters matching IDs via [2LD.A1A](apk/2.26.43.72-sticker-flow-rows/row2LDA1A.txt) and appends a converted row. CJ2 and CJ5 filter without appending. CJ7 updates in place before publication as described above.

**Inferred mapping.** ProviderFlow models provider rows only. Begin and Progress represent 9Tt, Installed represents the replacement and Remove folds both filters together. Updated inherits a zero sort key from the old row. The returned slice stands in for publication. IDs use the provider encoding and Java String ordering over UTF-16 units.

**Unknown.** Progress units, the independent effect of A0F, nonprovider rows, native scheduling and rendering remain unverified.

### Initial picker content

**Confirmed in Android 2.26.43.72.** [StickerPackFlow.A01](apk/2.26.43.72-sticker-flow-content/contentStickerPackFlowA01.txt) copies 8uv.A01 before suspending. At 0126..015e it joins AHF.A0K, ABC.A01, ABC.A03 and AHF.A0I with literal hyphens. Missing ABC supplies two nulls at 0166. The [prefix](apk/2.26.43.72-sticker-flow-content/content1XlA16.txt), [middle](apk/2.26.43.72-sticker-flow-content/content3q4A1J.txt) and [suffix](apk/2.26.43.72-sticker-flow-content/content1XlA0x.txt) use Java append. Thus null collides with literal "null" and field boundaries can collide with embedded hyphens. 2LD.A1B keeps the first record and [ABK.A03](apk/2.26.43.72-sticker-flow-content/contentABKA03.txt) assigns the list before the 0066..0082 resume branch. A present ID selects 9Tt even at zero progress. Otherwise A9U.A00 creates 9Tu.

[A9U.A01](apk/2.26.43.72-sticker-flow-content/contentA9UA01.txt) returns that list unchanged when 0r3 is absent. [A9U.A02](apk/2.26.43.72-sticker-flow-content/contentA9UA02.txt) bypasses filtering when A0G equals one, ABK.A02 returns user_created or BSy is true. Otherwise [AHF.A07](apk/2.26.43.72-sticker-flow-content/contentAHFA07.txt) excludes a record if ABC.A07 or AHF.A04 equals one. Exclusion cannot promote a later duplicate.

**Inferred mapping.** ProviderFlowEntry::initial accepts a host snapshot keyed by encoded ID. PickerContent::project returns original indices for both stages. A provisional row has no ready view. A ready view can be empty. Callers supply the resolved type and BSy result.

**Unknown.** The device source loader, side effects during suspension, feature policy behind BSy and rendered results remain unverified.

### Cached provider picker

**Confirmed in Android 2.26.43.72.** [Ari.invokeSuspend selector 36](apk/2.26.43.72-sticker-provider-loader/loadAriinvokeSuspend.txt) at 1876..18cc selects A8w.A06 for ABK.A0a with A0X clear and A8a.A03 otherwise. [A8w.A06](apk/2.26.43.72-sticker-provider-loader/loadA8wA06.txt) splits ABK.A0P, returns the fetched sticker list and falls back to an empty list on a missing pair or caught fetch exception. [A8w.A03](apk/2.26.43.72-sticker-provider-loader/loadA8wA03.txt) reads A8k.A01 and ADu.A06. It requires a header and nonempty files. This path never calls the refresh probe.

[ADu.A02](apk/2.26.43.72-sticker-provider-refresh/previewADuA02.txt) validates each file, writes the digest to AHF.A0I and the [encoded identity](apk/2.26.43.72-sticker-provider-loader/loadA3bA01.txt) to AHF.A0K, then optionally attaches ABC at 017a. [ABC.A02](apk/2.26.43.72-sticker-metadata-writer/previewABCA02.txt) names A01, A03 and A07 as pack ID, publisher and premium.

**Inferred mapping.** ProviderFlowRow::load_cached takes an already parsed provider identity. It retains the incoming row, checks every indexed file in one encrypted read transaction and returns original slot positions through ProviderFlowEntry::initial. A missing header, empty file list, missing slot or digest mismatch yields empty content. Local database errors propagate. The reader accepts the one-entry little-endian EXIF layout written by ProviderInstallation and treats unsupported metadata as absent. AHF.A04 defaults to zero on this path.

**Unknown.** Android directory ordering, other native metadata layouts, device database ordering and rendering remain unverified.

### Database sticker picker

**Confirmed in Android 2.26.43.72.** [A8a.A03](apk/2.26.43.72-sticker-database-picker/databaseA8aA03.txt) selects 20 columns by sticker_pack_id without ORDER BY. [0MQ.A06](apk/2.26.43.72-sticker-database-picker/database0MQA06.txt) tests non-null integer one for avatar, fun and Lottie. Null premium goes through 0332 to zero. Null order_in_pack goes through 032e to minus one. [8uD.A05](apk/2.26.43.72-sticker-property-refresh/preview8uDA05.txt) refreshes each row before insertion at 0324. It can set premium to one without clearing a prior value. [ABC.A02](apk/2.26.43.72-sticker-metadata-writer/previewABCA02.txt) identifies A0F and A0J as AI and avatar flags. WAS premium reads the original wrapper while display labels use effective properties.

At 0344 the helper chooses [Ak7.compare variant 28](apk/2.26.43.72-sticker-database-picker/databaseAk7compare.txt) for [07V.A0J](apk/2.26.43.72-sticker-database-picker/database07VA0J.txt). It compares boxed AHF.A03 integers in ascending order. Sorting precedes StickerPackFlow.A01 deduplication, so the first equal key in the sorted list wins. The query does not discard a record merely because its file path is absent.

**Inferred mapping.** DatabaseSticker::from_cursor accepts typed fields for one already selected pack. DatabasePicker::project preserves input order on ties and returns positions in the sorted vector. source_slot identifies the prior position. DatabasePicker::read uses InstalledPack vector order and verified encrypted media, keeping file paths inert. It refreshes local copies only. Missing packs yield empty content. Rust propagates store errors, including corrupt encrypted storage. The Android method has a separate SQLiteDatabaseCorruptException handler.

**Unknown.** Actual SQLite tie order, native WebP metadata compatibility, external file access and handset display are unverified.

### Picker source and tray

**Confirmed in Android 2.26.43.72.** [Ari.invokeSuspend](apk/2.26.43.72-sticker-provider-loader/loadAriinvokeSuspend.txt) routes selectors 36 and 37 identically at 1876..18cc and 1962..19da. Only ABK.A0a true with A0X false selects A8w.A06. All other combinations use A8a.A03. [8uD.A06](apk/2.26.43.72-sticker-picker-routing/route8uDA06.txt) revisits rows missing metadata with nonempty paths. Selector 37 deduplicates, then at 1a9e..1b0c checks the tray target, nonempty result and missing file before inspecting the [first sticker](apk/2.26.43.72-sticker-picker-routing/route07ZA0v.txt). This precedes progress lookup and ready-row filtering.

[1wO.A00](apk/2.26.43.72-sticker-picker-routing/route1wOA00.txt) accepts image/webp, null MIME as WebP and application/was. [A2b.A01](apk/2.26.43.72-sticker-picker-routing/routeA2bA01.txt) requests 64 by 64 from [16m.A07](apk/2.26.43.72-sticker-picker-routing/route16mA07.txt) or ABT.A02. [KmE.A09](apk/2.26.43.72-sticker-picker-routing/routeKmEA09.txt) compresses the bitmap as PNG at quality 100.

**Inferred mapping.** PickerRequest::read uses one encrypted snapshot. It reads progress under the original pack ID, selects a single source without fallback and uses verified media slots in place of paths. Existing tray bytes pass through. Given a tray target and no stored tray, Rust scales a bounded WebP decode with a triangle filter and returns PNG bytes in memory. WAS returns a bounded animation for host rendering. No file is written and local store errors propagate.

**Unknown.** The meaning of A0X beyond routing, Android bitmap sampling, native WAS rendering, native file caching and device display remain unverified.

### WAS vector trays

**Confirmed in Android 2.26.43.72.** [A2b.A01](apk/2.26.43.72-sticker-picker-routing/routeA2bA01.txt) requests a 64 by 64 bitmap. [ABT.A02](apk/2.26.43.72-sticker-was-tray/wasTrayABTA02.txt) loads a composition and [ABT.A06](apk/2.26.43.72-sticker-was-tray/wasTrayABTA06.txt) creates a fresh Nj9 drawable. [Nj9.A0N](apk/2.26.43.72-sticker-was-tray/wasTrayNj9A0N.txt) initializes its animator and [NiQ.A07](apk/2.26.43.72-sticker-was-tray/wasTrayNiQA07.txt) clamps the frame. [ABT.A00](apk/2.26.43.72-sticker-was-tray/wasTrayABTA00.txt) sets composition bounds, allocates [ARGB_8888](apk/2.26.43.72-sticker-was-tray/wasTray3q1A0H.txt), draws transparent color and scales both axes independently before drawing. KmE.A09 encodes PNG.

**Inferred mapping.** After closing the read transaction, a host can call PickerTray::render_animation on a trusted local animation with the optional sticker-render feature. Rust uses the composition in-point, rasterlottie with default features disabled, and a triangle resize to 64 by 64. Only a successful PNG replaces the animation. Local limits include a 512 KiB JSON document, a 512 by 512 canvas, 128 layers and a 32-level nesting budget. External assets, effects, oversized repeaters and cyclic parents retain the host fallback. No external media is resolved.

**Unknown.** Android sampling, frame selection for unusual timelines, unsupported layer types, pixel equality and device display remain unverified.

### Nested vector compositions

**Confirmed in Android 2.26.43.72.** [Nj9.A00](apk/2.26.43.72-sticker-was-compositions/compositionNj9A00.txt) constructs the root container from PRg.A07. [NqO constructor](apk/2.26.43.72-sticker-was-compositions/compositionNqOInit.txt) at 0136..0150 takes PPb.A0K, [looks up](apk/2.26.43.72-sticker-was-compositions/composition3q1A1B.txt) a child list in PRg.A0B and constructs another NqO. At 01bc..01d8 parent links use the layer index map local to the current constructor. [NqO.A0A](apk/2.26.43.72-sticker-was-compositions/compositionNqOA0A.txt) adjusts progress before dispatch to children. [NqO.AZ8](apk/2.26.43.72-sticker-was-compositions/compositionNqOAZ8.txt) combines child bounds.

**Inferred mapping.** The Rust renderer resolves local vector precompositions by refId. Each occurrence can supply a distinct transform. Parent IDs must resolve in the same list. Local limits allow 64 assets, eight nested references and 128 stored or expanded layers. Reusing an asset consumes expansion budget for each occurrence. Duplicate asset IDs, cycles, unresolved parents, image resources and excessive expansion preserve the input animation for host rendering.

**Unknown.** Native clipping, timing remaps, stretch behavior and Android raster equivalence remain unverified.

### Nested frame selection

**Confirmed in Android 2.26.43.72.** [PWA keys](apk/2.26.43.72-sticker-was-timing/timingPWAclinit.txt) 14 and 15 select sr and st. [PWA.A00](apk/2.26.43.72-sticker-was-timing/timingPWAA00.txt) at 07b6 and 07c2 places the floats in v45 and v46. The range call begins at v29. [PPb constructor](apk/2.26.43.72-sticker-was-timing/timingPPbinit.txt) stores them in A03 and A02 respectively. [P7f keys](apk/2.26.43.72-sticker-was-clock/clockclinit.txt) 2 through 4 select ip, op and fr. [PpQ.A03](apk/2.26.43.72-sticker-was-clock/clockA03.txt) subtracts 0.01 from op at 056a..0572 before storing PRg.A00.

[NqO.A0A](apk/2.26.43.72-sticker-was-timing/timingNqOA0A.txt) subtracts the start offset divided by composition duration at 0068..006a, then divides progress by nonzero stretch unless the name is __container. A time remap replaces the start adjustment with seconds times frame rate, minus the in-point, divided by duration plus 0.01. The retained numeric opcodes c6, c7 and c9 are Dalvik float add, subtract and divide in two-address form.

**Inferred mapping.** For an ordinary layer, the selected child frame is ip + (parent frame − ip − st) / sr. The renderer specializes each local asset at its selected frame before drawing a single tray thumbnail. Repeated references at the same time share a copy. Other times have independent instances. Constant remaps use the shortened duration above. Expressions and unsupported remaps defer to the host.

**Observed offline.** With ip 7, st 4 and sr 2, a child visible only on [5, 6) previously produced a transparent center. The regression now produces the expected opaque red center. Native pixel output and fractional boundary rounding remain unknown.

### Animated time remapping

**Confirmed in Android 2.26.43.72.** [PgR keys](apk/2.26.43.72-sticker-was-remap/remapPgRclinit.txt) include time, start, end, outgoing and incoming controls and hold. [PgR.A01](apk/2.26.43.72-sticker-was-remap/remapPgRA01.txt) at 03d6..0410 copies start to end for holds, selects a curve when both controls exist and otherwise uses linear interpolation. [Pfj.A01](apk/2.26.43.72-sticker-was-remap/remapPfjA01.txt) links end times to subsequent starts, fills missing end values from the next start and removes an incomplete trailing key after linking.

[Pnn.A02](apk/2.26.43.72-sticker-was-remap/remapPnnA02.txt) normalizes frame times against composition bounds. [PjH.A04](apk/2.26.43.72-sticker-was-remap/remapPjHA04.txt) computes progress within the current interval. [PjH.A03](apk/2.26.43.72-sticker-was-remap/remapPjHA03.txt) invokes the interpolator. [Nq7.A0C](apk/2.26.43.72-sticker-was-remap/remapNq7A0C.txt) uses [IWS.A01](apk/2.26.43.72-sticker-was-remap/remapIWSA01.txt) to interpolate scalar values. NqO.A0A uses the resulting seconds before applying child stretch.

**Inferred mapping.** Rust selects the interval in parent frame units, clamps to its endpoints and accepts either scalar or single-element values. For cubic easing it solves x(u) by bisection and evaluates y(u), using [PgR.A00](apk/2.26.43.72-sticker-was-remap/remapPgRA00.txt) control limits. Negative outgoing horizontal controls, nonincreasing timestamps and expressions leave the animation to the host.

**Unknown.** Platform path sampling, the exact threshold for detecting a loop, fractional boundary rounding and Android pixel equivalence remain unverified.

**Confirmed in Android 2.26.43.72.** [PgR.A00](apk/2.26.43.72-sticker-was-remap/remapPgRA00.txt) at 0074..00b8 checks the exception message for a path that loops back on itself. It retries with the first horizontal control capped at one and the second floored at zero. Both vertical controls survive. A different initial illegal argument selects linear interpolation.

**Inferred mapping.** Rust tests the continuous cubic for backwards motion before correcting a negative incoming control. With horizontal controls a and b, the horizontal derivative divided by three is a(1−u)² + 2(b−a)u(1−u) + (1−b)u². For a ≥ 0 and b < 0 this goes negative exactly when (a−b)² > a(1−b). With a = 0.5, b = −0.25 stays intact while b = −0.3125 becomes zero. A negative first control would still run backwards on retry. That case stays with the host.

### Nested composition clipping

**Confirmed in Android 2.26.43.72.** [Q5a.A0B](apk/2.26.43.72-sticker-was-clip/clipQ5aA0B.txt) at 045c..047a maps the rectangle from (0,0) to PPb.A01 and PPb.A00 through the drawing matrix. At 04c4..050a each child passes through a canvas clip unless the rectangle is empty or the flag is clear on the named container. [NqO construction](apk/2.26.43.72-sticker-was-compositions/compositionNqOInit.txt) sets that flag at 003c..0042. [Nj9.A00](apk/2.26.43.72-sticker-was-compositions/compositionNj9A00.txt) overwrites it on the synthetic root.

**Inferred mapping.** The layer dimensions w and h supply the child bounds. Rust appends a rectangular intersect mask during frame selection using the original JSON dimensions omitted by rasterlottie 0.3.0. Each reference retains its own bounds even when sharing the asset. A translated 64 by 32 layer on a 128 by 64 canvas previously yielded alpha 255 at thumbnail pixel (44,34). The regression expects zero there and 255 at (36,34). A separate fixture combines an existing horizontal mask with the vertical clip.

**Inferred mapping for static rotation and scale.** For each reference Rust composes the linear part of the drawing matrix through the local parent chain and enclosing compositions. Translation and anchor offsets cancel when mapping a centered rectangle forward and then back. Absolute matrix coefficients times the local half-extents give the canvas half-extents. Inverting the linear part on the four canvas corners yields the local mask vertices. Different inherited matrices at the same frame require separate instances of a shared child. Singular or excessive inverse bounds leave the source available to the host.

**Observed offline.** A 16 by 16 child rotated 45 degrees has canvas half-extents of about 11.31. The earlier local mask incorrectly removed thumbnail pixel (36,40) in the translated fixture. The corrected mask keeps that corner. A second fixture combines a null parent, nonuniform scale and two same-frame references with different bounds.

**Unknown.** Unsupported keyframes retain the local rectangle approximation. The layer skew adapter below supplies the missing transform. Fractional edges, native antialiasing and Android pixel equivalence remain unverified.

### Animated layer transforms

**Confirmed in Android 2.26.43.72.** [Q5a.AOg](apk/2.26.43.72-sticker-was-transform/matrixQ5aAOg.txt) concatenates parent and current matrices at 005e..006c and 011e..012c or 055a..0568. [PS3.A00](apk/2.26.43.72-sticker-was-transform/matrixPS3A00.txt) rotates at 0274 and reads a PLf scale pair at 0196..01d0. [PjH.A05](apk/2.26.43.72-sticker-was-transform/matrixPjHA05.txt) passes eased progress to [PjH.A06](apk/2.26.43.72-sticker-was-transform/matrixPjHA06.txt). At 00ee..011e both scale axes interpolate with the same fraction.

**Inferred mapping.** Each thumbnail instance samples its local frame before computing parent bounds. The renderer and clip use the same sampled rotation and scale. Held, linear and cubic intervals reuse the scalar timeline logic. Identical controls repeated across axes express one curve. Distinct component curves and expression evaluation remain unverified.

**Observed offline.** At frame seven halfway between frames two and twelve, parent rotation from zero to 90 degrees and child scale from (100,100) to (200,50) match a fixed 45 degree parent and (150,75) child. The earlier fixture returned no image.

### Layer skew

**Confirmed in Android 2.26.43.72.** [PS3.A00](apk/2.26.43.72-sticker-was-transform/matrixPS3A00.txt) reads skew at 00d2..00ee and takes its tangent in radians. It fills three matrices at 0104..0184. The middle one puts the tangent at index three. The outer two have opposite sine signs. At 0184..0196 it concatenates the product before applying scale. The absent axis gives cosine zero and sine one. An explicit axis uses sine and cosine at 020c..0254.

**Inferred mapping.** Read the float addition at 0216 and 023a as 90 degrees minus the axis angle. For that angle θ, the product is R(θ) times a vertical shear times R(−θ). With zero axis, positive skew subtracts tan(skew) times y from x. Rust samples skew and axis at the selected composition frame, factors the shear into two rotations surrounding reciprocal scales and appends a temporary null parent. The original layer keeps its index, anchor, masks, opacity and scale. Both the renderer and canvas clip see the same transformed parent chain. The expanded graph must still pass the local layer and depth limits. A generated scale above one million percent leaves the original animation available.

**Observed offline.** The renderer rejected the initial 45 degree skew fixture. The adapter renders it on both principal axes. An animated nested 16 by 16 clip at 45 degrees with zero axis has a 32 by 16 canvas box. Android edge pixels remain unverified.

### Shape group skew

**Confirmed in Android 2.26.43.72.** [Q5U construction](apk/2.26.43.72-sticker-was-group/groupQ5Uinit.txt) creates PS3 at 005e..006c. [Q5U.AOg](apk/2.26.43.72-sticker-was-group/groupQ5UAOg.txt) concatenates its matrix at 001a..0028, reads opacity and passes the matrix to child draws at 00da. [Q5U.AZ8](apk/2.26.43.72-sticker-was-group/groupQ5UAZ8.txt) uses the same matrix for bounds. [Q5U.Ay0](apk/2.26.43.72-sticker-was-group/groupQ5UAy0.txt) uses it when adding child paths at 0066..006c.

**Inferred mapping.** Rust applies the layer shear factorization recursively inside each group. A temporary inner group retains the original items in order, including anchor, opacity and scale. The outer transform takes position, the outer rotation and reciprocal scale factors. Keyframed angles use the current composition frame. Ambiguous multiple transforms in a skewed group or excessive generated scales leave the animation available to the host.

**Observed offline.** A previously rejected nested fixture renders the selected 45 degree skew at 60 percent opacity with an unchanged sibling. A separate overlap test keeps the center color through a 35 degree skew. Native edge blending, combined paths with external paints and exact device rasterization remain unverified.

### Vector repeaters

**Confirmed in Android 2.26.43.72.** [Q5Q.A7p](apk/2.26.43.72-sticker-was-repeat/repeatQ5QA7p.txt) consumes earlier siblings through a reverse iterator and restores their order before grouping. [Q5Q.AOg](apk/2.26.43.72-sticker-was-repeat/repeatQ5QAOg.txt) at 003c..0064 truncates the count, decrements before drawing and adds the offset to the index passed to PS3. [Q5Q.Ay0](apk/2.26.43.72-sticker-was-repeat/repeatQ5QAy0.txt) also constructs repeated paths. [PS3.A01](apk/2.26.43.72-sticker-was-repeat/repeatPS3A01.txt) at 0028..0092 multiplies translation by the iteration, raises each scale factor to that power and multiplies pivot rotation by the iteration.

**Inferred mapping.** Q5Q.AOg uses opcode 0xc9 with 100 for endpoint opacities and with the original copy count at 0066 before IWS.A01. Rust interpolates opacity at index divided by the unrounded count. It expands preceding shapes into ordered groups with rotation about the anchor inside scale and translation. Local limits allow counts from zero through 64 with a shared 32,768 unit budget for generated nodes and serialized size across specialized compositions. Unsupported expressions, nonfinite powers and excessive expansion leave the original animation available.

**Observed offline.** A count of 3.5 and offset −1 with opacity from 100 to 30 gives three copies at 100, 80 and 60 percent. A second repeater produces six visible cells with a fractional offset. An animated count and combined pivot rotation, nonuniform scale and translation place the second center at (64,36) before resizing. Android edge rounding, overlapping copies and paths painted outside the repeated group remain unverified.

### Stars and polygons

**Confirmed in Android 2.26.43.72.** [Pm4.A03](apk/2.26.43.72-sticker-was-stars/starPm4A03.txt) recognizes sr at 0924 and uses [P47 keys](apk/2.26.43.72-sticker-was-stars/starP47clinit.txt) for shape type, points, position, rotation, radii, roundness, visibility and direction. [Q5T construction](apk/2.26.43.72-sticker-was-stars/starQ5Tinit.txt) stores both flags. [Q5T.Ay0](apk/2.26.43.72-sticker-was-stars/starQ5TAy0.txt) floors the polygon count at 0048 and uses the 0.25 handle factor at 0174. The star branch reverses angular direction at 0208..0216, adjusts the initial angle by the missing fraction of a half-step at 021e..023e, and doubles the ceiling of the point count at 02ca..02da. It uses 0x3ef4e26d (approximately 0.47829) for handles at 0414 and shortens the first and last controls at 0430..047a.

**Inferred mapping.** Rust samples local properties and generates a closed cubic path before expanding repeaters. The partial first tip interpolates between inner and outer radii. Every other tip follows the full angular grid. A local limit of 256 points and the shared vector expansion budget bound allocations. Unsupported properties and excessive geometry leave the original animation available.

**Observed offline.** At 4.5 points with radii 10 and 20 and a 90 degree rotation, the first tip lies at radius 15 and angle 20 degrees. The corresponding polygon has four vertices. Both shapes render inside a three-copy repeater. Android edge rounding and reversed curved outlines remain unverified.

### Spatial position keyframes

**Confirmed in Android 2.26.43.72.** [NqR construction](apk/2.26.43.72-sticker-was-motion/motionNqRinit.txt) initializes a path keyframe. [NqR.A04](apk/2.26.43.72-sticker-was-motion/motionNqRA04.txt) compares endpoints at 0000..0044. At 006e..00de it chooses a line for missing handles or two zero offsets. Otherwise it adds the outgoing handle to the start and the incoming handle to the end for a cubic. [PjH.A06](apk/2.26.43.72-sticker-was-motion/motionPjHA06.txt) at 0144..0164 returns the start for a missing path. With no callback override, 019e..01e6 multiplies the measured length by progress and reads the position at that distance.

**Inferred mapping.** Rust samples the selected interval in composition time. Combined position tracks with spatial handles use a 128-segment chord table to approximate length and locate the eased distance. Layer, group, rectangle, ellipse, star, polygon and repeater positions share this calculation. The table size is a local precision and work limit. Exact Android path subdivision and native pixels remain unverified.

**Observed offline.** For a cubic with x = 80u³, halfway by distance gives x within 0.01 of 40. Direct parameter sampling would yield 10. A symmetric arch yields byte-identical tray PNGs to fixed midpoint positions in layer, rectangle, polygon and repeater fixtures.

### Independent position axes

**Confirmed in Android 2.26.43.72.** [Nq2 construction](apk/2.26.43.72-sticker-was-axes/axesNq2init.txt) retains two animators. [PjH.A08](apk/2.26.43.72-sticker-was-axes/axesPjHA08.txt) at 001c..004a advances both with the same progress and stores their scalar values in a point. [Nq2.A0B](apk/2.26.43.72-sticker-was-axes/axesNq2A0B.txt) reads those coordinates when callbacks do not override them. Separately, [PjH.A05](apk/2.26.43.72-sticker-was-axes/axesPjHA05.txt) at 007a..00ae evaluates two interpolators for one interval. [NqB.A0B](apk/2.26.43.72-sticker-was-axes/axesNqBA0B.txt) at 0054..007a uses their results for X and Y independently.

**Inferred mapping.** Rust accepts both boolean true and numeric one on split position properties. Each axis resolves its own active keyframe at the selected composition frame. Combined point tracks can use different horizontal and vertical easing controls on an interval without spatial handles. The current interval determines which calculation applies. Scale retains a shared fraction.

**Observed offline.** Tracks spanning frames 3–11 and 5–15 yielded (64,32) at frame seven. A combined point following a curved interval used fractions 0.125 and 0.875 at the same frame. Both thumbnails matched the fixed-position PNG. Split star and repeater positions also matched their fixed references. Callback overrides and Android pixel equality remain unverified.

### Automatic layer orientation

**Confirmed in Android 2.26.43.72.** [PWA keys](apk/2.26.43.72-sticker-was-timing/timingPWAclinit.txt) put ao at index 23. [PWA.A00](apk/2.26.43.72-sticker-was-timing/timingPWAA00.txt) sets v0 to one at 00a8. Case 23 reads an integer and calls [2L9.A1O](apk/2.26.43.72-sticker-was-heading/heading2L9A1O.txt) for equality at 0846..0856. A match sets Q5u.A00 at 0972..098a. [PS3 construction](apk/2.26.43.72-sticker-was-heading/headingPS3init.txt) copies this flag into A0E. [PS3.A00](apk/2.26.43.72-sticker-was-heading/headingPS3A00.txt) at 0048..00ac saves the current point, samples ahead, restores progress and uses atan2 of the coordinate changes in degrees. The ordinary authored rotation branch at 0254 is skipped.

**Inferred mapping.** Read opcode 0xc6 with constant 0x38d1b717 as addition of 0.0001 to normalized progress. Rust samples a copy of the position track at that increment using the composition span. The selected local frame determines the heading before skew and nested clipping. Stationary points give zero degrees.

**Observed offline.** Vertical movement with ao equal to one now matches a fixed 90 degree reference. Zero and two retain authored rotation. A child at a corner follows its outgoing segment after a start offset. Tests also exercise the top and endpoints of an arch and split tracks. Native progress clamping, mutable point reuse on split tracks and subpixel orientation remain unverified.

### Animated vector paint

**Confirmed in Android 2.26.43.72.** [Q5w.CQu](apk/2.26.43.72-sticker-was-paint/paintQ5wCQu.txt) at 0058..0098 scales normalized RGB together and truncates to bytes. [Nq4.A0B](apk/2.26.43.72-sticker-was-paint/paintNq4A0B.txt) clamps progress before [PfA.A02](apk/2.26.43.72-sticker-was-paint/paintPfAA02.txt). It converts RGB through [PfA.A00](apk/2.26.43.72-sticker-was-paint/paintPfAA00.txt), mixes in linear light, then uses [PfA.A01](apk/2.26.43.72-sticker-was-paint/paintPfAA01.txt) and rounds the encoded bytes. [Q5Y.AOg](apk/2.26.43.72-sticker-was-paint/paintQ5YAOg.txt) replaces packed alpha with paint opacity. [Npy.AOg](apk/2.26.43.72-sticker-was-paint/paintNpyAOg.txt) sets stroke color before [Q5X.AOg](apk/2.26.43.72-sticker-was-paint/paintQ5XAOg.txt) sets alpha. [Q5v.CQu](apk/2.26.43.72-sticker-was-paint/paintQ5vCQu.txt) packs gradient colors. [PjH.A06](apk/2.26.43.72-sticker-was-transform/matrixPjHA06.txt) at 0244..0272 interpolates stop positions separately and calls PfA.A02 for colors.

**Inferred mapping.** Rust freezes solid colors and aligned gradient stops at the local frame after repetition. Gradient opacity pairs interpolate separately. Incompatible arrays retain the host fallback. Native opacity rounding under stacked transforms and exact device pixels remain unverified.

**Observed offline.** A midpoint fade from black to white produced RGB 127 before this correction and 188 afterwards. Solid and gradient fills and strokes now agree at 188. Both [1, 0.5, 0] and [255, 127, 0] produce the same orange.

### Gradient stop alignment

**Confirmed in Android 2.26.43.72.** [Q5v.CQu](apk/2.26.43.72-sticker-was-gradient/gradientQ5vCQu.txt) at 015a..017c nudges a non-increasing color position by 0.01. It searches both position arrays at 020c..021a, interpolates opacity at 029e and uses PfA.A02 for missing RGB components at 035e..0394. [Pm4.A00](apk/2.26.43.72-sticker-was-gradient/gradientPm4A00.txt) at 005a..00ba skips alignment when the two resulting counts agree. Otherwise it sorts and deduplicates positions before resampling each endpoint. [PLe.A00](apk/2.26.43.72-sticker-was-gradient/gradientPLeA00.txt) uses binary search, endpoint extension and PfA.A02 to reconstruct colors.

**Inferred mapping.** Rust combines the color and opacity positions within each keyframe before aligning the two frames. Equal counts retain index correspondence so a stop can move. Unequal counts use a shared position list. The renderer receives explicit RGB and opacity at every resulting position. Incomplete opacity pairs, unordered opacity stops and unresolved color order retain the host fallback.

**Observed offline.** A red fill with full opacity at the ends and zero at the center used to produce center alpha 255. The static fixture now gives near-zero center alpha after resizing. Halfway from opaque to that gradient, the center is near 128. Separate tests check linear-light reconstruction and a moving opacity stop. Android rounding for duplicate stops and native raster equality remain unverified.

## Frame seeking

**Confirmed in Android 2.26.43.72.** [Nj9.A0D](apk/2.26.43.72-sticker-was-playback/clockNj9A0D.txt) at 0020..003e passes composition endpoints and progress to [IWS.A01](apk/2.26.43.72-sticker-was-playback/clockIWSA01.txt) and forwards the float directly to [NiQ.A07](apk/2.26.43.72-sticker-was-playback/clockNiQA07.txt). [PRg.A00](apk/2.26.43.72-sticker-was-playback/clockPRgA00.txt) at 0000..001a converts through a long after scaling by 1000.

**Inferred mapping.** Reading c7, c6 and c9 as float subtraction, addition and division gives start + progress × span and a duration of span / frame rate in seconds. The composition already shortens the exclusive end by 0.01 frames. Under sticker-render, call PickerTray::playback once on trusted local artwork. Use TrayPlayback::duration_ms for a single pass and png_at for a 64×64 sample. Rust rejects progress outside [0,1] and nonfinite values. Each seek specializes a fresh copy of the parsed graph.

**Observed offline.** A fixture starting at frame seven lasts 766 ms at 30 fps. Progress 0.043 and 0.044 straddle its first visibility boundary. A stretched child changes visibility on its own clock. Native scheduling, loop policy and pixel equivalence remain unverified.

## Display callbacks

**Confirmed in Android 2.26.43.72.** [NiQ.A02](apk/2.26.43.72-sticker-was-scheduler/scheduleA02.txt) and [NiQ.A01](apk/2.26.43.72-sticker-was-scheduler/scheduleA01.txt) supply the default composition limits. [NiQ.doFrame](apk/2.26.43.72-sticker-was-scheduler/scheduledoFrame.txt) uses the timestamp difference, rate and absolute speed at 0010..0060. It checks inclusive limits, clamps the position and optionally floors the display value before A04. The repeat listener runs at 0180. Mode 2 negates speed at 01b2. Restart selects a boundary according to direction.

**Inferred mapping.** Read c9 as float division and 0x4e6e6b28 as one billion. A host drives TrayPlayback::scheduler with monotonic display timestamps in nanoseconds via tick. The first tick establishes the origin. Render with png after a tick. A delayed callback advances at most one pass and discards excess time. The last sample remains available after the internal restart. None for the repeat count maps to Android's unlimited value. Rust accepts zero as a real initial timestamp and ignores stale callbacks.

**Observed offline.** Tests cover an exact boundary followed by a long stall, the final sample after completion, reverse loops at double speed, fractional accumulation under whole-frame display and zero speed. Host callback cadence, listener suppression, custom subranges and the repeat settings selected by each Android screen remain unverified.

## Playback ranges

**Confirmed in Android 2.26.43.72.** [Nj9.A0H](apk/2.26.43.72-sticker-was-range/rangeNj9A0H.txt) at 0022..0034 and [A0F](apk/2.26.43.72-sticker-was-range/rangeNj9A0F.txt) combine the last integer frame with 0x3f7d70a4. [A0B](apk/2.26.43.72-sticker-was-range/rangeNj9A0B.txt) forwards the interpolated upper limit directly. [A0C](apk/2.26.43.72-sticker-was-range/rangeNj9A0C.txt) truncates the interpolated lower limit and calls [A0G](apk/2.26.43.72-sticker-was-range/rangeNj9A0G.txt), which also truncates the current upper limit. [NiQ.A08](apk/2.26.43.72-sticker-was-range/rangeNiQA08.txt) rejects reversed limits before clamping. Changed limits trigger a clamped integer seek through [A07](apk/2.26.43.72-sticker-was-playback/clockNiQA07.txt), which clears elapsed time when the input differs from the current position.

**Inferred mapping.** Reading c6 as float addition gives an inclusive last frame plus 0.99. TrayScheduler::set_range uses absolute composition coordinates for both limits. Progress always spans the full composition. Rust rejects nonfinite and out-of-unit progress. TrayRange::Full restores composition bounds. Inspect the clamped pair with bounds.

**Observed offline.** Tests exercise a repeat followed by narrowing, terminal state after restoring limits, fractional reverse playback, asymmetric rounding and unchanged timing after rejected or redundant edits. Android UI selection and device rendering remain unverified.

## Named segments

**Confirmed in Android 2.26.43.72.** [Marker keys](apk/2.26.43.72-sticker-was-clock/clockclinit.txt), [PpQ.A03](apk/2.26.43.72-sticker-was-clock/clockA03.txt) at 00dc..0146 and [PEh construction](apk/2.26.43.72-sticker-was-markers/markerPEhinit.txt) map cm to the name, tm to the start and dr to the duration. Both numbers default to zero. [PRg.A01](apk/2.26.43.72-sticker-was-markers/markerPRgA01.txt) returns the first case-insensitive match, also testing the stored name without one trailing carriage return. [Nj9.A0L](apk/2.26.43.72-sticker-was-markers/markerNj9A0L.txt) truncates the start. [A0K](apk/2.26.43.72-sticker-was-markers/markerNj9A0K.txt) truncates start and duration separately before integer addition. [A0J](apk/2.26.43.72-sticker-was-markers/markerNj9A0J.txt) combines floats before truncation.

**Inferred mapping.** With c6 interpreted as addition, start 3.75 and duration 1.5 select frames 3 through 4 for Segment, while End alone selects an upper frame of 5. Both use the inclusive range adjustment above. TrayPlayback::marker_names retains source order and original strings. TrayScheduler::set_marker returns None for an unavailable selection and preserves playback state. Rust uses simple character folding and checked integer addition.

**Observed offline.** Tests cover duplicate names, mixed case, terminal carriage returns, missing duration and failed selection during playback. Exact Java Unicode equivalence, malformed Android input handling and device rendering remain unverified.

## Playback lifecycle

**Confirmed in Android 2.26.43.72.** [Nj9.start](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9start.txt) reaches [A09](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A09.txt). On the active animation path [NiQ.A05](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNiQA05.txt) at 0058..0094 chooses the directional boundary, truncates it, seeks, clears the timestamp and repeat counter and requests a callback. [Nj9.A08](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A08.txt) removes the callback and clears the running flag. [Nj9.A0A](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A0A.txt) at 0052..00dc resets the timestamp and seeks to the opposite edge on exact directional endpoint equality. [Nj9.stop](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9stop.txt) delegates to [NiQ.A03](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNiQA03.txt), which stops callbacks without seeking.

**Inferred mapping.** TrayScheduler starts running for existing callers. Explicit start resets available repeats in the current direction. Resume preserves repeats and excludes paused time. The host supplies timestamps only while is_running is true. TrayState distinguishes host pause, explicit stop and natural completion for callers. Android exposes a [running flag](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9isRunning.txt).

**Observed offline.** Tests cover retained PNG output, a long pause, repeat exhaustion in both directions and reverse start at frame 4 versus resume at 4.99. Device animation settings, deferred drawable visibility and platform listener order are outside these checks.

## Drawable visibility

**Confirmed in Android 2.26.43.72.** [Nj9.setVisible](apk/2.26.43.72-sticker-was-visibility/visibilityNj9setVisible.txt) at 0014..0038 calls [A09](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A09.txt) or [A0A](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A0A.txt) according to A0N. At 0038..0052 it pauses a running animator and records the resume action. At 0054 it checks the previous visibility before clearing a pending command on an inactive drawable. [A04](apk/2.26.43.72-sticker-was-visibility/visibilityNj9A04.txt) clears hidden commands when called by [pause](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A08.txt) or [stop](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9stop.txt).

**Inferred mapping.** TrayScheduler starts visible. Call set_visible on display changes. Hiding a running preview preserves its last PNG and queues resume. While hidden, the last start or resume replaces that command. Explicit pause and stop cancel the pending action. is_visible reports the host flag separately from playback state.

**Observed offline.** Tests cover repeated hide and show, retained artwork, elapsed time after a long hide, command replacement, cancellation and completed animations. Android view attachment, motion preferences and actual callback cadence remain unverified.

## Disabled motion

**Confirmed in Android 2.26.43.72.** [Nj9 construction](apk/2.26.43.72-sticker-was-motion-policy/policyNj9init.txt) at 0014..0020 initializes A0b true and A0U false. When both flags are false, [A09](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A09.txt) at 0064..00ae and [A0A](apk/2.26.43.72-sticker-was-lifecycle/lifecycleNj9A0A.txt) at 00ee..0138 choose the lower limit for negative speed and upper limit otherwise. They truncate to an integer before calling [A0E](apk/2.26.43.72-sticker-was-motion-policy/policyNj9A0E.txt), stop the animator and clear any hidden action. A zero repeat count can enter the ordinary start or resume branch before this final selection.

**Inferred mapping.** TrayScheduler::set_motion_enabled takes the effective value of the two flags combined with logical OR. The host supplies it before start or resume. The setter alone leaves the active clock untouched. Rust exposes the final image through png and reports Finished without requiring a callback. It omits transient Android listener notifications.

**Observed offline.** Tests exercise forward, reverse and stationary playback, finite and unlimited repeats, fractional limits, hidden command cancellation and a direction change before automatic resume. The source of the flags on individual Android screens and device rendering remain unverified.
