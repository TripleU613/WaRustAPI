//! Local presentation of the Android channel status introduction.

/// One plain-text item in the introduction.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Row {
    /// Drawable resource in the reference build.
    pub icon: u32,
    /// Primary row label.
    pub title: String,
    /// Plain description as returned by Fragment.A1N.
    pub description: String,
}

/// Content of ChannelStatusIntroBottomSheet.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Intro {
    /// Heading above the rows.
    pub headline: String,
    /// Ordered content list.
    pub rows: [Row; 3],
    /// Label on the sole primary action.
    pub primary: String,
}

/// Fragment result delivered to the caller on primary activation.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct FragmentResult {
    /// Fragment request key.
    pub request: &'static str,
    /// Boolean bundle entry name.
    pub key: &'static str,
    /// Boolean bundle entry value.
    pub value: bool,
}

impl Intro {
    /// Resolve all eight resources in binding order, returning the first missing ID.
    pub fn resolve(mut text: impl FnMut(u32) -> Option<String>) -> Result<Self, u32> {
        // Android 2.26.43.72 ChannelStatusIntroBottomSheet.A2A, 0026..00de.
        let mut row = |title, description, icon| {
            Ok::<_, u32>(Row {
                title: text(title).ok_or(title)?,
                description: text(description).ok_or(description)?,
                icon,
            })
        };
        Ok(Self {
            rows: [
                row(0x7f12_0e25, 0x7f12_0e24, 0x7f08_0f06)?,
                row(0x7f12_0e23, 0x7f12_0e22, 0x7f08_0e18)?,
                row(0x7f12_0e21, 0x7f12_0e20, 0x7f08_0e83)?,
            ],
            headline: text(0x7f12_0e27).ok_or(0x7f12_0e27_u32)?,
            primary: text(0x7f12_0e26).ok_or(0x7f12_0e26_u32)?,
        })
    }

    /// Consume the sheet and produce its local result. No status is published.
    #[must_use]
    pub fn activate(self) -> FragmentResult {
        // Android 2.26.43.72 LX/4Ul.A02 case 18, 063c..066e.
        FragmentResult {
            request: "ChannelStatusIntroBottomSheet.request",
            key: "ChannelStatusIntroBottomSheet.continue",
            value: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_in_order_and_emits_continue() {
        let mut ids = Vec::new();
        let sheet = Intro::resolve(|id| {
            ids.push(id & 255);
            Some(format!("{id:x}"))
        })
        .unwrap();
        assert_eq!(ids, [37, 36, 35, 34, 33, 32, 39, 38]);
        assert_eq!(
            sheet.rows.each_ref().map(|r| r.icon),
            [0x7f080f06, 0x7f080e18, 0x7f080e83]
        );
        assert_eq!(sheet.rows[1].description, "7f120e22");
        assert_eq!(sheet.headline, "7f120e27");
        assert_eq!(sheet.primary, "7f120e26");
        let result = sheet.activate();
        assert_eq!(result.request, "ChannelStatusIntroBottomSheet.request");
        assert_eq!(result.key, "ChannelStatusIntroBottomSheet.continue");
        assert!(result.value);
    }

    #[test]
    fn missing_text_stops_binding() {
        let mut calls = 0;
        let result = Intro::resolve(|_| {
            calls += 1;
            (calls != 4).then(String::new)
        });
        assert_eq!(result, Err(0x7f120e22));
        assert_eq!(calls, 4);
    }
}
