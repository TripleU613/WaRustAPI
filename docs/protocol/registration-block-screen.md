# Android registration block screen

**Observed on December 10, 2026.** The official APK on a Pixel 9a first returned
to number entry after confirmation. The proxy recorded a connection to
`www.recaptcha.net:443`, and Android logged a bind to the Google Play Services
reCAPTCHA service. No registration response was visible in that capture.
WaRustAPI then sent one SMS request for the same number using the verified
comparison build. It received HTTP 200 and the recognized reason `blocked`,
with no retry time. A later confirmation in the official app, with the proxy
off, opened `CustomRegistrationBlockActivity`, showed “Login not available
right now” and offered Contact Us. The screen supplied no wait interval.

**Confirmed in APK 2.26.43.72**, SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
`VerifyPhoneNumber.A5n` reads the optional `HLi` payload at `07c0`, logs
`onVerifyGenericCodeErrorBlocked` at `07c4`, and records
`server-send-blocked` at `07ea..07f8`. With an `HLi` payload it calls
`14W.A09` at `0810` and starts the resulting activity at `0818`.
`14W.A09` selects `CustomRegistrationBlockActivity` at `0012` and
copies its title and body at `002e..0048`. The activity's `onCreate`
reads the title and body from its intent at `006a..0092`. Another branch
in `A5n` can open the same screen at `0394`.

**Inferred.** The official screen is consistent with an explicit registration
refusal. The same-number Rust result independently confirms that the server
refused that Rust request. The official response body and the server's reason
for selecting the refusal remain **unknown**. The earlier reCAPTCHA connection
does not identify the cause. WhatsApp's Help Center identifies
this exact screen as a temporary registration hold and lists security or a
terms violation as possible reasons. It also says an early retry can restart
the waiting period. The observed screen gave no end time.
[WhatsApp Help Center](https://faq.whatsapp.com/1081991807340123?helpref=faq_content)

**Implemented.** The CLI still preserves the saved blocked state. For the
recognized `blocked` response, the JSON step output and redacted saved-attempt
views add `registration_block` with the reason, HTTP status and
`not_before_unix_ms`. Unknown values are null. This includes the existing
loopback signup status route. Other refusal reasons retain their original
representation. The CLI prints the explicit block in plain output.
