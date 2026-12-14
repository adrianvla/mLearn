use super::*;
use crate::WritingMode;

#[test]
fn contents_resolve_container_and_inline_utf8_anchors_without_importing_unrelated_links() {
    let chapter = r##"<html xmlns:epub="http://www.idpf.org/2007/ops"><body>
        <nav epub:type="toc" id="toc"><a href="#chapter">Chapter</a><a href="#middle">Middle</a></nav>
        <section id="chapter"><h1 id="title">Title</h1><p id="paragraph">🌱 <span id="middle">東京</span>へ歩く。</p></section>
        <a href="#toc">Back to contents</a><a href="https://example.invalid">Publisher</a>
        </body></html>"##;
    let bytes = archive(&[
        ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#, CompressionMethod::Stored),
        ("book.opf", br#"<package><manifest><item id="body" href="body.xhtml" media-type="application/xhtml+xml" properties="nav"/></manifest><spine><itemref idref="body"/></spine></package>"#, CompressionMethod::Stored),
        ("body.xhtml", chapter.as_bytes(), CompressionMethod::Stored),
    ]);
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    assert_eq!(document.navigation.len(), 2);
    assert_eq!(document.navigation[0].resource, "body.xhtml");
    assert_eq!(document.navigation[0].block_id, "title");
    assert_eq!(document.navigation[0].offset, ByteOffset(0));
    assert_eq!(document.navigation[1].block_id, "paragraph");
    assert_eq!(document.navigation[1].offset, ByteOffset(5));
    let block = document
        .blocks
        .iter()
        .find(|block| block.id == document.navigation[1].block_id)
        .unwrap();
    assert_eq!(
        &block.text[document.navigation[1].offset.0..],
        "東京へ歩く。"
    );
}

#[test]
fn authored_modes_and_inline_svg_survive_real_fixture() {
    // Given the real EPUB's external vertical CSS and body class override.
    let document = parse(EPUB, Format::Epub, Limits::default()).unwrap();
    // When original-order blocks are consumed.
    let bridge = document
        .blocks
        .iter()
        .position(|block| block.id == "bridge-one")
        .unwrap();
    // Then the graphic remains between both passages and modes are source-authored.
    assert_eq!(
        document.blocks[bridge].writing_mode,
        Some(WritingMode::HorizontalTb)
    );
    assert_eq!(document.blocks[bridge + 1].kind, "image");
    assert_eq!(document.blocks[bridge + 2].id, "bridge-two");
    assert_eq!(
        document
            .blocks
            .iter()
            .find(|block| block.id == "seed")
            .unwrap()
            .writing_mode,
        Some(WritingMode::VerticalRl)
    );
    let image = &document.images[0];
    assert_eq!(image.media_type, "image/svg+xml");
    assert!(
        std::str::from_utf8(&image.bytes)
            .unwrap()
            .contains("An original blue bridge")
    );
}

#[test]
fn mixed_inline_image_partial_ruby_and_nested_list_keep_order() {
    // Given ordinary XHTML with mixed inline image/text and nested lists.
    let bytes = archive(&[
        ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#, CompressionMethod::Stored),
        ("book.opf", br#"<package><manifest><item id="body" href="body.xhtml" media-type="application/xhtml+xml"/><item id="picture" href="picture.png" media-type="image/png"/></manifest><spine><itemref idref="body"/></spine></package>"#, CompressionMethod::Stored),
        ("body.xhtml", br#"<html><body><h4>Heading</h4><p id="mixed">A<img id="picture" src="picture.png" alt="leaf"/>B<ruby>C<rt>see</rt></ruby>D</p><ul><li>Outer<ul><li>Inner</li></ul>Tail</li></ul><div>Direct text</div></body></html>"#, CompressionMethod::Stored),
        ("picture.png", b"\x89PNG\r\n\x1a\noriginal", CompressionMethod::Stored),
    ]);
    // When native structural extraction walks the authored flow.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then common content is not dropped or appended out of order.
    assert_eq!(
        document
            .blocks
            .iter()
            .map(|block| block.text.as_str())
            .collect::<Vec<_>>(),
        [
            "Heading",
            "A",
            "leaf",
            "BCD",
            "Outer",
            "Inner",
            "Tail",
            "Direct text"
        ]
    );
    assert_eq!(document.blocks[0].kind, "h4");
    assert_eq!(document.blocks[2].image.as_deref(), Some("picture.png"));
    assert_eq!(document.images[0].bytes, b"\x89PNG\r\n\x1a\noriginal");
    assert_eq!(
        document.blocks[3].readings,
        [Reading {
            start: ByteOffset(1),
            end: ByteOffset(2),
            text: "see".into()
        }]
    );
}

#[test]
fn unsupported_complex_content_is_explicit_instead_of_disappearing() {
    // Given table and complex ruby content outside the supported structural subset.
    for source in [
        "<html><body><table><tr><td>Visible</td></tr></table></body></html>",
        "<html><body><p><ruby>A<rtc>complex</rtc><rt>a</rt></ruby></p></body></html>",
        "<html><head><style>body > p { writing-mode: vertical-rl; }</style></head><body><p>A</p></body></html>",
        "<html><body><p style='writing-mode: sideways-rl'>A</p></body></html>",
        "<html><head><style>body { writing-mode: unknown; }</style></head><body><p>A</p></body></html>",
    ] {
        // When admission reaches unsupported fidelity.
        let result = parse(&minimal_epub(source), Format::Epub, Limits::default());
        // Then no successful projection silently loses the content or authored mode.
        assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
    }
}

#[test]
fn authored_mode_cascade_preserves_inline_override_and_ruby_across_segments() {
    // Given tag/class/ID rules and an inline authored horizontal child.
    let source = "<html><head><style>html { writing-mode: vertical-rl; } .mode { writing-mode: vertical-lr; } #specific { writing-mode: vertical-rl !important; }</style></head><body><p id='specific' class='mode' style='writing-mode: horizontal-tb'>Before<span style='writing-mode: horizontal-tb'><ruby>A<rt>a</rt></ruby></span>After</p></body></html>";
    // When the structural owner separates the actual authored flow change.
    let document = parse(&minimal_epub(source), Format::Epub, Limits::default()).unwrap();
    // Then source-important wins on the parent, the child owns its mode and ruby.
    assert_eq!(
        document
            .blocks
            .iter()
            .map(|block| block.text.as_str())
            .collect::<Vec<_>>(),
        ["Before", "A", "After"]
    );
    assert_eq!(
        document
            .blocks
            .iter()
            .map(|block| block.writing_mode)
            .collect::<Vec<_>>(),
        [
            Some(WritingMode::VerticalRl),
            Some(WritingMode::HorizontalTb),
            Some(WritingMode::VerticalRl)
        ]
    );
    assert_eq!(
        document.blocks[1].readings,
        [Reading {
            start: ByteOffset(0),
            end: ByteOffset(1),
            text: "a".into()
        }]
    );
}

#[test]
fn caller_cannot_raise_native_admission_ceilings() {
    // Given a caller attempting to raise the XML depth policy.
    let limits = Limits {
        xml_depth: usize::MAX,
        ..Limits::default()
    };
    // When an otherwise valid document is admitted.
    let result = parse(TEXT, Format::Text, limits);
    // Then runtime callers cannot opt out of bounded parsing.
    assert!(matches!(result, Err(Error::Limit(_))));
}

#[test]
fn imported_epub_aliased_writing_mode_reaches_the_chapter() {
    // Given a linked sheet whose vertical mode lives in an imported sheet under the EPUB alias.
    let bytes = archive(&[
        ("META-INF/container.xml", br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#, CompressionMethod::Stored),
        ("EPUB/book.opf", br#"<package xmlns="http://www.idpf.org/2007/opf"><manifest><item id="body" href="body.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="body"/></spine></package>"#, CompressionMethod::Stored),
        ("EPUB/body.xhtml", br#"<html class="vrtl"><head><link rel="stylesheet" href="style/book.css"/></head><body><p>A</p></body></html>"#, CompressionMethod::Stored),
        ("EPUB/style/book.css", br#"@import "standard.css"; p { color: black; }"#, CompressionMethod::Stored),
        ("EPUB/style/standard.css", br#".vrtl { -webkit-writing-mode: vertical-rl; -epub-writing-mode: vertical-rl; }"#, CompressionMethod::Stored),
    ]);
    // When the chapter is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the imported authored mode applies instead of failing the whole book.
    assert_eq!(
        document.blocks[0].writing_mode,
        Some(WritingMode::VerticalRl)
    );
}

#[test]
fn per_character_ruby_keeps_one_reading_per_base() {
    // Given per-character ruby, as published Japanese books write compounds.
    let source = "<html><body><p>一<ruby>処<rt>しょ</rt>刑<rt>けい</rt></ruby>場</p></body></html>";
    // When the chapter is parsed.
    let document = parse(&minimal_epub(source), Format::Epub, Limits::default()).unwrap();
    // Then the text is the bases alone and each base owns its own reading.
    let block = &document.blocks[0];
    assert_eq!(block.text, "一処刑場");
    assert_eq!(
        block.readings,
        [
            Reading {
                start: ByteOffset(3),
                end: ByteOffset(6),
                text: "しょ".into()
            },
            Reading {
                start: ByteOffset(6),
                end: ByteOffset(9),
                text: "けい".into()
            },
        ]
    );
}

fn styled_epub(chapters: &[(&str, &str)], sheets: &[(&str, &str)]) -> Vec<u8> {
    let manifest: String = chapters
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            format!(r#"<item id="c{index}" href="{name}" media-type="application/xhtml+xml"/>"#)
        })
        .collect();
    let spine: String = (0..chapters.len())
        .map(|index| format!(r#"<itemref idref="c{index}"/>"#))
        .collect();
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf"><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("META-INF/container.xml".into(), br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#.to_vec()),
        ("EPUB/book.opf".into(), opf.into_bytes()),
    ];
    entries.extend(
        chapters
            .iter()
            .map(|(name, body)| (format!("EPUB/{name}"), body.as_bytes().to_vec())),
    );
    entries.extend(
        sheets
            .iter()
            .map(|(name, body)| (format!("EPUB/{name}"), body.as_bytes().to_vec())),
    );
    let borrowed: Vec<_> = entries
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice(), CompressionMethod::Stored))
        .collect();
    archive(&borrowed)
}

#[test]
fn print_only_imports_do_not_set_the_reading_mode() {
    // Given a vertical rule imported only for print.
    let chapter = r#"<html class="v"><head><link rel="stylesheet" href="book.css"/></head><body><p>A</p></body></html>"#;
    let bytes = styled_epub(
        &[("body.xhtml", chapter)],
        &[
            ("book.css", r#"@import url("print.css") print;"#),
            ("print.css", ".v { writing-mode: vertical-rl; }"),
        ],
    );
    // When the chapter is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the on-screen mode stays unauthored.
    assert_eq!(document.blocks[0].writing_mode, None);
}

#[test]
fn import_cycles_end_and_shared_sheets_apply_to_every_chapter() {
    // Given two chapters linking the same sheet, which imports a sheet importing it back.
    let chapter = r#"<html class="v"><head><link rel="stylesheet" href="a.css"/></head><body><p>A</p></body></html>"#;
    let bytes = styled_epub(
        &[("one.xhtml", chapter), ("two.xhtml", chapter)],
        &[
            ("a.css", r#"@import "b.css";"#),
            (
                "b.css",
                r#"@import "a.css"; .v { -epub-writing-mode: vertical-rl; }"#,
            ),
        ],
    );
    // When the book is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the cycle terminates and both chapters carry the imported mode.
    assert_eq!(
        document
            .blocks
            .iter()
            .map(|block| block.writing_mode)
            .collect::<Vec<_>>(),
        [Some(WritingMode::VerticalRl), Some(WritingMode::VerticalRl)]
    );
}

#[test]
fn public_xhtml_doctype_is_read_and_an_internal_subset_is_not() {
    // Given the XHTML 1.1 public identifier and an internal subset declaring an entity.
    let public = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd"><html><body><p>A</p></body></html>"#;
    let subset = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "x.dtd" [<!ENTITY e "x">]><html><body><p>&e;</p></body></html>"#;
    // When each chapter is parsed.
    let accepted = parse(&minimal_epub(public), Format::Epub, Limits::default()).unwrap();
    let rejected = parse(&minimal_epub(subset), Format::Epub, Limits::default());
    // Then only the identifier-only form is admitted.
    assert_eq!(accepted.blocks[0].text, "A");
    assert!(
        matches!(rejected, Err(Error::Unsupported(_))),
        "{rejected:?}"
    );
}

#[test]
fn a_sheet_reached_through_a_cycle_keeps_its_imports_for_later_chapters() {
    // Given chapter one entering a cycle at a.css and chapter two linking b.css directly.
    let one = r#"<html class="v"><head><link rel="stylesheet" href="a.css"/></head><body><p>A</p></body></html>"#;
    let two = r#"<html class="v"><head><link rel="stylesheet" href="b.css"/></head><body><p>B</p></body></html>"#;
    let bytes = styled_epub(
        &[("one.xhtml", one), ("two.xhtml", two)],
        &[
            (
                "a.css",
                r#"@import "b.css"; .v { writing-mode: vertical-rl; }"#,
            ),
            ("b.css", r#"@import "a.css";"#),
        ],
    );
    // When the book is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the second chapter still receives a.css through b.css's import.
    assert_eq!(
        document.blocks[1].writing_mode,
        Some(WritingMode::VerticalRl)
    );
}

#[test]
fn a_cyclic_shared_sheet_is_parsed_once_for_a_long_book() {
    // Given 300 chapters that all link one sheet of a two-sheet import cycle.
    let chapter = r#"<html class="v"><head><link rel="stylesheet" href="a.css"/></head><body><p>A</p></body></html>"#;
    let names: Vec<String> = (0..300).map(|index| format!("c{index}.xhtml")).collect();
    let chapters: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), chapter)).collect();
    let bytes = styled_epub(
        &chapters,
        &[
            (
                "a.css",
                r#"@import "b.css"; .v { writing-mode: vertical-rl; }"#,
            ),
            ("b.css", r#"@import "a.css";"#),
        ],
    );
    // When the book is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then every chapter carries the mode without exhausting the stylesheet budget.
    assert_eq!(document.blocks.len(), 300);
    assert!(
        document
            .blocks
            .iter()
            .all(|block| block.writing_mode == Some(WritingMode::VerticalRl))
    );
}

#[test]
fn many_linked_roots_sharing_one_import_cycle_stay_within_the_sheet_budget() {
    // Given 100 chapters, each linking its own root sheet that imports a shared two-sheet cycle.
    let names: Vec<String> = (0..100).map(|index| format!("c{index}.xhtml")).collect();
    let bodies: Vec<String> = (0..100)
        .map(|index| format!(r#"<html class="v"><head><link rel="stylesheet" href="r{index}.css"/></head><body><p>A</p></body></html>"#))
        .collect();
    let roots: Vec<String> = (0..100).map(|index| format!("r{index}.css")).collect();
    let chapters: Vec<(&str, &str)> = names
        .iter()
        .zip(&bodies)
        .map(|(name, body)| (name.as_str(), body.as_str()))
        .collect();
    let mut sheets: Vec<(&str, &str)> = roots
        .iter()
        .map(|root| (root.as_str(), r#"@import "a.css";"#))
        .collect();
    sheets.push((
        "a.css",
        r#"@import "b.css"; .v { writing-mode: vertical-rl; }"#,
    ));
    sheets.push(("b.css", r#"@import "a.css";"#));
    let bytes = styled_epub(&chapters, &sheets);
    // When the book is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then every chapter carries the imported mode.
    assert!(
        document
            .blocks
            .iter()
            .all(|block| block.writing_mode == Some(WritingMode::VerticalRl))
    );
}

#[test]
fn an_unreadable_sheet_imported_everywhere_is_skipped_without_failing_the_book() {
    // Given 300 chapters linking a sheet that imports a non-UTF-8 sheet many times.
    let chapter = r#"<html class="v"><head><link rel="stylesheet" href="a.css"/></head><body><p>A</p></body></html>"#;
    let names: Vec<String> = (0..300).map(|index| format!("c{index}.xhtml")).collect();
    let imports = format!(
        "{} .v {{ writing-mode: vertical-rl; }}",
        r#"@import "bad.css";"#.repeat(64)
    );
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("a.css".into(), imports.into_bytes()),
        ("bad.css".into(), vec![0xff; 4096]),
    ];
    let manifest: String = (0..300)
        .map(|index| {
            format!(
                r#"<item id="c{index}" href="c{index}.xhtml" media-type="application/xhtml+xml"/>"#
            )
        })
        .collect();
    let spine: String = (0..300)
        .map(|index| format!(r#"<itemref idref="c{index}"/>"#))
        .collect();
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf"><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    let mut all: Vec<(String, Vec<u8>)> = vec![
        ("META-INF/container.xml".into(), br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#.to_vec()),
        ("EPUB/book.opf".into(), opf.into_bytes()),
    ];
    all.extend(
        names
            .iter()
            .map(|name| (format!("EPUB/{name}"), chapter.as_bytes().to_vec())),
    );
    all.extend(
        entries
            .drain(..)
            .map(|(name, body)| (format!("EPUB/{name}"), body)),
    );
    let borrowed: Vec<_> = all
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_slice(), CompressionMethod::Stored))
        .collect();
    let bytes = archive(&borrowed);
    // When the book is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the unreadable sheet is skipped and the readable rules still apply.
    assert!(
        document
            .blocks
            .iter()
            .all(|block| block.writing_mode == Some(WritingMode::VerticalRl))
    );
}

#[test]
fn a_repeated_stylesheet_link_applies_again_at_its_later_position() {
    // Given links A, B, A where A is vertical and B horizontal for the same class.
    let chapter = r#"<html class="v"><head><link rel="stylesheet" href="a.css"/><link rel="stylesheet" href="b.css"/><link rel="stylesheet" href="a.css"/></head><body><p>A</p></body></html>"#;
    let bytes = styled_epub(
        &[("body.xhtml", chapter)],
        &[
            ("a.css", ".v { writing-mode: vertical-rl; }"),
            ("b.css", ".v { writing-mode: horizontal-tb; }"),
        ],
    );
    // When the chapter is parsed.
    let document = parse(&bytes, Format::Epub, Limits::default()).unwrap();
    // Then the last link, A, decides the cascade.
    assert_eq!(
        document.blocks[0].writing_mode,
        Some(WritingMode::VerticalRl)
    );
}

#[test]
fn manifest_items_aliasing_one_file_are_rejected() {
    // Given two manifest IDs naming the same packaged chapter.
    let bytes = archive(&[
        ("META-INF/container.xml", br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#, CompressionMethod::Stored),
        ("EPUB/book.opf", br#"<package xmlns="http://www.idpf.org/2007/opf"><manifest><item id="a" href="body.xhtml" media-type="application/xhtml+xml"/><item id="b" href="body.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#, CompressionMethod::Stored),
        ("EPUB/body.xhtml", b"<html><body><p>A</p></body></html>", CompressionMethod::Stored),
    ]);
    // When the book is parsed.
    let result = parse(&bytes, Format::Epub, Limits::default());
    // Then the alias is refused instead of multiplying retained paths.
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
}

#[test]
fn authored_ids_beyond_the_identifier_bound_are_refused() {
    // Given a paragraph whose authored ID exceeds the stored identifier bound.
    let chapter = format!(
        r#"<html><body><p id="{}">A<span id="s">B</span></p></body></html>"#,
        "x".repeat(449)
    );
    // When the chapter is parsed.
    let result = parse(&minimal_epub(&chapter), Format::Epub, Limits::default());
    // Then it is refused before the ID is copied into anchors.
    assert!(matches!(result, Err(Error::Limit(_))), "{result:?}");
}

#[test]
fn absent_linked_resources_are_skipped_with_warnings_and_the_text_still_opens() {
    let chapter = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><link rel="stylesheet" href="../../outside.css"/><link rel="stylesheet" href="style/absent.css"/><style>@import "absent-import.css";</style></head><body><p>Before the glyph<img src="../../../gaiji/1-89-54.png" alt="gaiji"/>after it.</p><p>Listed but absent<img src="img/absent.png" alt="figure"/></p></body></html>"#;
    let container = br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>"#;
    let book = |spine: &str| {
        let opf = format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf"><manifest><item id="body" href="body.xhtml" media-type="application/xhtml+xml"/><item id="font" href="fonts/missing.otf" media-type="font/otf"/><item id="figure" href="img/absent.png" media-type="image/png"/><item id="gone" href="gone.xhtml" media-type="application/xhtml+xml"/></manifest><spine>{spine}</spine></package>"#
        );
        archive(&[
            (
                "META-INF/container.xml",
                container,
                CompressionMethod::Stored,
            ),
            ("EPUB/book.opf", opf.as_bytes(), CompressionMethod::Stored),
            (
                "EPUB/body.xhtml",
                chapter.as_bytes(),
                CompressionMethod::Deflated,
            ),
        ])
    };
    let document = parse(
        &book(r#"<itemref idref="body"/>"#),
        Format::Epub,
        Limits::default(),
    )
    .unwrap();
    let texts: Vec<_> = document
        .blocks
        .iter()
        .map(|block| block.text.as_str())
        .collect();
    assert_eq!(
        texts,
        ["Before the glyph", "after it.", "Listed but absent"]
    );
    assert!(document.images.is_empty());
    assert_eq!(
        document.warnings,
        [
            "skipped missing EPUB resource: fonts/missing.otf",
            "skipped missing EPUB resource: img/absent.png",
            "skipped missing EPUB resource: gone.xhtml",
            "skipped missing EPUB image: ../../../gaiji/1-89-54.png",
            "skipped missing EPUB image: img/absent.png",
            "skipped missing EPUB stylesheet: ../../outside.css",
            "skipped missing EPUB stylesheet: EPUB/absent-import.css",
            "skipped missing EPUB stylesheet: EPUB/style/absent.css",
        ]
    );
    // Reading order itself is not optional: a spine item that is absent still fails.
    assert!(matches!(
        parse(&book(r#"<itemref idref="body"/><itemref idref="gone"/>"#), Format::Epub, Limits::default()),
        Err(Error::Invalid(message)) if message == "missing spine item"
    ));
}

#[test]
fn aozora_sample_with_unpackaged_css_scripts_and_gaiji_opens() {
    let document = parse(
        include_bytes!("../../../../tests/fixtures/reader/aozora-missing-resources.epub"),
        Format::Epub,
        Limits::default(),
    )
    .unwrap();
    assert!(
        document
            .blocks
            .iter()
            .any(|block| block.text.contains("転地してゐる義妹へ"))
    );
    assert!(
        document
            .warnings
            .iter()
            .any(|warning| warning.ends_with("../../aozora.css"))
    );
    assert!(
        document
            .warnings
            .iter()
            .any(|warning| warning.contains("gaiji/1-89/1-89-54.png"))
    );
}
