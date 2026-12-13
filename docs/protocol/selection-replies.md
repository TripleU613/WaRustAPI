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

**Unknown.** Validation against an original menu,
display transformations after the reader, sending and live handset behavior
remain unverified here.

## Native flow responses

**Confirmed static, Android 2.26.43.72.** [DiW field 48](apk/2.26.43.72-selection/BOa.refs.txt)
reaches [Cf2.CR7](apk/2.26.43.72-selection/list.txt) at 010a.
[BOa.dynamicMethod](apk/2.26.43.72-selection/flow-outer.txt) at 006e
places body at 1, a oneof message at 2 and context at 15.
[BOa.A00](apk/2.26.43.72-selection/flow-case.txt) checks case 2 and casts
the object to BOI. [BOI](apk/2.26.43.72-selection/BOI.fields.txt)
holds name, paramsJson and a signed version. [BO6](apk/2.26.43.72-selection/BO6.fields.txt)
holds text and format. At 027a..028e [BtJ.forNumber](apk/2.26.43.72-selection/flow-format.txt)
maps 1 to [EXTENSIONS_1](apk/2.26.43.72-selection/flow-values.txt).
Unrecognized values default to DEFAULT.

At 0158..017c Cf2 compares Java String.length on the parameters with
[00E.A0a](apk/2.26.43.72-selection/flow-integer.txt) property 0x7e6f.
[08Y.A0I](apk/2.26.43.72-selection/flow-property.txt) inserts 0x40000
(262144 UTF-16 units) for that key into the [constructor map](apk/2.26.43.72-selection/flow-map.txt).
Rust uses this bundled value. Its existing 65536-byte wire admission limit
applies first. The effective server override is **unknown**.

At 01d8..022a the envelope ownership bit controls the version branch.
An own message or version at least three jumps to 02fa, which passes
the version-greater-than-three flag to 024c. A received lower version
logs and retains the initial rejection flag. Thus incoming accepts exactly
three and own copies accept signed values up to three. Missing body,
empty text or more than 1024 UTF-16 units fails at 029c..02b4. At
02b4..02f4 the factory copies the parameter string without parsing it.

**Implemented offline.** The private Selection.NativeFlow reply preserves
opaque parameter text, including malformed JSON. No action is executed.
The shared context path resolves quotes and rejects expired content.
Tests cover direction, format fallback, missing and oversized fields,
supplementary characters, duplicate roots, opaque parameters and an
encrypted own-device version-two copy. Summary output omits these fields.

**Confirmed static.** Cf2 only routes call_permission_request to the
special fallback when 09F.BU7 is true. Both [declared implementations](apk/2.26.43.72-selection/flow-overrides.txt)
call [09O.BU8(false)](apk/2.26.43.72-selection/flow-device.txt).
At 000e..002e it reads the local registration_device_id with default
zero and returns true for positive values. [UserJid.getPrimaryDevice](apk/2.26.43.72-selection/flow-primary.txt)
passes zero to the device factory.

**Inferred for this primary client.** The local device is zero even
when the message is a copy sent by another device. The ordinary flow
reader applies. Recording the result does not grant call permission.

**Unknown.** Runtime dispatch, property overrides, handset behavior and
parent validation remain unverified.

## Saved selection previews

**Confirmed static, Android 2.26.43.72.** The descriptors above identify
the visible fields separately from the action. BOV and Df1 place text
at 2 and context at 3. BOU carries title 1, description 5 and context 4.
BOa uses BO6.1 inside body 1 for display text and 15 for context. Its
native flow payload is a separate child at 2.

**Observed offline.** A synthetic unknown message root containing an
opaque marker survived the former outer-context-only fallback intact.

**Inferred local policy.** Direct saved reply previews retain only those
display strings and the cleaned context. They omit action parameters,
IDs and indices. A missing label, malformed text or ambiguous body
produces an empty top-level preview. Nested unusable quotes lose the
associated reference. Unknown and mixed roots follow the same rules.
The original stored message stays unchanged. **Unknown** whether Android
renders these reduced previews. This change does not send selections.
