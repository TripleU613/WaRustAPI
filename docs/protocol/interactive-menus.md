# Android native-flow menus

**Confirmed static, APK 2.26.43.72** (build 264307238,
[manifest](apk/2.26.43.72-interactive/manifest.json)).
[DiW field 45](apk/2.26.43.72-contact-cards/fields.txt)
is the incoming interactive message. Field 48 is a reply.
[BOb.dynamicMethod](apk/2.26.43.72-interactive/BOb.txt) at 00c0
assigns header, body and footer to 1–3, four alternative messages to
4–7, widget to 8, context to 15 and URL tracking to 16. The third
oneof class is BOG, so case 6 carries native flow.

[BOG](apk/2.26.43.72-interactive/BOG.txt) at 0060 describes
repeated buttons 1, parameter string 2 and int32 version 3.
[BO5](apk/2.26.43.72-interactive/BO5.txt) at 0048 has name 1 and
parameter string 2. [Cf4.CR7](apk/2.26.43.72-interactive/reader.txt)
checks review_order at 0058, reads body and footer at 016e..0192
and visits button names and parameters at 01a0..01e0.
[Cf3.CR7](apk/2.26.43.72-interactive/links.txt) separately checks
message_with_link_status and open_webview at 0048 and 00a6.
These checks establish action-specific handling only.

[DiR](apk/2.26.43.72-interactive/DiR.txt) at 00ae places title and
subtitle at 1 and 2, the attachment flag at 5 and the widget at 10.
Cases 3, 4, 7 and 8 reference the same document, image, video and
location classes as [button headers](button-menus.md).
[BNu](apk/2.26.43.72-interactive/BNu.txt) and
[De0](apk/2.26.43.72-interactive/De0.txt) both use text field 1.

**Implemented offline.** Private events preserve ordered buttons including
duplicate names, opaque parameter strings and optional version including
explicit zero. Tracking data is skipped. Debug output redacts the menu.
The encrypted own-copy regression checks duplicate delivery. Direct and
group fixtures exercise header metadata, footer presence and button order.

**Inferred local policy.** Apply shared quote, expiry and view-once checks.
Keep empty button lists, other cases, widgets, footer media and header
cases 6 and 9 opaque. No action executes. Outgoing menus are refused.
**Unknown** on a handset are rendering, accepted parameter formats,
per-action validation and fallback behavior.

## Saved interactive previews

**Confirmed static.** The Android 2.26.43.72 BOb, BOG, BO5, DiR,
BNu and De0 descriptors [above](#android-native-flow-menus) separate
display text from action parameters, widgets and URL tracking.

**Local policy, offline.** Saved replies keep UTF-8 title, subtitle,
body and footer text plus supported media and carousel cards. They
omit BOb cases 4–6, widget 8, tracking 16, header widget 10, opaque
header case 6 and unknown fields of the message, header, body and
footer. Duplicate body fields or invalid display text suppress the
snapshot. A private received event retains its original semantics.
Fixtures exercise direct, template and carousel nesting and verify
that a second pass leaves the result unchanged.

**Unknown.** Android rendering of a preview without action fields and
live behavior remain unverified.
