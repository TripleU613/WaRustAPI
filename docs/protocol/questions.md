# Android text questions

**Confirmed in build 2.26.43.72.** [DiW fields](apk/2.26.43.72-contact-cards/fields.txt)
identify questionMessage as 101. [DXv.dynamicMethod](apk/2.26.43.72-wrapped-media/DXv-dynamicMethod.txt)
places the nested message at 1. [FQp.C9P](apk/2.26.43.72-questions/FQp-C9P.txt)
saves the built message, clears the builder and writes the question wrapper.
[FQH.C9d](apk/2.26.43.72-questions/FQH-C9d.txt) checks setting 0x4411, then
examines the nested extended text and conversation presence bits at 005c
through 0084. Selector 22 goes to FQH.A00, which reads setting 0x3b8e.
The accepted branch at 0122..0150 passes the inner message to F2D.A05 and
the usual reader. See [method index](apk/2.26.43.72-questions/targets.json).

**Inferred Rust policy.** The private event retains a Question label and
uses the existing text decoder for the body, presentation, quote and expiry.
The quote stores a message reference only. The outer authenticated chat,
sender, ID and timestamp remain authoritative. An expiration without a
usable timestamp or a past deadline keeps the event opaque. For the wrapped form, only a single
wrapper around a single text root is eligible, with optional message context
at each message level. Malformed, mixed and nested wrappers stay opaque.
The literal aa 06 05 0a 03 0a 01 3f represents a one-character question.

**Unknown.** Live rollout, effective selector list and native UI behavior.
Tests use offline direct, group and encrypted own-device fixtures. See [offline encoding](#question-and-reply-encoding) for supported
inner types. Transmission is outstanding.

## Replies and answers

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-question-answers/targets.json).
FQG.C9d 0038..00b6 reads field 106 through DXv, checks extended text or
conversation, and delegates to the ordinary reader under selector 0 of
setting 0x47d9 and gate 0x4411. FQq.C9P writes this wrapper.

[FP0.A01](apk/2.26.43.72-rsvp/reader.txt) handles two separate messages.
At 00bc..0148 the status answer (105, DbH) uses EJl.A00. At 014e..021c
the question response (107, DbD) checks the text and key directly.
Both dynamicMethod descriptors use DBg.A1F for key (1) and text (2).
B1x.A00 checks Java string length so whitespace counts. EG0.A00 requires
nonempty ID and remote fields and a remote accepted by 2L6.A0j.

**Inferred projection.** Following DxC.A00 in the location bundle, use
the authenticated envelope chat except for the status singleton. Own copies
keep the key's fromMe value. Incoming answers interpret it from the author's
perspective and account for a named third member in a group. Rust accepts
bare chat addresses supported by ChatId. A participant is a separate
unverified claim. The reference never selects a device or changes a stored
parent. Wrapped replies use the existing text quote and expiry checks.

**Unknown.** Runtime selectors, unusual broadcast and alias attribution,
parent existence and live delivery. Offline tests cover malformed keys,
group attribution, status references, quote handling and encrypted copies.

## Media attachments

**Confirmed in Android 2.26.43.72.** [F44.A0U presence checks](apk/2.26.43.72-question-media/presence.txt)
associate the masks below with the [DiW fields](apk/2.26.43.72-contact-cards/fields.txt).
[Question reader FQH.C9d](apk/2.26.43.72-questions/FQH-C9d.txt) and
[reply reader FQG.C9d](apk/2.26.43.72-question-answers/FQG-C9d.txt) use
the same masks before dispatching the nested message to the usual reader.
DiW.A0H tests bitField0_ mask 0x100.

| Inner type | Field | Presence word and mask | Question selector | Reply selector |
|---|---:|---|---:|---:|
| Image | 3 | 0 / 0x4 | 23 | 1 |
| Video | 9 | 0 / 0x100 | 24 | 3 |
| Audio | 8 | 0 / 0x80 | 2 | 2 |
| Video note | 66 | 1 / 0x200000 | 81 | 81 |

FQH.A00 reads 0x3b8e for image and video. FGj.A02 uses 0x6934 for
audio and video notes. FQG uses 0x47d9 and 0x6935 respectively.

**Inferred local policy.** Accept one supported attachment inside one
DXv wrapper. Distinct private events preserve the outer role. Quotes,
captions, voice-note and video-note distinctions, media authentication,
expiry and view-once checks follow the existing inner readers. Resolve
the sealed reference against the original checkpoint after reopening.
A removed source, mixed roots or another wrapper cannot supply a file.

**Unknown.** Effective selector lists, live availability by chat type
and sending. The tests use local synthetic encrypted fixtures.

## Context flag

**Confirmed, Android 2.26.43.72.** DiB.dynamicMethod assigns boolean
[isQuestion](apk/2.26.43.72-spoilers/status-context.txt) to field 63
with presence bit 41. The [field scan](apk/2.26.43.72-questions/question-context-refs.txt)
finds two accesses. [F2g.A05 excerpt](apk/2.26.43.72-questions/context-reader.txt)
checks bitField1 mask 0x200 and the value, then constructs 8Q9(0,true,0).
[6q6.A01](apk/2.26.43.72-questions/question-set.txt) sets 0x10000000
and stores the object. [F2d.A05 excerpt](apk/2.26.43.72-questions/context-writer.txt)
calls [6q6.A00](apk/2.26.43.72-questions/question-read.txt) and writes
the flag when that object exists. Reproduce the field scan with xtask
apk-field-refs on class LX/DiB; field isQuestion_ type Z. The reader
then handles the spoiler independently.

**Inferred and tested offline.** A true marker on ordinary extended text
or an image, audio, video or video note selects the existing question
event. A false or missing marker leaves ordinary content unchanged.
Explicit reply wrappers retain their role. Conflicting event covers and
poll option wrappers stay opaque. The event schema has one
content type, so a simultaneous spoiler takes priority over a visible
question. The private text retains its style, reply reference and expiry.
Question media uses the original sealed attachment selector. Tests cover
direct, group and synchronized text, cached image retrieval after restart,
video notes, explicit replies and concealment.

**Unknown.** Which clients send the marker alone, live eligibility for
each carrier, and native display of combined flags. No automatic reply
or outgoing context writer is enabled.

## Quoted question pairs

**Confirmed in Android 2.26.43.72.** [DiB](apk/2.26.43.72-spoilers/status-context.txt)
field 68 is questionReplyQuotedMessage. [Dd6](apk/2.26.43.72-question-answers/pair-fields.txt)
contains optional int32 serverQuestionId (1), quotedQuestion (2) and
quotedResponse (3). The last two are separate DiW messages.
[F2g.A05 excerpt](apk/2.26.43.72-question-answers/pair-reader.txt) 2a40..2bda
uses the ordinary reader and checks question metadata via 6q6.A02.
It selects Ase or A0m for the prompt, accepts the response as DwZ,
and stores the pair via DDw.A01. FP0.A01 016e..0216 creates DwZ from
field 107 after checking the key and nonempty response. DBd.A1B widens
the signed ID when present. [F2d.A05 excerpt](apk/2.26.43.72-question-answers/pair-writer.txt)
shows the two separate serializations and the presence bit for the ID.

**Inferred, offline.** The Rust reader accepts extended text and supported
image, video, video note and audio carriers, including field 106 replies.
A single question wrapper or the question context flag qualifies a prompt.
The snapshot records only text or caption, media category, response and
optional ID. A video note uses the Video category. There is no download,
chat selection, or parent lookup from these claims. Ineligible nested
content drops only the snapshot. Tests cover zero versus missing ID,
ordinary reply attribution, redaction, private serialization, cached image
replies after reopening, nested wrappers, spoilers, expiry and view-once.

**Unknown.** Live eligibility, exact native handling of malformed nested
messages and display of media-only prompts. See [offline encoding](#question-and-reply-encoding).

## Answer writers and newsletter responses

**Confirmed, Android 2.26.43.72 static.** A search for writes to DiW
fields 105 and 107 finds [DWP.A0k](apk/2.26.43.72-answer-writers/attach.txt)
and [Djd.AET](apk/2.26.43.72-answer-writers/response.txt) respectively.
[FWq.AEW](apk/2.26.43.72-answer-writers/writer.txt) 0010–001c rejects
empty text. At 0074–00aa it delegates the key to Ele.A02, sets DbH.key,
calls [DVU.A00](apk/2.26.43.72-answer-writers/text.txt) for DbH.text
and attaches field 105. [Dje.AET](apk/2.26.43.72-answer-writers/answer.txt)
00b2–00ec writes the same pair via EfE.A01. See the
[resolved key setters](status-interactions.md#sticker-interaction-writer).

Djd.AET 003a–0068 checks DwZ.A01. True creates a fresh DbH builder
and supplies only text to field 105. False takes the DbD path, sets
the resolved key at 00ea, text at 011c and field 107 at 013a.
[Dx8.AHO](apk/2.26.43.72-answer-writers/copy.txt) preserves the flag.
The other write to DwZ.A01 occurs in [7Og.A00](apk/2.26.43.72-answer-writers/newsletter.txt)
017c–0182 inside the newsletter status response job. At 00b2–00e6
that reader checks field 105 and [nonzero Java length](apk/2.26.43.72-video-links/length.txt).
At 0152–015a it copies the parent server ID from the job to 1eq.A02.
The 8Q8 constructor receives a separate string at 015e. It does not need DbH.key to extract the answer text.

The ordinary [EJl.A00 reader](apk/2.26.43.72-question-answers/EJl-A00-question.txt)
002a–0042 substitutes a default key if absent. That key lacks the ID
and remote required by [EG0.A00](apk/2.26.43.72-question-answers/EG0-A00-question.txt).
This explains why the keyless form stays outside the ordinary inbox.

**Inferred Rust mapping.** AnswerTarget selects the three content shapes
explicitly. The caller supplies already resolved identities for keyed
answers. The newsletter reader only extracts private text. Its local
65536-byte bound and single-root rule allow optional message context
and reject mixed or repeated roots. No author or parent is inferred.

**Verified offline.** The question answer tests check literal bytes,
whitespace, Unicode, both directions, participant preservation, malformed
and oversized input, and rejection of keyless answers in direct and group
inboxes. **Unknown.** Runtime writer selection, the optional outer context
branch at FWq.AEW 00aa–00cc, live delivery and newsletter job integration
remain outside the tested content path.

## Newsletter response pages

**Confirmed, Android 2.26.43.72 static.** [7On constructor](apk/2.26.43.72-newsletter-page/page.txt)
0032–0132 reads the result ID, newsletter from address and question_responses
server_id and status type. At 0132–0174 the parser selects 8TV case 42
for question_response children, passing zero and 300 to
[8B6.A0M](apk/2.26.43.72-newsletter-page/list.txt). That method adds only
nonnull parses before comparing the count against the bounds.

[8TV.ABJ](apk/2.26.43.72-newsletter-page/row.txt) 01fa–056e reads
status.id, t, is_sender and server_id, then plaintext, type and meta.
At 0326–0356 the status server ID uses the same 99 through 0x7fffe4a7
bounds as [8B6.A06](apk/2.26.43.72-newsletter-validation/server.txt).
The [minimum](apk/2.26.43.72-newsletter-page/time_min.txt) and
[maximum](apk/2.26.43.72-newsletter-page/time_max.txt) for seconds are
0x5e0c5180 and 0xf486c780. [8B9.A0L](apk/2.26.43.72-newsletter-page/type.txt)
requires text. [8B9.A02](apk/2.26.43.72-newsletter-page/body.txt) passes
a 1 MiB ceiling for plaintext. At 03ac–0424 the meta interaction type
is question_response and response_server_id has a 1–128 string length
bound. [8B6.A0J](apk/2.26.43.72-newsletter-validation/validate.txt)
0124–0184 counts Java UTF-16 units.

[8B9.A0Q](apk/2.26.43.72-newsletter-page/sender.txt) reads sender.lid,
notify_name and picture.direct_path with 1024 and 4096 upper bounds
for the two strings. [7Nf](apk/2.26.43.72-newsletter-validation/sender.txt)
stores those strings in A03 and A04. [8B9.A0C](apk/2.26.43.72-newsletter-page/flags.txt)
and the [7Nj constructor](apk/2.26.43.72-newsletter-validation/flags.txt)
map replied and starred children to A01 and A02. The
[single-child check](apk/2.26.43.72-newsletter-page/single.txt) uses one
as both minimum and maximum.

[7Og.A00](apk/2.26.43.72-answer-writers/newsletter.txt) 0060–00e6
requires the response server ID and nonempty field 105 text, compares
is_sender with literal true and converts seconds to milliseconds.
It stores the job's questionStatusServerId separately at 0152–015a.
At 0182–01c6 only [REPLIED](apk/2.26.43.72-newsletter-answers/filters.txt)
forces a true flag. [81P](apk/2.26.43.72-newsletter-answers/data.txt)
names the two flags and response server ID. The callback at 0208–0216
gets the valid rows in order and the job's isNextPage value.

**Inferred Rust mapping.** The caller supplies the expected job context
and an already decoded IQ. Rust also checks the expected newsletter and
parent, bounds raw response children before decoding, and uses the local
65536-byte text envelope limit. Invalid rows increment skipped. The
projection retains the sender hint and name without contact resolution.
A nonempty picture path becomes a boolean. No picture path is retained.
The next-page flag identifies this request and says nothing about the
availability of a following page.

**Verified offline.** Synthetic binary codec round trips, malformed
sibling recovery, anonymous sender, marker and filter combinations,
UTF-16 boundaries, ambiguous status children, mismatched job context,
300/301 rows and debug redaction. **Unknown.** Live fetch and display,
contact matching and device behavior on malformed optional attributes.

## Question and reply encoding

**Confirmed, Android 2.26.43.72 static.** [FQp.C9P](apk/2.26.43.72-question-pair-writer/prompt.txt)
and [FQq.C9P](apk/2.26.43.72-question-pair-writer/reply.txt) wrap the
current message after saving it and clearing the builder. The latter checks
[DDw.A00](apk/2.26.43.72-question-pair-writer/lookup.txt) for FMz before
using DiW.106. Questions use DiW.101. Both use [DXv.1](apk/2.26.43.72-question-pair-writer/wrapper.txt).

[FMz construction](apk/2.26.43.72-question-pair-writer/pair.txt) assigns
the original to A00, nullable Long to A02 and response text to A04.
[F2d.A05](apk/2.26.43.72-question-answers/pair-writer.txt) 11a2–11be
takes the target key from the original and the response text from A04.
Two separate calls at 11c2–11ce serialize these messages. The writer
attaches them to [Dd6](apk/2.26.43.72-question-pair-writer/fields.txt)
at 11e6 and 120e. At 121e–1244 a null ID clears bit zero and the value.
For a present ID, 13ba–13de calls Number.intValue and sets bit zero.
Thus a present zero differs from absence and a long narrows to signed
32 bits. The pair occupies field 68 in the outer context.

**Inferred Rust mapping.** The caller supplies encoded content and a
resolved prompt key. The writer uses the [ordinary response](#answer-writers-and-newsletter-responses)
for the nested answer. It promotes a plain text reply to extended text
to provide a context slot. Existing ordinary reply fields survive the
addition of the pair. Supplied question and carrier bytes may contain
private media data. Neither function retrieves a parent or a file.
The 65536-byte bound applies to the complete result. A mixed root,
recursive pair, duplicate question, spoiler or expiry flag, nonzero expiry,
spoiler or view-once marker fails local eligibility. The inbox uses the
same prompt rules and drops an ineligible snapshot independently.

**Verified offline.** The question pair tests compare literal wrapper and
answer bytes, ordinary target preservation, direct and group projection,
absent, zero, negative and overflowing IDs, image captions, context
insertion on four media shapes and rejection of conflicting spoiler
flags. Generated question and reply images also pass the encrypted
store reopen and source checks, retaining caption, forwarding and selection.
Synthetic fixtures do not verify file validity. **Unknown.** Runtime eligibility, address substitution, live
transmission and presentation on a handset.

## Saved question pair cleanup

**Confirmed in Android 2.26.43.72.** The [pair writer](apk/2.26.43.72-question-answers/pair-writer.txt)
at 11c2..125e places two separately encoded messages inside DiB.68.
Cleaning the ordinary quote at DiB.3 alone leaves both children untouched.

**Inferred Rust policy.** When projecting saved text and media replies,
apply the same snapshot rules to both children, charging one level of
the existing eight-level budget for each descent. Keep a present zero ID
distinct from absence. Drop an incomplete, ambiguous or unsupported pair
as a unit so a response cannot be attributed to the wrong prompt.
The offline fixture uses image URLs in both positions to exercise cleanup.
**Unknown** whether Android accepts that combination or cleans it identically.
