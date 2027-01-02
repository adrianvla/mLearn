use crate::wire::*;
use lopdf::{Document, LoadOptions, Object, ObjectId};
use mlearn_language_sdk::Call;
use serde_json::Value;
use std::collections::BTreeSet;

// All lopdf allocations, font expansion, page-tree traversal and CPU execute
// inside Fresh's 64 MiB / 32M-fuel boundary, including eager object loading.
pub(crate) fn handle(call: Call) -> Result<Value, String> {
    if call.capability != CAPABILITY {
        return Err("unsupported document operation".into());
    }
    let request: Request = serde_json::from_value(call.input).map_err(|error| error.to_string())?;
    if request.pages > MAX_PAGES
        || request.objects > MAX_OBJECTS
        || request.stream_bytes > MAX_STREAM_BYTES
        || request.text_bytes > MAX_TEXT_BYTES
    {
        return Err("PDF request exceeds internal policy".into());
    }
    let bytes = mlearn_language_sdk::read_asset(ASSET)?;
    if !bytes.starts_with(b"%PDF-") {
        return Err("invalid PDF signature".into());
    }
    if locked(&bytes) {
        return serde_json::to_value(Answer::Locked).map_err(|error| error.to_string());
    }
    let pdf = Document::load_mem_with_options(
        &bytes,
        LoadOptions {
            strict: true,
            max_decompressed_size: Some(request.stream_bytes),
            ..LoadOptions::default()
        },
    )
    .map_err(|error| error.to_string())?;
    if pdf.objects.len() > request.objects {
        return Err("PDF object limit".into());
    }
    let pages: Vec<_> = pdf
        .page_iter()
        .take(request.pages.saturating_add(1))
        .collect();
    if pages.len() > request.pages {
        return Err("PDF page limit".into());
    }
    let first = request.first.unwrap_or(pages.len());
    if request.first.is_some() && first >= pages.len() {
        return Err("PDF page missing".into());
    }
    let mut read = Vec::new();
    let mut size = 0;
    for (index, &id) in pages.iter().enumerate().skip(first) {
        let page = match page(&pdf, index, id, &request) {
            Ok(page) => page,
            Err(error) if read.is_empty() => return Err(error),
            Err(_) => break,
        };
        let bytes = serde_json::to_vec(&page).map_err(|error| error.to_string())?;
        size += bytes.len() + 1;
        if size > MAX_PAGES_BYTES && !read.is_empty() {
            break;
        }
        read.push(page);
    }
    let reply = Reply {
        page_count: pages.len(),
        pages: read,
    };
    serde_json::to_value(Answer::Read(reply)).map_err(|error| error.to_string())
}

/// Whether the trailer names an encryption. It has to be asked before loading: lopdf tries the empty
/// password at once and needs random bytes for that, which this sandbox does not have.
fn locked(bytes: &[u8]) -> bool {
    const START: &[u8] = b"startxref";
    let find = |from: &[u8], word: &[u8]| from.windows(word.len()).position(|part| part == word);
    let Some(last) = bytes.windows(START.len()).rposition(|part| part == START) else {
        return false;
    };
    let offset = bytes[last + START.len()..].trim_ascii_start();
    let digits = offset
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let offset = std::str::from_utf8(&offset[..digits])
        .ok()
        .and_then(|it| it.parse::<usize>().ok());
    let Some(table) = offset.and_then(|offset| bytes.get(offset..)) else {
        return false;
    };
    // A table ends with its trailer, a compressed one begins with it.
    let end = [START, b"stream"]
        .iter()
        .filter_map(|word| find(table, word))
        .min();
    let trailer = &table[..end.unwrap_or(table.len())];
    const NAME: &[u8] = b"/Encrypt";
    trailer
        .windows(NAME.len() + 1)
        .any(|part| part.starts_with(NAME) && !part[NAME.len()].is_ascii_alphanumeric())
}

fn page(pdf: &Document, index: usize, id: ObjectId, request: &Request) -> Result<Page, String> {
    let decoded = pdf
        .get_page_content_with_limit(id, request.stream_bytes)
        .map_err(|error| error.to_string())?;
    let page_number = u32::try_from(index.saturating_add(1)).map_err(|error| error.to_string())?;
    let text = pdf
        .extract_text_with_limit(&[page_number], request.stream_bytes)
        .map_err(|error| error.to_string())?;
    if text.len() > request.text_bytes {
        return Err("PDF page text limit".into());
    }
    Ok(Page {
        index,
        object_id: id,
        media_box: page_box(pdf, id, b"MediaBox")?,
        crop_box: page_box(pdf, id, b"CropBox")?,
        rotation: inherited(pdf, id, b"Rotate")?
            .map(|v| v.as_i64().map_err(|e| e.to_string()))
            .transpose()?,
        text,
        decoded_bytes: decoded.len(),
    })
}
fn inherited(pdf: &Document, mut id: ObjectId, key: &[u8]) -> Result<Option<Object>, String> {
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(id) || seen.len() > 32 {
            return Err("cyclic or deep PDF page parents".into());
        }
        let dictionary = pdf.get_dictionary(id).map_err(|error| error.to_string())?;
        if let Ok(value) = dictionary.get(key) {
            return pdf
                .dereference(value)
                .map(|(_, value)| Some(value.clone()))
                .map_err(|error| error.to_string());
        }
        match dictionary.get(b"Parent") {
            Ok(parent) => id = parent.as_reference().map_err(|error| error.to_string())?,
            Err(_) => return Ok(None),
        }
    }
}
fn page_box(pdf: &Document, id: ObjectId, key: &[u8]) -> Result<Option<[f32; 4]>, String> {
    inherited(pdf, id, key)?
        .map(|value| {
            let values = value.as_array().map_err(|error| error.to_string())?;
            if values.len() != 4 {
                return Err("PDF box requires four numbers".into());
            }
            let mut result = [0.0; 4];
            for (slot, value) in result.iter_mut().zip(values) {
                *slot = value.as_float().map_err(|error| error.to_string())?;
                if !slot.is_finite() {
                    return Err("non-finite PDF box".into());
                }
            }
            Ok(result)
        })
        .transpose()
}
