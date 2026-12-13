# Forwarding labels

Android 2.26.43.72. [Reader excerpts](apk/2.26.43.72-forwarding/reader.txt)
and [context layout](apk/2.26.43.72-spoilers/status-context.txt).
Reproduce the excerpts with xtask apk-smali and --signatures.

**Confirmed.** F2g.A05 at 1286..14b6 and 1712..174a gates the forwarding
branch on DiB field 22 being present and true. The Math.max call floors
field 21 at one using signed Java int semantics. F2d's writer excerpt at
08c4..08ea pairs the flag with a score. 9bL.forNumber and its initializer
map field 67 values 0 through 5 to unknown, chat, status, channels, Meta AI
and UGC. Rust preserves this wire category before any internal remapping.

**Confirmed.** DiB fields 43, 44 and 56 refer to 9A7, BNs and Dcr.
Their dynamicMethod descriptors identify the channel fields in order
(address, message number, name, type, accessibility text, profile name),
business owner at 1 and bot address at 2. F2g uses -1 for a missing
message number and checks both names against 100 via Jue.A00/A01.
9b8 assigns 1 through 3 to update, update card and link card.

**Inferred compatibility.** Rust reads a single supported message root
and optionally one wrapper. It ignores nested quotes, concealed content
and ambiguous context fields. Missing or invalid optional identities drop
independently. User addresses use the local user-like parser. Channel
addresses require numeric newsletter IDs. Names use Unicode scalar counts.
The label has no effect on authorization or routing. Previously stored
messages deserialize without a label.

**Unknown.** Exact emoji counting, specialized bot addresses, internal
origin overrides and live rendering remain unverified.

## Message features

Android 2.26.43.72. [Descriptor](apk/2.26.43.72-forwarding/features.txt),
[reader](apk/2.26.43.72-forwarding/feature-reader.txt) and
[writer](apk/2.26.43.72-forwarding/feature-writer.txt).

**Confirmed.** xtask apk-proto-fields on DiB.dynamicMethod resolves field
49 to featureEligibilities. The same decoder on 99u.dynamicMethod resolves
1 to cannotBeReactedTo, 2 to cannotBeRanked, 4 to canBeReshared and 5 to
canReceiveMultiReact. F2g.A05 at 267c..2730 checks the feature record
independently of the earlier forwarded flag. True ranking exclusion and
multi-reaction flags set AQc.A0J and A0I respectively. F2d.A05 reads
those fields at 05f2 and 04e0. Its reshare branch writes both the flag
and the score at 0684..0692.

**Confirmed.** When canBeReshared is true, F2g.A05 replaces 18U.A02.
The default at 26ce is zero. For a present score it uses Math.max with
v3, initialized to zero at 2108. The alternate string assignment at 214e
jumps back before initialization. There is no later v3 assignment on the
path into 26e0. This changes the lower bound from one to zero.

**Offline implementation.** Message::effective_forwarding_score reads the
override first. A message may therefore have a score and no forwarding
attribution. Explicit false survives private JSON replay. A malformed
feature submessage leaves valid attribution intact. Existing events lack
the new optional field and retain their previous scores.

**Unknown.** The descriptor confirms cannotBeReactedTo but this reader
does not establish its enforcement. Native UI decisions, outgoing
forwarding and live feature behavior remain unverified.
