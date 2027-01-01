use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "document.pdf.v1";
pub const ASSET: &str = "document";
pub const MAX_PAGES: usize = 64;
pub const MAX_TEXT_BYTES: usize = 32 * 1024;
pub const MAX_STREAM_BYTES: usize = 512 * 1024;
pub const MAX_OBJECTS: usize = 8192;
/// All pages of one answer, as JSON. The SDK's envelope of 256 KiB has room for this and for what
/// stands around it, and one page of 32 KiB fits even when every byte of it has to be escaped.
pub const MAX_PAGES_BYTES: usize = 240 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The answer begins with this page. Without one it only says how many there are.
    pub first: Option<usize>,
    pub pages: usize,
    pub objects: usize,
    pub stream_bytes: usize,
    pub text_bytes: usize,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    /// It opens only with a password.
    Locked,
    Read(Reply),
}
/// As many pages in a row as fit. A page that cannot be read ends them, and is the error of the
/// request that begins with it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub page_count: usize,
    pub pages: Vec<Page>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub index: usize,
    pub object_id: (u32, u16),
    pub media_box: Option<[f32; 4]>,
    pub crop_box: Option<[f32; 4]>,
    pub rotation: Option<i64>,
    pub text: String,
    pub decoded_bytes: usize,
}
