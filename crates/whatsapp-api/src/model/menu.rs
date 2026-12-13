//! Received Android lists. All labels and identifiers are untrusted.
use super::message::LocationThumbnail;
use serde::{Deserialize, Serialize};

/// Android list type, from BtQ.forNumber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MenuKind {
    /// User can select one row.
    SingleSelect,
    /// Product selection.
    ProductList,
}

/// A private list message. Receiving a menu does not act on it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListMenu {
    /// List discriminator.
    pub kind: MenuKind,
    /// Display heading.
    pub title: String,
    /// Main text.
    pub description: String,
    /// Button label.
    pub button: String,
    /// Footer label.
    pub footer: String,
    /// Original section order.
    pub sections: Vec<MenuSection>,
    /// Product information when the owner is representable.
    pub catalog: Option<ProductCatalog>,
}

macro_rules! private_debug {
    ($name:ident) => {
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "([redacted])"))
            }
        }
    };
}
private_debug!(ListMenu);
private_debug!(MenuSection);
private_debug!(MenuRow);
private_debug!(ProductCatalog);
private_debug!(ProductSection);

/// One ordered list section.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuSection {
    /// Heading, possibly empty for the first section.
    pub title: String,
    /// Ordered entries, including repeated IDs.
    pub rows: Vec<MenuRow>,
}

/// A single list choice.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuRow {
    /// Display name.
    pub title: String,
    /// Optional description, empty by default.
    pub description: String,
    /// Sender-provided row ID.
    pub id: String,
}

/// Embedded product metadata. No external catalog lookup occurs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductCatalog {
    /// Claimed business identity.
    pub owner: String,
    /// Header product identifier.
    pub header_id: String,
    /// Signature-checked, unrendered image bytes.
    pub thumbnail: Option<LocationThumbnail>,
    /// Ordered product groups.
    pub sections: Vec<ProductSection>,
}

/// Product section with unverified product IDs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductSection {
    /// Display heading.
    pub title: String,
    /// Product IDs in wire order.
    pub ids: Vec<String>,
}

/// Interactive button menu. No selection or action is implied.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonMenu {
    /// Header content or attachment kind.
    pub header: ButtonHeader,
    /// Main body.
    pub text: String,
    /// Footer, empty when absent.
    pub footer: String,
    /// Options in sender order.
    pub buttons: Vec<MenuButton>,
}
/// Embedded media is identified only by kind.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonHeader {
    /// No header.
    Empty,
    /// Plain header label.
    Text(String),
    /// Document attachment.
    Document,
    /// Ordinary image.
    Image,
    /// Ordinary video.
    Video,
    /// Static pin.
    Location(Box<super::message::LocationPin>),
}
/// Untrusted option data, never executed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MenuButton {
    /// Ordinary selection.
    Response {
        /// Option ID.
        id: String,
        /// Display label.
        text: String,
    },
    /// Structural native-flow data. Runtime support is unknown.
    NativeFlow {
        /// Option ID, empty by default.
        id: String,
        /// Display label, empty by default.
        text: String,
        /// Claimed flow name.
        name: String,
        /// Unparsed sender data.
        params_json: String,
    },
}
private_debug!(ButtonMenu);
private_debug!(ButtonHeader);
private_debug!(MenuButton);

/// A received template with sender-supplied display content.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateMenu {
    /// Display title or attachment kind.
    pub header: ButtonHeader,
    /// Body text.
    pub text: String,
    /// Footer, distinguishing absent and empty.
    pub footer: Option<String>,
    /// Template ID from the selected hydrated content.
    pub template_id: String,
    /// Sender's linked-device masking flag.
    pub mask_linked_devices: bool,
    /// Visible choices in wire order.
    pub buttons: Vec<TemplateButton>,
}
/// A displayed choice. Position counts skipped entries too.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateButton {
    /// Zero-based position in the original list.
    pub position: u32,
    /// Display label after truncation.
    pub text: String,
    /// Inert button data.
    pub action: TemplateAction,
}
/// Sender-provided actions. No URL is opened or number dialed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateAction {
    /// Quick reply identifier.
    Reply(String),
    /// Unverified phone number.
    Phone(String),
    /// URL and optional webview preferences.
    Link {
        /// Original destination.
        url: String,
        /// Alternate destination for consenting users.
        consented_url: String,
        /// Requested webview size.
        presentation: Option<WebviewPresentation>,
        /// Explicit interaction preference if present.
        interaction: Option<bool>,
    },
}
/// Android webview presentation preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebviewPresentation {
    /// Full height.
    Full,
    /// Tall sheet.
    Tall,
    /// Compact sheet.
    Compact,
}
private_debug!(TemplateMenu);
private_debug!(TemplateButton);
private_debug!(TemplateAction);

/// Structural Android native-flow message. No sender action is executed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveMenu {
    /// Product header, separate from ordinary media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<Box<ProductCard>>,
    /// Header title, independent of attachment.
    pub title: Option<String>,
    /// Header subtitle.
    pub subtitle: Option<String>,
    /// Sender-declared media bit.
    pub has_media_attachment: Option<bool>,
    /// Attachment kind or location.
    pub header: ButtonHeader,
    /// Body text.
    pub text: Option<String>,
    /// Footer text.
    pub footer: Option<String>,
    /// Unparsed flow parameters.
    pub params_json: Option<String>,
    /// Sender-declared version.
    pub version: Option<i32>,
    /// Original order, including repeated names.
    pub buttons: Vec<FlowButton>,
}
/// Inert native-flow option.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowButton {
    /// Sender action name.
    pub name: String,
    /// Untrusted opaque parameters.
    pub params_json: String,
}
private_debug!(InteractiveMenu);
private_debug!(FlowButton);

/// Sender-supplied product snapshot. No external data is fetched.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductCard {
    /// Claimed business owner.
    pub owner: Option<String>,
    /// Product message body.
    pub body: Option<String>,
    /// Product message footer.
    pub footer: Option<String>,
    /// Embedded ordinary image present.
    pub has_image: bool,
    /// Product identifier.
    pub id: Option<String>,
    /// Title.
    pub title: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Currency code.
    pub currency: Option<String>,
    /// Price in thousandths.
    pub price_amount_1000: Option<i64>,
    /// Retailer identifier.
    pub retailer_id: Option<String>,
    /// Inert URL.
    pub url: Option<String>,
    /// Declared image count.
    pub image_count: Option<u32>,
    /// First image identifier.
    pub first_image_id: Option<String>,
    /// Sale price in thousandths.
    pub sale_price_amount_1000: Option<i64>,
    /// Inert signed URL.
    pub signed_url: Option<String>,
}
private_debug!(ProductCard);

/// Ordered Android native-flow cards.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carousel {
    /// Outer body.
    pub text: Option<String>,
    /// Outer footer.
    pub footer: Option<String>,
    /// Declared message version.
    pub version: Option<i32>,
    /// Raw type, including unrecognized values.
    pub card_type: Option<i32>,
    /// Cards in sender order.
    pub cards: Vec<InteractiveMenu>,
}
private_debug!(Carousel);

/// Sender-supplied catalog snapshot.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// Claimed user JID. Ownership is unverified.
    pub owner: String,
    /// Catalog title.
    pub title: Option<String>,
    /// Catalog description.
    pub description: Option<String>,
    /// Display metadata only.
    pub image: Option<CatalogImage>,
}
/// Unverified catalog image metadata.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogImage {
    /// Declared media type.
    pub mime_type: Option<String>,
    /// Caption as received.
    pub caption: Option<String>,
    /// Declared pixel height.
    pub height: Option<u32>,
    /// Declared pixel width.
    pub width: Option<u32>,
    /// Accessibility description.
    pub accessibility_label: Option<String>,
}
private_debug!(Catalog);
private_debug!(CatalogImage);

/// Android interpretation of the claimed order status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderStatus {
    /// Default, including unrecognized codes.
    Inquiry,
    /// Sender reports acceptance.
    Accepted,
    /// Sender reports refusal.
    Declined,
}
/// Exact representation of Android's decimal total.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderTotal {
    /// Currency as supplied.
    pub currency: String,
    /// Original signed wire amount.
    pub amount_1000: i64,
    /// Android decimal numerator.
    pub unscaled: i64,
    /// Number of decimal places.
    pub scale: u8,
}
/// Received order metadata, never proof of a transaction.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    /// Order identifier.
    pub id: String,
    /// Declared item count.
    pub item_count: i32,
    /// Message text.
    pub message: String,
    /// Order title.
    pub title: String,
    /// Message version.
    pub version: i32,
    /// Catalog type.
    pub catalog_type: String,
    /// Effective Android status.
    pub status: OrderStatus,
    /// Original status number, if present.
    pub status_code: Option<i32>,
    /// Original surface number. Android resolves all values to catalog.
    pub surface_code: Option<i32>,
    /// Claimed user identity when parseable.
    pub seller: Option<String>,
    /// Optional currency-qualified amount.
    pub total: Option<OrderTotal>,
    /// Signature-checked preview.
    pub thumbnail: Option<LocationThumbnail>,
}
private_debug!(Order);
private_debug!(OrderTotal);
