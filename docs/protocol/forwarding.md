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
origin overrides and live rendering remain unverified. The later reshare
adjustment at 26ba..26fa and outgoing forwarding are outside this reader.
