# Static location receive

**Confirmed static** for APK 2.26.43.72 (build 264307238, SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`).
[DiW fields](apk/2.26.43.72-contact-cards/fields.txt) separate locationMessage
5 from liveLocationMessage 18 and requests 136 and 138.
[Cf5.CR7](apk/2.26.43.72-location/Cf5.txt) reads DiW.locationMessage as
DhQ at 0010 and passes it to Eem.A01 at 003c.
[DhQ.dynamicMethod](apk/2.26.43.72-location/DhQ.txt) at 00be and the
[decoded names](apk/2.26.43.72-location/locfields.txt) establish double
latitude and longitude 1 and 2, strings name/address/url 3–5, isLive 6,
thumbnail 16 and contextInfo 17.

[Eem.A01](apk/2.26.43.72-location/Eem.txt) reads property 0x96c5 at
0000..0016. When set it rejects NaN, infinities and latitude outside
[-90,90] or longitude outside [-180,180] at 0016..0096. Both endpoints
are legal. It copies both values without checking presence, so a missing
coordinate reads as protobuf zero. A missing point can therefore appear
as (0,0). Do not interpret this default as measured position.

At 00a6..0112 the three label presence bits are independent. On the
checked branch URL, name and address pass through
[StringUtils.A0F](apk/2.26.43.72-location/locstr.txt) with 8192, 256 and
1024 code points respectively. A0F uses codePointCount and offsetByCodePoints,
so truncation preserves supplementary characters. Eem checks a nonempty
thumbnail with E2EThumbnailValidator before attaching it at 0112..0146.

**Implemented offline.** Rust always selects the checked bounds. It stores
finite numeric coordinates, optional labels and an optional resolved quote
in MessageContent::Location. Links remain inert strings. The direct and
group projector uses the same expiration and quote handling as contacts.
The held-session wrapper also accepts this root for outgoing copies,
following [Exh.A01](apk/2.26.43.72-contact-cards/Exh.txt). Full events
include private coordinates. Debug and event summaries omit the pin data.
Outbox validation refuses this received-only form.

**Local limits and unknowns.** The active property value is unknown.
Rust leaves isLive=true, live updates, requests and mixed envelopes opaque.
Thumbnail rendering, accuracy, speed, bearing, comment handling, location
sending and live handset behavior remain unverified or unimplemented.
The encrypted fixture exercises ordinary own-device projection, while
literal and synthetic fixtures check boundary values, expiry, invalid
wire input, Unicode limits, group quoting and JSON round trips.
