# Receiving hydrated template messages

**Confirmed static, APK 2.26.43.72**, build 264307238,
[verified digest](apk/2.26.43.72-templates/manifest.json).
[DiW root 25](apk/2.26.43.72-contact-cards/fields.txt) reaches
[FPq.CR7](apk/2.26.43.72-templates/reader.txt) at 001c. The
[DiS descriptor](apk/2.26.43.72-templates/DiS.txt) at 0088 separates
format cases 1, 2 and 5 from context field 3 and hydrated field 4.
At 0094..00a8 bit 0x2 selects [DBd.A0y](apk/2.26.43.72-templates/primary.txt).
Otherwise 0120 calls [DiS.A02](apk/2.26.43.72-templates/fallback.txt)
for format case 2. The same preference appears for text titles at
0360..03a2. Field 4 wins even when field 2 also carries a body.

[DgY.dynamicMethod](apk/2.26.43.72-templates/DgY.txt) at 00bc gives
document 1, text 2, image 3, video 4 and location 5. Document and text
swap positions compared with BOX. At 00a8..011a FPq reads content 6,
footer 7 under presence mask 2, buttons 8, inner template ID 9 and
maskLinkedDevices 10. The outer ID is separate.

## Choice projection

[DiG](apk/2.26.43.72-templates/DiG.txt) has three action cases.
[F2S.A03](apk/2.26.43.72-templates/buttons.txt) at 0014..00b4
uses the original zero-based loop position as the final constructor
argument. It never reads DiG.index. At 0046..005e
[StringUtils.A0G](apk/2.26.43.72-templates/label.txt) delegates to
[A0F](apk/2.26.43.72-location/locstr.txt) for 50 Unicode code points,
then appends an ellipsis only when truncated. Empty labels jump to
0150, advancing the position without adding an entry.

The cases carry a [reply ID](apk/2.26.43.72-templates/Dau.fields.txt),
[URL and alternate URL](apk/2.26.43.72-templates/DfO.fields.txt),
or [phone number](apk/2.26.43.72-templates/Dat.fields.txt).
F2S.A03 at 00bc..014a checks webview presence separately.
[2A9.forNumber](apk/2.26.43.72-templates/size.txt) maps 1, 2 and 3
to [full, tall and compact](apk/2.26.43.72-templates/values.txt).
The reader falls back to full on an unrecognized present enum.

**Implemented offline.** Rust retains private inert strings and explicit
interaction preferences. No button executes. Zero visible choices become
an empty array. Events without hydrated content remain opaque. Debug
and summary output omit template data. Outbox validation refuses sends.

**Inferred.** The [shared header rules](button-menus.md) apply to nested
expiration, quotes and view-once rejection. The [own-copy wrapper](apk/2.26.43.72-contact-cards/Exh.txt)
is tested with an encrypted literal, synthetic media label and duplicate
delivery. Other fixtures check alternative bodies, group quotes, absent
versus empty footers, label truncation, skipped indices, mixed roots
and legacy button menus. Full media retrieval, other template formats,
native masking behavior and handset display remain **unknown**.

## Saved template replies

**Confirmed in Android 2.26.43.72.** [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt)
at 0d94..0fdc visits DiS.1, .2 and .5 as alternate formats. It separately
visits hydrated field 4 and context 3. [F3d.A05](apk/2.26.43.72-quote-template/clean.txt)
calls the document, image and video cleaners at 002a, 0066 and 0092.
For [Dfi](apk/2.26.43.72-quote-template/title.txt) the media cases are
also 1, 3 and 4, as resolved by the [names helper](apk/2.26.43.72-quote-template/names.txt).
Format 5 delegates to the interactive cleaner at 0ece.

**Inferred local policy.** Clean both template bodies even when the
reader would prefer one. Reject conflicting formats or title cases.
Tests cover all three media slots with every alternate format and the
independent hydrated body. **Unknown** whether Android renders each combination.

## Saved hydrated choices

**Confirmed static.** In Android 2.26.43.72 [DiG.dynamicMethod](apk/2.26.43.72-templates/DiG.txt)
at 0048..0074 places Dau, DfO and Dat at 1–3. The [choice descriptors](#choice-projection)
all put display text at 1. Dfi instead uses repeated Ddv at 8,
as shown in its [descriptor](apk/2.26.43.72-quote-template/title.txt).

**Local policy, offline.** In both hydrated slots keep the action case
and its visible label in original order. Remove URLs, phone numbers,
reply IDs, webview settings and the inner template ID. Skip the opaque
Ddv options in the alternate format. Fixtures cover the three action
cases in both slots and conflicting alternatives. No action executes.
**Unknown** whether a handset renders a label without its target.
