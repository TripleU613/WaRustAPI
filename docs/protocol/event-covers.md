# Receiving event cover images

**Confirmed static, APK 2.26.43.72**, build 264307238
([manifest](apk/2.26.43.72-covers/manifest.json)).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) field 85 is eventCoverImage.
[F44.A0U](apk/2.26.43.72-covers/F44.A0U.txt) at 1d2c..1d58 labels
the DXv object event_cover_image. [A0D](apk/2.26.43.72-covers/F44-A0D.txt)
delegates to [A0E](apk/2.26.43.72-covers/F44-A0E.txt). Its presence
test and [DBc.A0x](apk/2.26.43.72-covers/DBc-A0x.txt) establish that
[DXv field 1](apk/2.26.43.72-covers/wrapper.txt) is a nested DiW.
[F3w.A04](apk/2.26.43.72-covers/F3w-A04.txt) at 02f2..0312 recognizes
the wrapper separately. [F3d.A0B](apk/2.26.43.72-covers/F3d.A0B.txt)
at 0622..063e reads and rewrites that field.

**Inferred local policy.** Accept a single ordinary image (DiW field 3)
inside precisely one wrapper. Permit one context field 35 on each DiW.
Reject mixed and duplicate roots, nested covers, other media and view-once
markers. No parent association follows from DXv alone. The optional quote
is a normal message reference. [Invitations](calendar.md) carry their
own thumbnail and handle.

**Implemented offline.** The journal and media selector resolve the same
borrowed image payload. The sealed selector binds to the original inbox
key, including synchronized copies. Caption, quote and expiration come
from the inner image. Existing media validation and retrieval apply.
No new route, upload or automatic download is enabled.

Regression fixtures check malformed and mixed wrappers, synchronized
copies and chat clearing. An encrypted cached image survives reopening
with one journal entry. Retrieval rechecks the source even when cached.
A view-once replacement, expiration without a usable timestamp or a
nested wrapper invalidates the selector.

**Unknown** are live wrapper shapes, handset rendering, actual remote
download and the relationship to subsequent calendar updates.
