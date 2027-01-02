use super::*;
use crate::{ParseControl, PdfReader};
#[test]
fn pdf_fixture_extracts_real_text_pages_without_claiming_glyph_rectangles() {
    // Given the actual CoreGraphics PDF and source-text expectations.
    let expected = expected().pdf;
    // When lopdf independently decodes its streams/fonts.
    let document = parse(PDF, Format::Pdf, Limits::default()).unwrap();
    // Then all original pages and known text survive; layout whitespace is explicit.
    assert_eq!(document.pages.len(), expected.page_count);
    let normalized = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(
        normalized(&document.blocks[0].text),
        normalized(&expected.page0_text)
    );
    assert_eq!(
        normalized(&document.blocks[2].text),
        normalized(&expected.page2_text)
    );
    assert!(document.blocks[0].text.contains(&expected.selection_text));
    assert_eq!(document.pages[1].text_available, expected.page1_has_text);
    assert_eq!(document.pages[2].rotation, Some(expected.page2_rotation));
    // The expected box is x/y/width/height; PDF dictionaries store x0/y0/x1/y1.
    let box_values = &expected.page2_crop_box;
    assert_eq!(
        document.pages[2].crop_box.as_ref().unwrap(),
        &vec![
            box_values[0],
            box_values[1],
            box_values[0] + box_values[2],
            box_values[1] + box_values[3]
        ]
    );
    assert!(document
        .blocks
        .iter()
        .all(|block| block.original_container_bytes.is_none()));
}

/// Made with a password by an invented teacher; the pages stay closed without it.
const LOCKED: &[u8] = include_bytes!("../../../../tests/fixtures/reader/locked.pdf");

#[test]
fn a_pdf_with_a_password_is_told_apart_from_a_damaged_one() {
    let result = parse(LOCKED, Format::Pdf, Limits::default());
    assert!(matches!(result, Err(Error::Locked)), "{result:?}");
}

/// A chapter of a school book: every page has forty lines of text in a font of its own.
fn book(pages: usize) -> Vec<u8> {
    let mut pdf = Pdf::with_version("1.5");
    let tree = pdf.new_object_id();
    let font = pdf.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let mut page = |index: usize| {
        let line = |at| format!("(Page {index}, line {at}: the boats leave the harbour before dawn.) Tj T*\n");
        let lines: String = (0..40).map(line).collect();
        let text = format!("BT /F1 11 Tf 14 TL 40 760 Td\n{lines}ET");
        let mut stream = Stream::new(Dictionary::new(), text.into_bytes());
        stream.compress().unwrap();
        let contents = pdf.add_object(stream);
        let id = pdf.add_object(dictionary! {
            "Type" => "Page", "Parent" => tree, "Contents" => contents,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        Object::Reference(id)
    };
    let kids: Vec<_> = (0..pages).map(&mut page).collect();
    let count = i64::try_from(pages).unwrap();
    pdf.objects.insert(
        tree,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn a_book_is_not_parsed_again_for_every_page() {
    let mut reader =
        PdfReader::open(&book(64), Limits::default(), ParseControl::default()).unwrap();
    assert_eq!(reader.metadata().page_count, 64);
    for index in 0..64 {
        let page = reader.read_page(index).unwrap();
        assert_eq!(page.page.resource, format!("page:{index}"));
        let last = format!("Page {index}, line 39: the boats leave");
        assert!(page.block.text.contains(&last), "{}", page.block.text);
    }
    assert_eq!(reader.attempts, 2, "opened once, and read once");
}

#[test]
fn pdf_decompression_bomb_and_multistream_sum_are_bounded() {
    // Given real PDFs containing valid compressed comment streams.
    let limit = 4096;
    let large = pdf_with_contents(
        vec![format!("%{}\n", "a".repeat(limit + 1)).into_bytes()],
        true,
    );
    let split = pdf_with_contents(
        vec![
            format!("%{}\n", "a".repeat(3000)).into_bytes(),
            format!("%{}\n", "b".repeat(3000)).into_bytes(),
        ],
        true,
    );
    let limits = Limits {
        pdf_stream_bytes: limit,
        ..Limits::default()
    };
    // When limited PDF text extraction reads their page streams.
    for bytes in [large, split] {
        let result = parse(&bytes, Format::Pdf, limits);
        // Then one stream and multiple-stream aggregate overflow both fail.
        assert!(matches!(result, Err(Error::Sandbox(_))), "{result:?}");
    }
}

#[test]
fn pdf_page_count_and_page_text_limits_are_explicit() {
    // Given the actual fixture with tighter parser budgets.
    let page_limits = Limits {
        pdf_pages: 2,
        ..Limits::default()
    };
    // When the fixture crosses those boundaries.
    let pages = parse(PDF, Format::Pdf, page_limits);
    // Then pages and canonical text cannot silently exceed their budgets.
    assert!(matches!(pages, Err(Error::Sandbox(_))));
    let text_limits = Limits {
        block_bytes: 4,
        ..Limits::default()
    };
    assert!(matches!(
        parse(PDF, Format::Pdf, text_limits),
        Err(Error::Sandbox(_))
    ));
}
