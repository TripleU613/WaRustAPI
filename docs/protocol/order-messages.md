# Receiving Android order messages

**Confirmed static, APK 2.26.43.72**, build 264307238
([manifest](apk/2.26.43.72-orders/manifest.json)).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) root 38 selects
[Dhg.dynamicMethod](apk/2.26.43.72-orders/descriptor.txt) at 00d6.
The fields are ID 1, thumbnail 2, item count 3, status 4, surface 5,
message 6, title 7, seller 8, token 9, total thousandths 10, currency 11,
version 12, catalog type 15 and context 17.

[FPg.CR7](apk/2.26.43.72-orders/reader.txt) at 006e..00ae maps
[status numbers](apk/2.26.43.72-orders/status.txt) to
[1 inquiry, 2 accepted, 3 declined](apk/2.26.43.72-orders/values.txt).
Unknown status resolves to inquiry. The only
[surface](apk/2.26.43.72-orders/surface.txt) is
[catalog 1](apk/2.26.43.72-orders/catalog.txt), also the fallback.
The seller uses [0Dj.A01](apk/2.26.43.72-catalog/owner.txt).
The exception table catches 09P and resumes at 00d4, so an invalid
seller does not discard the message. At 0104..0124 a nonempty preview
passes through [DBg.A1T](apk/2.26.43.72-orders/preview.txt) and the
same E2EThumbnailValidator as location previews.

## Decimal conversion

FPg at 0124..0162 reads a total only for nonempty currency and catches
IllegalArgumentException. [14T](apk/2.26.43.72-orders/code.txt) requires
three UTF-16 units. Its [scale lookup](apk/2.26.43.72-orders/scale.txt)
uppercases with Locale.US and defaults to two. The
[14U initializer](apk/2.26.43.72-orders/currencies.txt) populates map
A01 at 14b0..16b6. Follow the currency string registers into each put.
The value registers v14, v15 and v1 represent 0, 3 and 4 respectively,
with 43, 6 and 2 entries. A02 is a separate map.
[CHN.A00](apk/2.26.43.72-orders/decimal.txt) divides the signed amount
by ten once per positive step of 3 minus scale, truncating toward zero,
then constructs BigDecimal with that scale. For CLF and UYW the scale
is four and no division occurs.

**Implemented offline.** Keep the original status and surface numbers,
currency-qualified wire total and exact unscaled decimal. Private events
omit token 9. Preview admission checks signatures only. Tests exercise
direct and group literals, invalid seller and preview, negative amounts,
expired and mixed roots and an encrypted own-device duplicate.

**Inferred local policy.** Accept numeric user-like sellers without device
components. Rust Unicode uppercase behavior for unusual codes may differ
from the handset. The normal journal enforces quote and expiry handling.
Live display, seller authenticity and order actions remain **unknown**.
