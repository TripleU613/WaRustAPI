# Added poll options

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-poll-add/targets.json).
DiW field 121 carries DdN. Its dynamicMethod lists the DiT creation key
(1), Db9 choice (2) and metadata (3). FOw.CR7 checks setting 0x649e and
requires the key and choice. It checks the name with 0Cf.A0q and Java
length (2500 UTF-16 units), ignoring a blank supplied hash. At 00f2 it
passes the original name to 18c.A00, which hashes bytes in 08u.A0E
(UTF-8 in its class initializer) with SHA-256 and applies Android Base64
flag 2. The two hash sources are independent. At 0124 the reader passes
the creation key to Ezp.A02 for association.

**Inferred local policy.** Rust keeps the digest bytes before Base64 and
the sender hash separately. Resolve the key relative to the authenticated
actor and chat, using the same saved-parent lookup as event responses.
Require explicit permission to add options, fewer than twelve originals
and a label distinct after trimming. Disappearing, image and quiz
parents are excluded. A private PollOptionAdded event records a proposal.
Replay of the same journal key is idempotent. Separate messages proposing
the same label remain separate claims and leave voting state unchanged.

**Unknown.** Live rollout, Android's final merge and missing-clock behavior, and
how ballots reference additional choices. No live validation or send path.

## Proposal deadlines

**Confirmed, Android 2.26.43.72.** [FQZ.CxL](apk/2.26.43.72-poll-add-deadline/proposal-deadline.txt)
0004..001c accepts absent 18c.A05 or a supplied timestamp less than or
equal to its value. A later timestamp leads to poll_add_option_past_end_time
at 005c..006c. [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
0388..03de stores explicit zero as a boxed value.
[FZp.CxR](apk/2.26.43.72-poll-add-deadline/proposal-ack.txt) checks the
server acknowledgement separately using [F3D.A05](apk/2.26.43.72-poll-add-deadline/past-end.txt)
0012..0026, which also uses strict greater-than.

**Inferred local mapping.** Direct, group and authenticated own-copy proposal
projection uses the outer stanza time with checked seconds-to-milliseconds
conversion. A missing, negative, malformed or overflowing clock cannot
qualify a timed proposal. Untimed proposals require no clock. The existing
parent and author checks still apply. **Unknown.** Native fallback when
time is absent and live outcomes. No outgoing acknowledgement handling
or modification of ballot totals is implemented by this change.
