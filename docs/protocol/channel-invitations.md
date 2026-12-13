# Android channel invitations

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-channel-invitations/targets.json)
and [DiW field numbers](apk/2.26.43.72-contact-cards/fields.txt).
FPc.CR7 reads field 78 (Dg2). FPa.CR7 reads field 113 (DfQ, follower V2).
Their dynamicMethod descriptors place channel address, name, thumbnail and
caption in fields 1 through 4. The admin form adds expiration seconds at
5 and context at 6. Follower context is at 5.

Both readers use 1cQ.A02 and A01 to parse and check the newsletter JID
subtype. StringUtils.A0F counts Unicode code points and takes a prefix
using offsetByCodePoints. Name and caption limits are 100 and 65,536.
FPc.CR7 0064..0092 multiplies expiration by 1,000 using Java long arithmetic
and checks the caption bit. FPa.CR7 0058 reads the empty default directly.
Invitation expiration is independent of message disappearance.

**Inferred policy.** Rust requires a bare numeric newsletter address and
uses the shared quote and disappearance checks. It retains only bounded
previews matching the [thumbnail prefix branch](apk/2.26.43.72-location/prefix.txt).
Missing or invalid previews leave invitation text available. Private events
keep admin expiration even when zero. Follower expiration is null. Receipt
does not change membership or authorize any channel action.

**Unknown.** Native thumbnail validation under setting 0x46c2, live chat
eligibility and legacy field 108 handling. DiW declares 108 with the same
DfQ shape, but the traced follower reader selects V2. The legacy field
stays opaque. Offline tests cover direct, group and authenticated own-device
copies. Invitation acceptance and sending remain unimplemented.
