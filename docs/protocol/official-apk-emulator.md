# Official APK emulator observation — 2026-11-25

**Observed (live, controlled emulator).** This records the first controlled
official-client run of the APK already used as research input. It is a local
emulator experiment, not a claim about every device or account.

## Artifact and environment

- APK: WhatsApp **2.26.43.72**, SHA-256
  `887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
- Android 13 (`google_apis`, x86_64) AVD named `wa-root`, KVM acceleration,
  user-debug image with `adb root`, writable system overlay and an installed
  mitmproxy CA.
- Host HTTP proxy configured as `10.0.2.2:8081`; system CA hash
  `c8750f0d.0`.
- Packet capture: `tcpdump -i any -s 0` inside the emulator. The pcap remains
  outside Git because it contains unrelated Google/GMS traffic.
- The APK was sideloaded and launched normally. No app files were modified.

## Observed UI sequence

1. First launch displayed a **custom-ROM warning**:
   "You have a custom ROM installed. Custom ROMs can cause problems with
   WhatsApp Messenger and are unsupported by our customer service team."
   Continuing was possible, so the warning is not a hard launch gate.
2. EULA, notification permission and the Google phone-number hint sheet were
   completed.
3. The previously registered `+1` number was entered in the official client.
   Its phone field formatted the number and enabled **Next**.
4. The official client did not show an OTP or registration flow. It opened
   `com.whatsapp.userban.ui.BanAppealActivity` with:
   **"This account can't use WhatsApp"**
   and the explanation:
   "Some activity on your account may not have followed our Terms of Service."
5. No message could be sent from this account in the official client.

This independently confirms an account/review restriction for that number. It
does not identify which earlier client action, number property, source change
or account signal caused it.

### Request review

**Observed (live):** pressing **Request review** opened a confirmation flow and
the client then displayed:

- **"Account in review"**
- "Review requested: November 25, 2026"
- "Your account activity and device info is being checked..." with a typical
  24-hour result window.

The app's encrypted preference area then contained
`support_ban_appeal_state=IN_REVIEW` and a 216-character
`support_ban_appeal_token` (value withheld). A fresh pcap covering the click
held 407 packets over 13.1 seconds; the only WhatsApp DNS/SNI observed was
`api.whatsapp.net`. The request body was TLS-encrypted, so the exact API path
and field names remain **unknown** pending runtime TLS instrumentation. No
appeal outcome is claimed.

**Implemented offline (2026-11-25):** the initial Noise login refusal path now
persists the first nonempty `appeal_token` from a `failure` response into the
account as `noise_appeal_token` (`source_step=login-failure`). It does not
create a missing account, rejects oversized/empty tokens and never replaces an
existing appeal credential. This matches the official client's persistent
appeal credential visible above and lets the existing `ban-appeal` command use
the token without a historical capture scan.

## Network boundary observed

The emulator pcap contained 4,645 packets over 249.5 seconds (3,050,191 bytes,
SHA-256
`a832a5604a5fa09c9603803b324877c5c7d1a7df28e675d877691fdeb5020c8c`).

WhatsApp-related DNS/SNI names observed:

- `v.whatsapp.net`
- `api.whatsapp.net`
- `static.whatsapp.net`
- `graph.whatsapp.com` (after the ban screen)

TLS handshakes were seen both direct to port 443 and attempted through the
host HTTP proxy. mitmproxy completed only Google/GMS flows; it did **not**
produce a completed WhatsApp HTTP flow. The app therefore either bypassed the
proxy for those connections, rejected the interception certificate, or used a
non-Java/native TLS path. The raw pcap shows endpoint, SNI, byte and timing
metadata only; payloads remain encrypted and are not decoded here.

**Consequent unknown:** the official APK's exact `/v2/...` request bodies,
headers, pinning behavior and server ban reason are not established by this
capture. Full request-body interception still requires runtime instrumentation
(Frida hooks for Java/Cronet/native TLS) and a controlled number that reaches
normal registration.

## Implemented diagnostic

**Implemented offline (2026-11-25):** `accounts status` now reads the retained
login failure code and exposes:

- `login_failure_code`: the saved numeric reason, or null.
- `account_access`: `restricted` for a refused login with code 403,
  `client_version_retired` for 405, `refused_unknown` for another refusal, and
  `unknown` otherwise.

This projects the official-client observation into an actionable CLI/JSON
diagnostic. It grants no retry, does not reset the login checkpoint, and does
not submit an appeal automatically. The 403 class is labelled `restricted`
because the official APK showed its account-review UI for the same saved
account; it is not a server-authenticated statement about why the restriction
occurred.
