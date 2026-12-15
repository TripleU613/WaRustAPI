//! Android 2.26.43.72 ShN.A00 and 9rB constructor.
//! Keep unresolved Sf5 keys literal. Float bits preserve signed zero and NaNs.
use serde::{Deserialize, Serialize};

/// Sf5.A00 required values and A01 nullable values.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    /// Sf5.A0R rectangle.
    pub a0r: [i32; 4],
    /// Sf5.A0S rectangle.
    pub a0s: [i32; 4],
    /// Sf5.A0Q integer.
    pub a0q: i32,
    /// Sf5.A0P optic facing.
    pub a0p: i32,
    /// Sf5.A0a boxed long.
    pub a0a: Option<i64>,
    /// Sf5.A0i boxed integer.
    pub a0i: Option<i32>,
    /// Sf5.A0V boxed float as raw IEEE-754 bits.
    pub a0v_bits: Option<u32>,
    /// Sf5.A0W boxed integer.
    pub a0w: Option<i32>,
    /// Sf5.A0T boxed integer.
    pub a0t: Option<i32>,
    /// Sf5.A0U boxed integer.
    pub a0u: Option<i32>,
}

/// Field order and names from 9rB.<init>.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub(in super::super::super) struct Info {
    a00_bits: Option<u32>,
    a01: Option<i32>,
    a02: Option<i32>,
    a03: Option<i32>,
    a04: Option<i32>,
    a05: Option<i64>,
    a06: i32,
    a07: i32,
    a08: [i32; 4],
    a09: [i32; 4],
}

impl Fields {
    pub(super) fn convert(self) -> Result<Info, i32> {
        // ShN.A00 0068..0082 rejects all other facing values.
        if !matches!(self.a0p, 0 | 1) {
            return Err(self.a0p);
        }
        Ok(Info {
            a00_bits: self.a0v_bits,
            a01: self.a0t,
            a02: self.a0u,
            a03: self.a0w,
            a04: self.a0i,
            a05: self.a0a,
            a06: self.a0p,
            a07: self.a0q,
            a08: self.a0r,
            a09: self.a0s,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Fields;
    #[test]
    fn nullable_fields_and_facing() {
        let f: Fields = serde_json::from_str(
            r#"{"a0r":[1,2,3,4],"a0s":[5,6,7,8],"a0q":90,"a0p":1,"a0v_bits":2147483648}"#,
        )
        .unwrap();
        let i = f.convert().unwrap();
        assert_eq!((i.a08, i.a09, i.a07, i.a06), (f.a0r, f.a0s, 90, 1));
        assert_eq!(i.a00_bits, Some(0x8000_0000));
        assert_eq!(i.a05, None);
        assert_eq!(Fields { a0p: 2, ..f }.convert(), Err(2));
        assert!(serde_json::from_str::<Fields>(r#"{"a0q":0,"a0p":0}"#).is_err());
    }
}
