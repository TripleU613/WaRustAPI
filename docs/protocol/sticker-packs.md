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
depends on WebP or WAS handling and is omitted. Handset display remains unverified.
