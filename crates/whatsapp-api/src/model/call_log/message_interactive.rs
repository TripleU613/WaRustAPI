//! Android 2.26.43.72 interactive reminder caption dispatch.
use super::ReminderInteractiveCaption;

/// Local CVN/CDC fields for an im_a2ui choices payload only.
#[derive(Default, Clone, Copy)]
pub struct ReminderChoices<'a> {
    /// CVN.A01.
    pub summary: Option<&'a str>,
    /// CDC.A02.
    pub description: Option<&'a str>,
    /// 18U.A0l == 2 or message flag 0x800000 (B20.A1T).
    pub prefer_description: bool,
}

/// Local inputs for 1aj.A00. All fields are private message data.
/// Supply only values belonging to this interactive object.
#[derive(Default)]
pub struct ReminderInteractive<'a> {
    /// CVV.A00 type number, distinct from the outer message kind.
    pub kind: i32,
    /// CVU.A04, if the flow exists.
    pub subtype: Option<i32>,
    /// CVV.A00() returns the first action name.
    pub action: &'a str,
    /// COR.A0G, CVV.A0I and CVV.A0J.
    pub parts: ReminderInteractiveCaption<'a>,
    /// Enabled local setting IDs.
    pub enabled: &'a [u32],
    /// First Chc or BW7 key type and value from CVK.A08.
    pub first_key: Option<(&'a str, &'a str)>,
    /// CV4.A0U is upr.
    pub upr: bool,
    /// Local CJA.A00 result.
    pub region: Option<&'a str>,
    /// CV4.A04 formatted amount only when CV4.A0K is absent and CUG.A01 nonzero.
    pub amount: Option<&'a str>,
    /// Local CV4 amount when available. Explicit amount text wins.
    pub raw_amount: Option<super::ReminderAmount<'a>>,
    /// COZ label for the current review_order, payment_status or payment_method.
    pub checkout_label: Option<&'a str>,
    /// COZ map key after parsing. Use pending for an absent payment_status
    /// inside a present parameters object. None means no key.
    pub checkout_key: Option<&'a str>,
    /// CJC.A00 selects the shorter order labels.
    pub short_labels: bool,
    /// Setting 0x109c buyer_ed_order_message_content_update_enabled == 1.
    pub updated_labels: bool,
    /// Parsed order.status from CPT.A06.
    pub order_status: Option<&'a str>,
    /// CPT.A0A reference_id from present parameters.
    pub reference: Option<&'a str>,
    /// PaymentReminderInfo.A0C. None means no info, Some(None) uses the resource.
    pub reminder: Option<Option<&'a str>>,
    /// Optional im_a2ui choices data.
    pub choices: Option<ReminderChoices<'a>>,
}
impl std::fmt::Debug for ReminderInteractive<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderInteractive([redacted])")
    }
}
impl std::fmt::Debug for ReminderChoices<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderChoices([redacted])")
    }
}

// 01i.A0B removes nulls but preserves empty fields before StringUtils.A06.
fn pair(a: Option<&str>, b: Option<&str>, separator: &str) -> String {
    [a, b]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(separator)
}

impl ReminderInteractive<'_> {
    // Outer None delegates unsupported types. Inner None means Cr0.Avq
    // returned null, so Cqs can still consult its ordinary caption.
    pub(super) fn resolve(&self) -> Option<Option<String>> {
        let base = || self.parts.compose();
        // 1aj.A00 packed switch at 0008. Type 4 and unknown types throw.
        let value = match self.kind {
            1 | 2 | 6 => base(),
            3 if self.action == "split_payment" => "Asked to split a payment".into(), // BWZ 0x7f12469f
            3 if self.upr => {
                if self.region.is_some_and(|s| s.eq_ignore_ascii_case("ID")) {
                    "Account details".into() // BWd.A00 0x7f124f29
                } else {
                    "Payment request".into()
                }
            } // 0x7f124f9d
            3 => self
                .amount
                .map(str::to_owned)
                .or_else(|| self.raw_amount.and_then(super::ReminderAmount::format_en))
                .unwrap_or_else(base),
            5 | 9 => self.flow(),
            7 => return Some(self.enabled.contains(&0x123c).then(base)), // BWa.A0L
            10 => self.key_label().unwrap_or_else(base),
            _ => return None,
        };
        Some(Some(value))
    }

    fn key_label(&self) -> Option<String> {
        let (kind, value) = self.first_key?;
        if value.is_empty() {
            return None;
        }
        // CP3.A01/A05/A06, resources 0x7f123459..0x7f12345d.
        let label = match kind {
            "CPF" | "CNPJ" | "EVP" => kind,
            "PHONE" => "Phone no",
            "EMAIL" => "Email",
            _ => return None,
        };
        let value = if kind == "PHONE" {
            value.strip_prefix("+55").unwrap_or(value)
        } else {
            value
        };
        Some(format!("{label}: {value}"))
    }

    fn flow(&self) -> String {
        // 1aj.A00 009a..02f2 checks call permission before flow subtype.
        match self.action {
            "call_permission_request" => "Call request".into(), // 298 0x7f1207de
            _ if matches!(self.subtype, Some(2 | 3 | 5)) => self.native(),
            "order_status" => self.order(),
            "payment_reminder" => {
                // BWj.A0R resource 0x7f12353a and final LF substitution.
                let title = self.reminder.map(|t| t.unwrap_or("Payment due"));
                pair(title, self.parts.body, " ").replace('\n', " ")
            }
            "account_authentication_request" => ReminderInteractiveCaption {
                header: Some("Verify it’s you with a passkey"), // 296.A0G 0x7f1223b2
                ..self.parts
            }
            .compose(),
            _ => self.native(),
        }
    }

    fn native(&self) -> String {
        // BWc.A0L redirects these actions to A0J and B3u.A0I.
        if matches!(
            self.action,
            "review_order" | "payment_method" | "payment_status"
        ) {
            let generated = self
                .checkout_label
                .is_none()
                .then(|| self.checkout())
                .flatten();
            let label = self.checkout_label.or(generated.as_deref());
            return pair(
                label,
                self.parts.body.filter(|s| label.is_none() || !s.is_empty()),
                "\n",
            );
        }
        let base = self.parts.compose();
        if !base.is_empty() {
            return base;
        }
        // BWc.A00 0026..00dc. A missing CDC description falls back to
        // the summary. An explicitly empty description does not.
        if let Some(data) = self.choices
            && self.enabled.contains(&0x61ef)
            && self.enabled.contains(&0x8bde)
        {
            if (data.prefer_description || !self.enabled.contains(&0x8614))
                && let Some(s) = data.description
            {
                return s.into();
            }
            if let Some(s) = data.summary.filter(|s| !s.is_empty()) {
                return s.into();
            }
        }
        base
    }

    // COZ.A01 and A00 select maps initialized by COZ.<clinit>.
    fn checkout(&self) -> Option<String> {
        let key = self.checkout_key?;
        if self.action == "review_order" {
            // 0x7f12316f..0x7f123180, paired long and short resources.
            let value = match key {
                "pending" => "pending",
                "processing" => "processing",
                "completed" => "complete",
                "canceled" => "canceled",
                "partially_shipped" => "partially shipped",
                "shipped" => "shipped",
                "payment_requested" => "payment requested",
                "preparing_to_ship" => "preparing to ship",
                "delivered" => "delivered",
                _ => return None,
            };
            let prefix = if self.short_labels { "" } else { "Order " };
            return Some(format!("Status: {prefix}{value}"));
        }
        // B3u.A0I uses only the A00/A01 tables for payment_status.
        // COZ.A00 can additionally use A02 for payment_method.
        Some(match key{
            "payment_instruction"=>"Paying outside WhatsApp", // 0x7f12315a
            "pix"=>"Buyer confirmed payment.\n\nSeller needs to mark that the order was paid and update its status.", // 0x7f123156
            "confirm" if self.action=="payment_method" && self.short_labels=>"Confirmed and ready to be fulfilled.", // 0x7f123159
            "confirm" if self.updated_labels=>"Order is confirmed and ready to be fulfilled.", // 0x7f123158
            "confirm"=>"Order confirmed", // 0x7f123157
            "captured"=>"Payment: Paid", // 0x7f123160
            "pending"=>"Payment: Unpaid", // 0x7f123161
            _=>return None,
        }.into())
    }

    fn order(&self) -> String {
        // CPT.<clinit> and A03, 0x7f123fb1..0x7f123fbd. Completed and
        // delivered append 0x7f123403 via 3q6.A0i.
        let status = match self
            .order_status
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "confirmed" => Some("Order confirmed"),
            "shipped" => Some("Order shipped"),
            "partially_shipped" => Some("Order partially shipped"),
            "processing" => Some("Order processing"),
            "delayed" => Some("Order delayed"),
            "out_for_delivery" => Some("Order out for delivery"),
            "completed" => Some("Order completed🎉"),
            "failed" => Some("Order failed"),
            "canceled" => Some("Order canceled"),
            "delivered" => Some("Order delivered🎉"),
            "refunded" => Some("Order refunded"),
            _ => None,
        };
        // BWk.A0J 0020..00a8 and 0x7f12316c.
        let id = self
            .reference
            .filter(|_| !self.enabled.contains(&0x401c))
            .map(|s| format!("Order #{s}"));
        let body = match (id, self.parts.body) {
            (Some(id), Some(s)) if !s.is_empty() => Some(format!("{id}\n{s}")),
            (Some(id), _) => Some(id),
            (None, s) => s.map(str::to_owned),
        };
        pair(status, body.as_deref(), "\n")
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ReminderCandidate, ReminderDetail, ReminderFormatter, ReminderRenderInputs,
    };
    use super::*;

    fn render(s: &ReminderInteractive<'_>, kind: i32) -> Option<String> {
        let renderer = ReminderFormatter::for_kind(kind).renderer()?;
        let candidate = renderer.candidate_en(
            false,
            ReminderRenderInputs {
                detail: Some(ReminderDetail::InteractiveSource(s)),
                text: Some("fallback"),
                ..Default::default()
            },
        )?;
        let ReminderCandidate::Text(text) = candidate else {
            panic!()
        };
        Some(text)
    }

    fn source() -> ReminderInteractive<'static> {
        ReminderInteractive {
            kind: 5,
            parts: ReminderInteractiveCaption {
                header: Some("H"),
                body: Some("B"),
                footer: Some("F"),
            },
            ..Default::default()
        }
    }

    #[test]
    fn type_switch_and_gif_null_fallback() {
        let mut s = source();
        for k in [0, 4, 8, 11, -1] {
            s.kind = k;
            assert_eq!(render(&s, 45), None);
        }
        for k in [1, 2, 3, 5, 6, 9, 10] {
            s.kind = k;
            assert_eq!(render(&s, 45).as_deref(), Some("H B F"));
        }
        s.kind = 7;
        assert_eq!(render(&s, 111).unwrap(), "👾 fallback");
        s.enabled = &[0x123c];
        assert_eq!(render(&s, 111).unwrap(), "👾 H B F");
        s.parts = Default::default();
        assert_eq!(render(&s, 111).unwrap(), "👾 GIF");
    }

    #[test]
    fn action_and_subtype_priority() {
        let mut s = source();
        s.action = "account_authentication_request";
        assert_eq!(
            render(&s, 45).unwrap(),
            "Verify it’s you with a passkey B F"
        );
        s.action = "order_status";
        s.order_status = Some("CoMpLeTeD");
        s.reference = Some("test");
        assert_eq!(render(&s, 45).unwrap(), "Order completed🎉\nOrder #test\nB");
        s.enabled = &[0x401c];
        assert_eq!(render(&s, 45).unwrap(), "Order completed🎉\nB");
        for t in [2, 3, 5] {
            s.subtype = Some(t);
            s.action = "order_status";
            assert_eq!(render(&s, 45).unwrap(), "H B F");
            s.action = "call_permission_request";
            assert_eq!(render(&s, 45).unwrap(), "Call request");
        }
    }

    #[test]
    fn reminder_joins_only_present_fields() {
        let mut s = source();
        s.kind = 9;
        s.action = "payment_reminder";
        s.parts.body = Some("a\nb");
        assert_eq!(render(&s, 45).unwrap(), "a b");
        s.reminder = Some(None);
        assert_eq!(render(&s, 45).unwrap(), "Payment due a b");
        s.reminder = Some(Some(""));
        assert_eq!(render(&s, 45).unwrap(), " a b");
        s.action = "review_order";
        s.checkout_label = Some("Review");
        assert_eq!(render(&s, 45).unwrap(), "Review\na\nb");
    }

    #[test]
    fn payment_key_and_label_fallbacks() {
        let mut s = source();
        s.kind = 10;
        s.first_key = Some(("PHONE", "+55+55test"));
        assert_eq!(render(&s, 45).unwrap(), "Phone no: +55test");
        assert!(!format!("{s:?}").contains("test"));
        s.first_key = Some(("EMAIL", ""));
        assert_eq!(render(&s, 45).unwrap(), "H B F");
        s.kind = 3;
        s.amount = Some("amount");
        assert_eq!(render(&s, 45).unwrap(), "amount");
        s.upr = true;
        assert_eq!(render(&s, 45).unwrap(), "Payment request");
        s.region = Some("id");
        assert_eq!(render(&s, 45).unwrap(), "Account details");
        s.action = "split_payment";
        assert_eq!(render(&s, 45).unwrap(), "Asked to split a payment");
    }

    #[test]
    fn choice_summary_only_when_base_empty() {
        let mut s = source();
        s.choices = Some(ReminderChoices {
            summary: Some("summary"),
            description: Some("description"),
            prefer_description: false,
        });
        s.enabled = &[0x61ef, 0x8bde, 0x8614];
        assert_eq!(render(&s, 45).unwrap(), "H B F");
        s.parts = Default::default();
        assert_eq!(render(&s, 45).unwrap(), "summary");
        s.choices.as_mut().unwrap().prefer_description = true;
        assert_eq!(render(&s, 45).unwrap(), "description");
        s.enabled = &[0x61ef];
        assert_eq!(render(&s, 45).unwrap(), "");
    }

    #[test]
    fn checkout_tables_and_unknown_values() {
        let mut s = source();
        s.action = "review_order";
        s.checkout_key = Some("completed");
        assert_eq!(render(&s, 45).unwrap(), "Status: Order complete\nB");
        s.short_labels = true;
        assert_eq!(render(&s, 45).unwrap(), "Status: complete\nB");
        s.checkout_key = Some("other");
        assert_eq!(render(&s, 45).unwrap(), "B");
        s.action = "payment_method";
        s.checkout_key = Some("confirm");
        assert_eq!(
            render(&s, 45).unwrap(),
            "Confirmed and ready to be fulfilled.\nB"
        );
        s.action = "payment_status";
        assert_eq!(render(&s, 45).unwrap(), "Order confirmed\nB");
        s.updated_labels = true;
        assert_eq!(
            render(&s, 45).unwrap(),
            "Order is confirmed and ready to be fulfilled.\nB"
        );
    }
}
