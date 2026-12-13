# Media album membership

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-album-links/).
DiW field 35 contains DiV, whose field 10 carries a DiF association.
DiF.dynamicMethod at 0046 assigns the enum, DiT parent key and signed
message index to fields 1, 2 and 3. F9H.isInRange calls 18l.forNumber.
Its switch maps 1 to A08, named MEDIA_ALBUM by 18l.<clinit> at 0018.
Ey1.<clinit> pairs it with 1wm.A09. FQv.C9P writes the parent key into
DiF before attaching it to DiV. DiT fields 1 through 4 are remote JID,
fromMe, message ID and participant.

FZm.ACi declines to create a relationship when the parent's local row ID
is -1. Otherwise it constructs FMx with that row ID and 1wm.A09. FZm.Bfn
conditionally writes an index computed from a long plus 29 modulo
2147483647. This does not establish display order.

**Inferred and tested offline.** Rust treats fromMe as relative to the
media author and requires true. Ordinary images and videos with a single
outer context can receive a private `Media.reference.album` in the event
journal. The enclosing message supplies the chat and author. Embedded
remote and participant values can veto the link. They cannot redirect
the lookup. A direct inbound remote may match an account identity.
Group lookup uses the authenticated participant. Synchronized copies
require the local account and matching wrapped destination.

A decrypted, non-disappearing [album header](collections.md) must already
be available. A missing or inconsistent association leaves media standalone.
The optional field is omitted on serialization when absent. The link never
selects a download or authorizes a send. Existing sealed references still
control media access. Rust struct literals for MediaReference now require
the album field. Set it to None for outgoing references.

**Unknown.** Live Android behavior for late parents, alias changes, item
order and deleted children. No retroactive grouping or album sending.
Tests use independently encoded association fields, reopen the store,
replay each child and check access through its original media selector.
