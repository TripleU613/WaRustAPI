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
