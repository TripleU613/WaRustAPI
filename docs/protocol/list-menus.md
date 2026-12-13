# Receiving Android list menus

**Confirmed static, APK 2.26.43.72**, version code 264307238,
[manifest](apk/2.26.43.72-menus/manifest.json).
[DiW field 36](apk/2.26.43.72-contact-cards/fields.txt) reaches
[Cf1.CR7](apk/2.26.43.72-menus/reader.txt) via
[DiW.A0A](apk/2.26.43.72-menus/presence.txt).
[BOY](apk/2.26.43.72-menus/BOY.fields.txt) carries the display strings,
type, sections, catalog and context. At 003e..0074 and 0312..032c
[BtQ.forNumber](apk/2.26.43.72-menus/type.txt) selects
[SINGLE_SELECT or PRODUCT_LIST](apk/2.26.43.72-menus/values.txt).
Missing or unknown types reach the fallback at 03ee. Both forms require
a nonempty description. [B1x.A00](apk/2.26.43.72-menus/length.txt)
returns Java string length without trimming.

## Choices and products

At 0090..00b4 and 0266..0312 single selection requires a button label
and at least one [section](apk/2.26.43.72-menus/BO9.fields.txt).
Only the first section may lack a heading. Every section needs at least
one [row](apk/2.26.43.72-menus/BOK.fields.txt) and each row needs a title.
The loop never tests row ID uniqueness or presence.

Product lists can omit button text. At 00d0..0112 and 01e0..0266 they
require [product sections](apk/2.26.43.72-menus/BOJ.fields.txt), each with
a nonempty [products list](apk/2.26.43.72-menus/BO8.fields.txt).
Every [product ID](apk/2.26.43.72-menus/BNv.fields.txt) must be nonempty.
At 014e..01b0 a rejected [header thumbnail](apk/2.26.43.72-menus/BO7.fields.txt)
becomes empty bytes while retaining the header ID. At 0362..038e failed
owner parsing discards the catalog while preserving the containing message.

## Projection and limits

[Section conversion](apk/2.26.43.72-menus/sections.txt) and
[row conversion](apk/2.26.43.72-menus/rows.txt) preserve order through
[Ept.A00](apk/2.26.43.72-menus/take.txt), taking at most the configured
count at each level. [0HA.A0M](apk/2.26.43.72-menus/property.txt)
uses property 0x92b2 with both constructor defaults set to -1.
[EIi.A00](apk/2.26.43.72-menus/cap.txt) maps nonpositive values to
Integer.MAX_VALUE. The active override is **unknown**.

**Implemented offline.** Rust retains all entries within the existing
64 KiB envelope limit. It accepts plain user-like owners, uses the
[signature branch](location.md#optional-preview-bytes) for private preview
bytes and represents an empty preview as null. Debug output and event
summaries omit menu data. The outbox rejects menus. No catalog fetch,
purchase or selection occurs. Tests cover both forms, duplicate IDs,
owner and preview failures, invalid sections, expiry and group quotes.

**Inferred.** Shared quote and expiry handling uses context field 8.
The [Exh.A01 wrapper](apk/2.26.43.72-contact-cards/Exh.txt) also carries
lists. A synthetic encrypted copy checks outgoing row ID preservation
and duplicate suppression. Its media label has no live confirmation.
Native JID equivalence, matching replies to menus, active limits, sending
and handset behavior remain unverified.

## Saved list previews

**Confirmed static.** The [Android 2.26.43.72 descriptors](#choices-and-products)
put row labels and descriptions at BOK.1 and .2, with the selection
ID at .3. The product path uses BOJ.1 for repeated BO8 sections.
Each BO8 title is separate from its product collection.

**Local policy, offline.** Replies preserve section order, duplicate
row labels, row descriptions, menu text, list type and cleaned context.
For product lists only the section headings survive inside the catalog.
Row IDs, product references, catalog header, owner and unknown fields
are omitted. The original private receive event stays unchanged.
Synthetic tests check both projections, second-pass stability and
ambiguous row titles.

**Unknown.** The Android receive checks apply to complete incoming
menus. Rendering of a quoted catalog with only headings remains
unverified.
