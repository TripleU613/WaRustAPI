//! Offline initial layout selection for the Android status privacy screen.

/// Manifest activity used to select the parent theme.
pub const ACTIVITY: &str = "com.whatsapp.status.audienceselector.StatusPrivacyActivity";

/// Observed branch inputs to StatusPrivacyActivity.onCreate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// LX/0c7.A0I returned true. The integer is not read on this branch.
    Dynamic,
    /// A0I returned false. The value is LX/00E.A0a(0x5c75).
    Configured(i32),
}

/// Compiled controls in the selected options layout, before dynamic inflation.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Controls {
    /// Empty group that will receive children later.
    Group(u32),
    /// Three direct RadioButton IDs.
    Radios([u32; 3]),
    /// Three deferred ViewStub IDs.
    Stubs([u32; 3]),
}

/// Initial static resources. No audience or account state is changed.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Preview {
    /// Activity content layout.
    pub root: u32,
    /// Localized action bar title.
    pub title: String,
    /// Options ViewStub.
    pub stub: u32,
    /// Layout inflated into the options stub.
    pub layout: u32,
    /// Initial child IDs in document order.
    pub controls: Controls,
}

impl Branch {
    /// Select the initial layout and resolve its title.
    pub fn preview(self, text: impl FnOnce(u32) -> Option<String>) -> Option<Preview> {
        // Android 2.26.43.72 StatusPrivacyActivity.onCreate 013a..016c,
        // 01f6..021c. Child IDs from res/j4a.xml, j4b.xml and j4c.xml.
        let (layout, controls) = match self {
            Self::Dynamic => (0x7f0e14a3, Controls::Group(0x7f0b0c57)),
            Self::Configured(n) if n > 0 => (
                0x7f0e14a5,
                Controls::Stubs([0x7f0b2625, 0x7f0b15e4, 0x7f0b1cff]),
            ),
            Self::Configured(_) => (
                0x7f0e14a4,
                Controls::Radios([0x7f0b2620, 0x7f0b2621, 0x7f0b2898]),
            ),
        };
        // StatusPrivacyActivity.onCreate 002e..0054 and 013a..014c.
        Some(Preview {
            root: 0x7f0e149d,
            title: text(0x7f12479c)?,
            stub: 0x7f0b350b,
            layout,
            controls,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_branch_and_separate_dynamic_path() {
        for (branch, id) in [
            (Branch::Dynamic, 0x7f0e14a3),
            (Branch::Configured(-1), 0x7f0e14a4),
            (Branch::Configured(0), 0x7f0e14a4),
            (Branch::Configured(1), 0x7f0e14a5),
        ] {
            let preview = branch
                .preview(|key| (key == 0x7f12479c).then(String::new))
                .unwrap();
            assert_eq!(preview.layout, id);
            assert!(branch.preview(|_| None).is_none());
        }
    }
}
