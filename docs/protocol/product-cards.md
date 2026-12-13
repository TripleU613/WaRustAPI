# Product snapshots and native-flow carousels

**Confirmed static, APK 2.26.43.72**, build 264307238,
[verified manifest](apk/2.26.43.72-cards/manifest.json).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) carries productMessage
at 30 and interactiveMessage at 45.
[Cez.CR7](apk/2.26.43.72-cards/product.txt) checks BOW bit 1 at
0026, passes the message to CAQ.A01 at 007a and reads body and footer.
[BOW.dynamicMethod](apk/2.26.43.72-cards/BOW.txt) at 0074 identifies
snapshot 1, owner 2, catalog 4, body 5, footer 6 and context 17.
The same BOW class occurs at [DiR](apk/2.26.43.72-interactive/DiR.txt)
media case 9. [CNK.A02](apk/2.26.43.72-cards/reader.txt) at 0078..0130
reads this header, owner, BOZ snapshot, currency, both prices, identifiers,
title, description, URL and image count.

[BOZ.dynamicMethod](apk/2.26.43.72-cards/BOZ.txt) at 00bc assigns
image 1, ID 2, title 3, description 4, currency 5, priceAmount1000 6,
retailer ID 7, URL 8, unsigned image count 9, first image ID 11,
salePriceAmount1000 12 and signed URL 13. The gap at 10 matters.
[CAQ.A01](apk/2.26.43.72-cards/image.txt) reads DiL at 00be,
the same image type checked by [button menus](button-menus.md).

## Nested cards

[BOb](apk/2.26.43.72-interactive/BOb.txt) case 7 selects
[BOE](apk/2.26.43.72-cards/BOE.txt). Its descriptor at 0052 gives
repeated BOb cards 1, message version 2 and card type 3.
[Numeric mapping](apk/2.26.43.72-cards/types.txt) and
[enum initialization](apk/2.26.43.72-cards/values.txt) give
0 UNKNOWN, 1 HSCROLL_CARDS and 2 ALBUM_IMAGE. CNK.A02 at 0546..056e
uses HSCROLL_CARDS when enum lookup fails. At 0636..065a it rejects
a non-native card. At 059a..05dc it calls itself for case 6 with a
product header. Android feature gates affect the other branches.

**Implemented offline.** Private events preserve raw type presence and
order. Product prices stay signed integers in thousandths, including
explicit zero. Product headers use the optional product property.
Ordinary media headers keep their prior representation. URLs are inert.
Tests include literal price fields, group projection, direct product
messages and encrypted own-device copies with duplicate delivery.

**Inferred local policy.** Resolve all card and image contexts together.
The earliest expiry applies. Conflicting quotes, expired or view-once
content, nested decks, malformed cards, empty decks, outer headers and
embedded catalog variants leave the whole message opaque. No partial list is
published. [Standalone catalog snapshots](catalog-cards.md) have a separate reader. Each card is decoded at a single level. Empty native-flow
button lists retain the [existing policy](interactive-menus.md).

**Unknown** are live acceptance, Android feature gate values, album display,
currency formatting and image retrieval. Sending is unsupported.

## Saved product replies

**Confirmed static in Android 2.26.43.72.** [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt)
at 0fee..1014 delegates DiW.30 to [F3d.A04](apk/2.26.43.72-quote-product/clean.txt).
The two branches at 0018..00bc and 00d4..0178 apply the same
[DiL cleanup](apk/2.26.43.72-quote-product/image.txt) to BOZ.1 and
[BOL.1](apk/2.26.43.72-quote-product/catalog.txt), respectively.
The [name helper](apk/2.26.43.72-audio-quote-context/names.txt)
resolves the catalog image, title and description. The image cleaner
resets URL, direct path, media key, encrypted file hash, thumbnail path
and encrypted thumbnail hash. A04 also calls DWL.A00 on the outer context.

**Inferred Rust policy.** Reuse the display-only image projection for both
positions. Keep titles and inline thumbnails. Remove BOZ.13 signedUrl
locally and withhold the card on duplicate or concealed image bodies.
Tests cover both positions together and inside a prior reply.
**Unknown** whether Android strips the signed URL or displays the same
snapshot. Interactive headers follow the separate path below.

## Interactive reply snapshots

**Confirmed static in Android 2.26.43.72.** [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt)
at 0d64..0d7c routes DiW.45 through [F3d.A03](apk/2.26.43.72-quote-interactive/clean.txt).
It visits header media via [document](apk/2.26.43.72-quote-interactive/document.txt),
[image](apk/2.26.43.72-quote-product/image.txt),
[video](apk/2.26.43.72-quote-interactive/video.txt) and
[product](apk/2.26.43.72-quote-product/clean.txt) branches at 0076, 01e6,
0226 and 0258. Footer case 2 uses [audio](apk/2.26.43.72-quote-interactive/audio.txt)
at 0100. The loop at 015a..01a2 rebuilds the list by applying A03 to each
card. At 02ec it calls DWL.A00 on the interactive context.

**Inferred local policy.** Saved replies retain card order and use the
same media display projection as direct quotes. A card consumes one
level of the shared depth limit. Conflicting header media or message
variants withhold the snapshot. Other fields pass through unchanged.
**Unknown** whether Android uses the same limits or renders the result
identically. Offline tests exercise four ordered cards and a nested carousel.
