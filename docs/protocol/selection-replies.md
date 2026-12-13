# Receiving selection replies

**Confirmed static, Android 2.26.43.72**, version code 264307238,
[verified APK digest](apk/2.26.43.72-selection/manifest.json).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) assigns distinct roots
29, 39 and 43. Root 48 is a separate interactive response.

## Template button, root 29

[Cey.CR7](apk/2.26.43.72-selection/template.txt) at 004a..0064 copies
[BOV](apk/2.26.43.72-selection/BOV.fields.txt) display text 2, selected
ID 1 and index 4 without presence checks. Missing strings default to empty
and the index to zero. Mask 0x10 at 0064..0082 gates field 5, passed to
[3Gm.A01](apk/2.26.43.72-selection/carousel.txt) for storage as a boxed
carousel index. An explicit zero therefore differs from an absent value.
[The descriptor](apk/2.26.43.72-selection/BOV-schema.txt) at 006a
encodes both indices as uint32. Rust retains unsigned wire values.

## List, root 39

[Cf2.CR7](apk/2.26.43.72-selection/list.txt) at 0070..0108 checks
[BOU](apk/2.26.43.72-selection/BOU.fields.txt) title 1, description 5
and [BNw](apk/2.26.43.72-selection/BNw.fields.txt) selectedRowId 1
inside field 3. Java String.length counts UTF-16 code units. Lengths above
256, 1024 and 200 respectively throw Dxp(0x24). At 039a..03e6 a missing
row uses BNw.DEFAULT_INSTANCE. [BtK.forNumber](apk/2.26.43.72-selection/BtK-enum.txt)
maps 1 to [SINGLE_SELECT](apk/2.26.43.72-selection/BtK-values.txt).
Unknown types fall back to UNKNOWN while preserving the selection strings.

## Display-text button, root 43

[Df1.dynamicMethod](apk/2.26.43.72-selection/Df1-schema.txt) at 005a
encodes string 1, oneof string 2, context 3 and enum 4. The generic
field-name tool cannot pair a oneof. [FPS.CR7](apk/2.26.43.72-selection/button.txt)
at 0054..0066 compares responseCase to 2 and casts the response to String.
Other cases use empty text at 0094. The ID comes from selectedButtonId.
At 0026..0042, [E9h.forNumber](apk/2.26.43.72-selection/E9h-enum.txt)
must resolve to [DISPLAY_TEXT](apk/2.26.43.72-selection/E9h-values.txt)
for ordinary projection. UNKNOWN reaches the fallback at 009a.

## Rust scope

**Implemented offline.** Selection events keep the reply variant and optional
quote. Full events contain private text and identifiers. Summary and reply
debug output omit the selection data. No action runs. The outbox rejects
selection replies. Duplicate or mixed roots, unsupported button types,
malformed envelopes and expired messages remain opaque.

**Inferred.** Context fields 3, 4 and 3 use shared quote and expiry handling.
The [Exh.A01](apk/2.26.43.72-contact-cards/Exh.txt) wrapper applies to
held own-device copies. Encrypted fixtures check outgoing attribution and
duplicate suppression for all three roots. Their media labels are synthetic.
Literal and synthetic fixtures cover group quotes, UTF-16 boundaries,
unknown enums, missing defaults and explicit carousel zero.

**Unknown.** Native flow responses, validation against an original menu,
display transformations after the reader, sending and live handset behavior
remain unverified here.
