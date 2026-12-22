use super::*;

fn epub_with_metadata(metadata: &str, chapter: &str) -> Vec<u8> {
    let package = format!(
        "<package xmlns=\"http://www.idpf.org/2007/opf\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{metadata}</metadata>\
         <manifest><item id=\"body\" href=\"body.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
         <spine><itemref idref=\"body\"/></spine></package>"
    );
    archive(&[
        ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#, CompressionMethod::Stored),
        ("EPUB/book.opf", package.as_bytes(), CompressionMethod::Stored),
        ("EPUB/body.xhtml", chapter.as_bytes(), CompressionMethod::Stored),
    ])
}

#[test]
fn source_line_breaks_and_indentation_collapse_outside_pre() {
    // Given a hard-wrapped, indented paragraph, a line break, ruby and a preformatted block.
    let bytes = minimal_epub(
        "<html><body>\n  <p id='p'>\n    United States\n      and <span id='a'>most</span>\n  </p>\n  \
         <p id='br'>first <br/>\n    second</p>\n  <p id='r'>\n  <ruby>東京<rt>とうきょう</rt></ruby>へ\n  </p>\n  \
         <pre id='pre'>  keep\n   this</pre>\n</body></html>",
    );
    // When the canonical blocks are built.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    let text = |id: &str| document.blocks.iter().find(|block| block.id == id).unwrap();
    // Then whitespace runs read as one space, block edges carry none, and authored breaks and pre stay.
    assert_eq!(text("p").text, "United States and most");
    assert_eq!(text("br").text, "first \nsecond");
    assert_eq!(text("pre").text, "  keep\n   this");
    let ruby = text("r");
    assert_eq!(ruby.text, "東京へ");
    assert_eq!(
        &ruby.text[ruby.readings[0].start.0..ruby.readings[0].end.0],
        "東京"
    );
}

#[test]
fn the_package_title_names_the_document() {
    let chapter = "<html><body><p>Text</p></body></html>";
    // Given packages with an authored, a padded and no title.
    let titled = parse(
        &epub_with_metadata("<dc:title>War and Peace</dc:title>", chapter),
        Format::Epub,
        Limits::default(),
    )
    .unwrap();
    let padded = parse(
        &epub_with_metadata("<dc:title>\n  War and\n  Peace </dc:title>", chapter),
        Format::Epub,
        Limits::default(),
    )
    .unwrap();
    let untitled = parse(
        &epub_with_metadata("<dc:language>en</dc:language>", chapter),
        Format::Epub,
        Limits::default(),
    )
    .unwrap();
    // Then the authored title is the document title and absence stays absent.
    assert_eq!(titled.title.as_deref(), Some("War and Peace"));
    assert_eq!(padded.title.as_deref(), Some("War and Peace"));
    assert_eq!(untitled.title, None);
}
