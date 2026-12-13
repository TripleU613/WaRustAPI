# Receiving catalog snapshots

**Confirmed static, Android 2.26.43.72**, build 264307238,
[manifest](apk/2.26.43.72-catalog/manifest.json).
[DiW field 30](apk/2.26.43.72-contact-cards/fields.txt) can carry
a [BOW](apk/2.26.43.72-cards/BOW.txt) catalog in field 4.
[Cf0.CR7](apk/2.26.43.72-catalog/reader.txt) tests presence mask 4
at 0034..003c. The deprecation log at 004c does not end processing.
At 0090..00a8 it parses businessOwnerJid (BOW field 2) via
[0Dj.A01](apk/2.26.43.72-catalog/owner.txt), which requires a UserJid
after parsing. An owner string alone cannot establish ownership.

[BOL.dynamicMethod](apk/2.26.43.72-catalog/BOL.txt) at 0056 assigns
image 1, title 2 and description 3. Cf0 reads those fields at
00a8..00cc and substitutes a default DiL when the image is absent.
The [image reader](apk/2.26.43.72-catalog/image.txt) at 002e..004a
reads caption and accessibility label. At 044e..050c it checks media
type and reads dimensions. [DiL field numbers](apk/2.26.43.72-catalog/DiL.fields.txt)
give MIME 2, caption 3, height 6, width 7, context 17, view-once 25
and accessibility label 32. Media checks include size, key, digest,
path and MIME branches. Passing a default instance into the reader
does not establish successful display.

**Implemented offline.** Structural events distinguish missing images
from empty messages and missing strings from explicit empty strings.
They omit keys, URLs, thumbnails and file bytes. Regression fixtures
exercise direct and group messages, a held encrypted own-device copy,
redaction, a synthetic excluded key and duplicate delivery.

**Inferred local policy.** Use a numeric user-like JID without a device
component. Keep mixed product/catalog messages, embedded catalogs,
view-once images, conflicting quotes and expired snapshots opaque.
Apply the [shared context rules](button-menus.md) to BOW and DiL.
The exact set of Android UserJid subclasses accepted is **unknown**.
Full media validation, image retrieval, sending and handset behavior
remain unverified.
