//! Local uninstall routing from Android 2.26.43.72 0gb.A0O.
use super::{InstalledPack, PackRemoval, Result, WriteTx};
use crate::model::sticker_pack::provider_key;

/// Reason supplied by the caller to the sticker repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UninstallCause {
    /// Explicit pack removal.
    User,
    /// 0gb.A0O compares the cause against 02X.A01.
    AutomaticAvatarTeardown,
}

/// A3b.A00 content provider identity. Both components may be private.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderPackId {
    /// UTF-8 form-decoded first component.
    pub authority: String,
    /// Verbatim suffix after the first ASCII space.
    pub identifier: String,
}

impl std::fmt::Debug for ProviderPackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderPackId([redacted])")
    }
}

impl ProviderPackId {
    /// A3b.A00 splits once. Reject malformed escapes and invalid UTF-8
    /// before using an identity for destructive operations.
    pub fn parse(id: &str) -> Option<Self> {
        let (first, identifier) = id.split_once(' ')?;
        let mut bytes = first.bytes();
        let mut decoded = Vec::with_capacity(first.len());
        while let Some(b) = bytes.next() {
            decoded.push(match b {
                b'+' => b' ',
                b'%' => {
                    let hi = char::from(bytes.next()?).to_digit(16)?;
                    let lo = char::from(bytes.next()?).to_digit(16)?;
                    (hi * 16 + lo) as u8
                }
                byte => byte,
            });
        }
        Some(Self {
            authority: String::from_utf8(decoded).ok()?,
            identifier: identifier.to_owned(),
        })
    }
    /// A3b.A01 canonical key, shared with reaction pack lookup.
    pub fn encoded(&self) -> String {
        provider_key(&self.authority, &self.identifier)
    }
}

/// Local portion of 0gb.A0O. Provider requests carry no deletion authority.
#[derive(Debug, PartialEq, Eq)]
pub enum PackUninstall {
    /// Successful no-op for the protected avatar pack.
    PreservedAvatar,
    /// Apply the separate provider removal with [ProviderPackId::uninstall].
    Provider(ProviderPackId),
    /// A compound key could not be decoded. Leave the snapshot untouched.
    InvalidProviderId,
    /// ABM.A01 removal including order and unseen metadata.
    Local(PackRemoval),
}

impl InstalledPack {
    /// Dispatch an uninstall in a write transaction. Propagate errors to
    /// roll back. The provider branch returns its key for explicit removal.
    pub fn uninstall(&self, tx: &mut WriteTx<'_>, cause: UninstallCause) -> Result<PackUninstall> {
        // 0gb.A0O 000a..006e tests the exact ID before any repository lookup.
        if cause == UninstallCause::AutomaticAvatarTeardown && self.id == "meta-avatar" {
            return Ok(PackUninstall::PreservedAvatar);
        }
        // A failed A3b.A00 never falls through to ABM.A01.
        if self.id.contains(' ') {
            return Ok(ProviderPackId::parse(&self.id)
                .map_or(PackUninstall::InvalidProviderId, PackUninstall::Provider));
        }
        self.remove(tx, false).map(PackUninstall::Local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_once_and_decode_only_first_component() {
        let id = ProviderPackId::parse("a+%2b%20%F0%9F%8C%9F*%7e private+abc %20").unwrap();
        assert_eq!(id.authority, "a + 🌟*~");
        assert_eq!(id.identifier, "private+abc %20");
        assert_eq!(id.encoded(), "a+%2B+%F0%9F%8C%9F*%7E private+abc %20");
        assert!(!format!("{id:?}").contains("private"));
        for raw in ["plain", "% abc", "%2 abc", "%GG abc", "%FF abc"] {
            assert!(ProviderPackId::parse(raw).is_none());
        }
        for raw in [" ", "+ ", "%25 %", "%00 suffix", "%C3%A9 example"] {
            assert_eq!(ProviderPackId::parse(raw).unwrap().encoded(), raw);
        }
    }
}
