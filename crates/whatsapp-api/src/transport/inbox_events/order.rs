//! Android 2.26.43.72 FPg.CR7. See docs/protocol/order-messages.md.
use super::{MessageContent, Node, SharedContext};
use crate::model::{
    jid::Jid,
    menu::{Order, OrderStatus, OrderTotal},
};
use prost::Message;

// DiW.orderMessage and Dhg.dynamicMethod 00d6. Never project token 9.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "38")]
    order: Option<Wire>,
}
#[derive(Message)]
struct Wire {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(int32, tag = "3")]
    item_count: i32,
    #[prost(string, tag = "6")]
    message: String,
    #[prost(string, tag = "7")]
    title: String,
    #[prost(int32, tag = "12")]
    version: i32,
    #[prost(string, tag = "15")]
    catalog_type: String,
    #[prost(bytes = "bytes", tag = "2")]
    thumbnail: bytes::Bytes,
    #[prost(int32, optional, tag = "4")]
    status: Option<i32>,
    #[prost(int32, optional, tag = "5")]
    surface: Option<i32>,
    #[prost(string, tag = "8")]
    seller: String,
    #[prost(int64, tag = "10")]
    amount: i64,
    #[prost(string, tag = "11")]
    currency: String,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
}

fn total(currency: String, amount_1000: i64) -> Option<OrderTotal> {
    // 14T.<init> checks Java UTF-16 length before the US uppercase lookup.
    if currency.encode_utf16().count() != 3 {
        return None;
    }
    // 14U.<clinit> A01 14b0..16b6 and 14T.A00 default.
    let scale = match currency.to_uppercase().as_str() {
        "ADP" | "AFN" | "ALL" | "BIF" | "BYR" | "CLP" | "DJF" | "ESP" | "GNF" | "IQD" | "IRR"
        | "ISK" | "ITL" | "JPY" | "KMF" | "KPW" | "KRW" | "LAK" | "LBP" | "LUF" | "MGA" | "MGF"
        | "MMK" | "MRO" | "PYG" | "RSD" | "RWF" | "SLL" | "SOS" | "STD" | "SYP" | "TMM" | "TRL"
        | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" | "YER" | "ZMK" | "ZWD" => 0,
        "BHD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2u8,
    };
    // CHN.A00 divides toward zero only while 3 - scale is positive.
    let unscaled = amount_1000 / 10_i64.pow(u32::from(3u8.saturating_sub(scale)));
    Some(OrderTotal {
        currency,
        amount_1000,
        unscaled,
        scale,
    })
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if fields.iter().filter(|&&n| n != 35).count() != 1 {
        return None;
    }
    let w = Envelope::decode(payload).ok()?.order?;
    let (quoted, expiry) = w.context.unwrap_or_default().resolve(key, node, own)?;
    // FPg catches 09P at 00d4 and continues without the seller.
    let seller = Jid::parse(&w.seller)
        .ok()
        .filter(|j| j.is_user_like() && !j.is_ad() && j.user.bytes().all(|b| b.is_ascii_digit()))
        .map(|_| w.seller);
    let order = Box::new(Order {
        id: w.id,
        item_count: w.item_count,
        message: w.message,
        title: w.title,
        version: w.version,
        catalog_type: w.catalog_type,
        // EAM.forNumber and FPg.CR7 007e. E9M has only CATALOG.
        status: match w.status {
            Some(2) => OrderStatus::Accepted,
            Some(3) => OrderStatus::Declined,
            _ => OrderStatus::Inquiry,
        },
        status_code: w.status,
        surface_code: w.surface,
        seller,
        total: total(w.currency, w.amount),
        // DBg.A1T delegates to E2EThumbnailValidator.
        thumbnail: w.thumbnail.try_into().ok(),
    });
    Some((MessageContent::Order { order, quoted }, expiry))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    #[test]
    fn order_message_fields_and_private_preview() {
        // Fixed field tags include an unknown status, invalid seller and private token.
        let body=b"\x0a\x01O\x12\x03\xff\xd8\xff\x18\x03\x20\x63\x28\x07\x32\x01M\x3a\x01T\x42\x03bad\x4a\x06secret\x50\xe9\x07\x5a\x03usd\x60\x02\x7a\x01C";
        let mut raw = vec![0xb2, 2, body.len() as u8];
        raw.extend(body);
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &raw) else {
                panic!()
            };
            let MessageContent::Order { order, .. } = m.content else {
                panic!()
            };
            assert_eq!(order.status, OrderStatus::Inquiry);
            assert_eq!((order.status_code, order.surface_code), (Some(99), Some(7)));
            assert_eq!(order.seller, None);
            assert_eq!((order.item_count, order.version), (3, 2));
            assert_eq!(
                [&order.id, &order.title, &order.message, &order.catalog_type].map(String::as_str),
                ["O", "T", "M", "C"]
            );
            let amount = order.total.as_ref().unwrap();
            assert_eq!(
                (amount.amount_1000, amount.unscaled, amount.scale),
                (1001, 100, 2)
            );
            assert_eq!(
                order.thumbnail.as_ref().unwrap().as_bytes(),
                b"\xff\xd8\xff"
            );
            assert_eq!(format!("{order:?}"), "Order([redacted])");
            let json = serde_json::to_string(&order).unwrap();
            assert!(!json.contains("secret") && !json.contains("bad"));
        }
    }
    #[test]
    fn order_message_currency_scales_and_signed_truncation() {
        for (currency, value, digits, n) in [
            ("jpy", -1999, 0, -1),
            ("BHD", 1234, 3, 1234),
            ("CLF", 1234, 4, 1234),
            ("XYZ", i64::MIN, 2, i64::MIN / 10),
            ("usd", -19, 2, -1),
            ("IQD", 999, 0, 0),
            ("UYW", 1, 4, 1),
        ] {
            let t = total(currency.into(), value).unwrap();
            assert_eq!((t.scale, t.unscaled), (digits, n));
        }
        for code in ["", "AB", "abcd", "😀ab"] {
            assert!(total(code.into(), 1).is_none());
        }
    }
    #[test]
    fn order_message_retains_valid_seller_without_bad_preview_or_currency() {
        let raw = b"\xb2\x02\x10\x12\x01X\x20\x03\x42\x051@lid\x5a\x02US";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let MessageContent::Order { order, .. } = m.content else {
            panic!()
        };
        assert_eq!(order.status, OrderStatus::Declined);
        assert_eq!(order.seller.as_deref(), Some("1@lid"));
        assert!(order.thumbnail.is_none() && order.total.is_none());
    }
    #[test]
    fn order_message_rejects_expired_duplicate_and_mixed_roots() {
        for raw in [
            &b"\xb2\x02\x06\x8a\x01\x03\xc8\x01\x01"[..],
            b"\xb2\x02\x00\xb2\x02\x00",
            b"\xb2\x02\x00\x0a\x01X",
            b"\xb2\x02\x01\x0a",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
