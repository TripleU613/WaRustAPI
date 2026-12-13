# Android button menu receive

**Confirmed static, APK 2.26.43.72** (264307238,
[manifest](apk/2.26.43.72-menus/manifest.json)).
[DiW root 42](apk/2.26.43.72-contact-cards/fields.txt) is the menu.
The [button reply](selection-replies.md) uses a separate root.
[Cf3.CR7](apk/2.26.43.72-menus/button-reader.txt) reads BOX at 0152.
Its ordinary validation path starts at 0322.

[BOX.dynamicMethod](apk/2.26.43.72-menus/button-BOX.txt) at 00ba
declares a header oneof 1–5, content 6, footer 7, context 8, repeated
buttons 9 and header type 10. The reader requires content and a nonempty
button list at 0322..0352. [B1x.A00](apk/2.26.43.72-menus/length.txt)
checks string length. Whitespace is preserved.

## Options

[BOO](apk/2.26.43.72-menus/BOO.fields.txt) has ID, label, type and
native flow data. At 0372..0396 the reader checks a present ID against
256 Java UTF-16 units. [BtO.forNumber](apk/2.26.43.72-menus/button-BtO-enum.txt)
and [its constants](apk/2.26.43.72-menus/button-BtO-values.txt)
identify response 1 and native flow 2. At 03f0..0426 a response requires
nonempty [display text](apk/2.26.43.72-menus/BNt.fields.txt) and ID.
At 03b2..03f0 a flow needs a nonempty
[name](apk/2.26.43.72-menus/BO4.fields.txt).
Unknown types reach the fallback at 01ce. At 01da the reader increments
a counter for native flows only. More than two reaches fallback at 0428.
At 01e2..031e Android additionally consults a runtime handler map, the
header and handler-specific parameters. Passing structural checks alone
does not establish native support.

## Headers

[EC4](apk/2.26.43.72-menus/button-EC4-enum.txt) and
[its initializer](apk/2.26.43.72-menus/button-EC4-values.txt)
distinguish empty 1 and text 2 from document 3, image 4, video 5 and
location 6. Cf3 at 09c2..0b8c pairs each nonempty type with the
corresponding header case. At 0b2e it calls the same Eem.A01 used for
[static map pins](location.md). The [document](apk/2.26.43.72-menus/Di0.fields.txt),
[image](apk/2.26.43.72-menus/DiL.fields.txt) and
[video](apk/2.26.43.72-menus/DiM.fields.txt) descriptors put context at
17, with image and video view-once flags at 25 and 20 respectively.

**Implemented offline.** Full private events preserve ordered structural
options and opaque parameter strings. Debug and summary output omit menu
contents. Attachment headers report kind only. No media keys enter the
menu event. Rust leaves view-once headers, inconsistent header cases,
conflicting quotes, mixed roots and expired content opaque. Local policy
uses the shorter of two supplied expiration durations. No option executes.
Outbox submission refuses this receive-only form.

**Inferred.** The [Exh.A01 wrapper](apk/2.26.43.72-contact-cards/Exh.txt)
applies to held own-device copies. A synthetic encrypted literal tests
the response ID, label, outgoing attribution and duplicate suppression.
Other tests cover group quotes, header kinds, UTF-16 boundaries, malformed
options and expiry. The fixture media label is synthetic.

**Unknown.** Forwarded validation exceptions at 0162..017a, runtime
native-flow support, specialized transformations, attachment retrieval,
parent matching, sending and live handset behavior remain unverified.

## Saved button menus and comments

**Confirmed static in Android 2.26.43.72.** [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt)
at 0c52..0d4c passes BOX document, image and video headers through
A07, A08 and A09 respectively. At 0cc0 it calls DWL.A00 for the
context. The [BOX descriptor](apk/2.26.43.72-menus/button-BOX.txt)
places text at 1 and document at 2, the reverse of a hydrated title.
Image and video still use 3 and 4.

[DiW.77](apk/2.26.43.72-contact-cards/fields.txt) is a comment.
[Db1.dynamicMethod](apk/2.26.43.72-quote-comment/comment.txt)
and the [name helper](apk/2.26.43.72-quote-comment/names.txt)
identify message 1 and targetMessageKey 2. F3d.A0B at 0a4e..0a8a
recursively cleans the message and writes it back.

**Inferred local policy.** Keep button order, title text and the comment
target. Use the same display projection as ordinary quotes for media.
Each comment consumes a level of the existing eight-level budget.
Ambiguous headers, duplicate message bodies and concealed children
withhold the affected snapshot. Offline tests nest button menus in
comments to exercise the two paths together. **Unknown** whether Android
renders that particular combination.

## Saved option labels

**Confirmed static.** Android 2.26.43.72 [BOX.dynamicMethod and
Cf3.CR7](#options) distinguish repeated options from their display
text. [BOO](apk/2.26.43.72-menus/BOO.fields.txt) places the ID at 1,
label at 2, action type at 3 and native flow at 4. The nested
[BNt](apk/2.26.43.72-menus/BNt.fields.txt) has display text at 1.

**Local policy, offline.** Preserve visible labels in wire order,
including repeated labels. Skip flow-only options. Drop IDs, action
types, native-flow data and unrecognized fields from the option and
label. Duplicate label fields suppress the snapshot. The receive
event is unchanged. Fixtures cover comments, duplicate names,
ambiguous fields and a second pass through the same projection.

**Unknown.** Android rendering of a label without a response ID
remains unverified.
