# Captioned documents and animated stickers

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-wrapped-media/).
FOt.CR7 at 007e reads DiW.documentWithCaptionMessage (53), calls
DBc.A0x to obtain DXv.message (1) and substitutes that message before
reading DiW.documentMessage (7). Di0.dynamicMethod at 012c assigns
filename 8, context 17 and caption 20. Eel.A01 reads the caption.

FPx.CR7 at 003a reads DiW.lottieStickerMessage (74), follows DXv.message
and checks the inner sticker bit for field 26. It dispatches to FPx.A00,
the same reader used for an ordinary sticker. At 0122..016a Di4.isLottie
(field 21) selects a case-insensitive whole-string comparison against
application/was or image/webp. [Field evidence](stickers.md).

**Offline implementation.** The journal and attachment lookup share a
single bounded unwrap operation. One optional context (35) is allowed on
each message. Duplicate, mixed, recursive and view-once roots are refused.
The original saved row controls access and expiry. The inner context
supplies quote and disappearing-message metadata. The Lottie wrapper
requires the Lottie flag as a local consistency check. The MIME comparison
covers ASCII. WebP and WAS references retain the public Sticker kind and
the original MIME. The media list distinguishes sticker and lottie_sticker.

Use media-list and media-save with an explicit output path. The CLI keeps
documents and Lottie files out of the local player. Names supplied by
senders never choose output paths.

**Inferred and unverified.** WAS uses the existing sticker image-key
domain based on the common reader and sticker key mapping. The encrypted
test uses synthetic bytes and verifies authentication, selector binding and
export. A real WAS transfer, animation playback, directPath-only retrieval,
outbound wrappers and Android's exact behavior on malformed wrappers remain
unverified.
