use super::*;
use crate::archive::resolve;
#[test]
fn archive_rejects_traversal_absolute_windows_and_encoded_paths() {
    // Given actual ZIPs carrying unsafe resource names.
    for name in [
        "../escape",
        "/absolute",
        "C:\\escape",
        "EPUB/../../escape",
        "EPUB\\escape",
        "%2e%2e/escape",
    ] {
        let bytes = archive(&[(name, b"x", CompressionMethod::Stored)]);
        // When archive admission reads the central and local headers.
        let result = parse(&bytes, Format::Epub, Limits::default());
        // Then no extraction path is admitted.
        assert!(
            matches!(result, Err(Error::Invalid(_))),
            "{name}: {result:?}"
        );
    }
}

/// Both are whole files. Calling them damaged would send the learner for the same one again.
#[test]
fn a_locked_book_is_told_apart_from_a_damaged_one() {
    let lock = ("META-INF/encryption.xml", b"<encryption/>".as_slice());
    let bytes = archive(&[(lock.0, lock.1, CompressionMethod::Stored)]);
    let result = parse(&bytes, Format::Epub, Limits::default());
    assert!(matches!(result, Err(Error::Locked)), "{result:?}");
}

#[test]
fn archive_rejects_bombs_before_inflating_declared_expansion() {
    // Given a real deflated entry within the byte limit but over the ratio limit.
    let bytes = archive(&[("bomb", &vec![b'a'; 256 * 1024], CompressionMethod::Deflated)]);
    // When admission inspects the declared compressed/expanded sizes.
    let result = parse(&bytes, Format::Epub, Limits::default());
    // Then it rejects the bomb rather than allocating its expanded content.
    assert!(matches!(result, Err(Error::Limit("ZIP expansion ratio"))));
}

#[test]
fn archive_rejects_entry_count_before_central_directory_collection() {
    // Given a real archive exceeding the entry budget.
    let names: Vec<_> = (0..2048).map(|index| format!("entry-{index}")).collect();
    let entries: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), b"x".as_slice(), CompressionMethod::Stored))
        .collect();
    let bytes = archive(&entries);
    // When the standard footer is admitted before ZipArchive construction.
    let result = parse(&bytes, Format::Epub, Limits::default());
    // Then the declared 2049 entries fail the 2048-entry policy.
    assert!(matches!(result, Err(Error::Limit("archive entries"))));
}

#[test]
fn archive_rejects_oversized_entry_and_aggregate_expanded_bytes() {
    // Given stored entries that cannot rely on compression-ratio rejection.
    let bytes = archive(&[(
        "large",
        &vec![b'a'; 8 * 1024 * 1024 + 1],
        CompressionMethod::Stored,
    )]);
    // When per-entry admission runs.
    let result = parse(&bytes, Format::Epub, Limits::default());
    // Then size and independently constrained aggregate limits are both enforced.
    assert!(matches!(result, Err(Error::Limit("entry bytes"))));
    let limits = Limits {
        expanded_bytes: 40,
        ..Limits::default()
    };
    assert!(matches!(
        parse(EPUB, Format::Epub, limits),
        Err(Error::Limit("expanded bytes"))
    ));
}

#[test]
fn archive_rejects_symlinks_and_inconsistent_local_header_names() {
    // Given a ZIP symlink and a separately corrupted local-header name.
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer
        .add_symlink("link", "../escape", SimpleFileOptions::default())
        .unwrap();
    let symlink = writer.finish().unwrap().into_inner();
    // When normal archive admission runs.
    let result = parse(&symlink, Format::Epub, Limits::default());
    // Then symlinks and header-smuggling attempts fail.
    assert!(
        matches!(result, Err(Error::Unsupported("archive symlink"))),
        "{result:?}"
    );
    let mut changed = archive(&[("safe", b"x", CompressionMethod::Stored)]);
    let local_name = changed.windows(4).position(|part| part == b"safe").unwrap();
    changed[local_name..local_name + 4].copy_from_slice(b"gone");
    assert!(matches!(
        parse(&changed, Format::Epub, Limits::default()),
        Err(Error::Zip(_))
    ));
}

#[test]
fn href_resolution_rejects_external_and_archive_escape_targets() {
    // Given root-crossing and external resource references.
    for href in [
        "../../outside",
        "%2e%2e/%2e%2e/outside",
        "https://example.test/book",
        "file:///etc/passwd",
        "..\\outside",
    ] {
        // When resolving relative to the OPF.
        let result = resolve("EPUB/package.opf", href);
        // Then no ambient filesystem or network resource can be addressed.
        assert!(result.is_err(), "{href}");
    }
    assert_eq!(
        resolve("EPUB/package.opf", "chapter%20one.xhtml").unwrap(),
        "EPUB/chapter one.xhtml"
    );
}

#[test]
fn forged_zip_footer_counts_and_corrupt_payload_are_rejected() {
    // Given an actual archive with an exaggerated count, and one with broken CRC.
    let original = archive(&[("safe", b"payload", CompressionMethod::Stored)]);
    let footer = original
        .windows(4)
        .rposition(|part| part == b"PK\x05\x06")
        .unwrap();
    let mut count = original.clone();
    count[footer + 8..footer + 12].copy_from_slice(&[0xfe, 0xff, 0xfe, 0xff]);
    // When the bounded ZIP admission path runs.
    let result = parse(&count, Format::Epub, Limits::default());
    // Then count amplification is rejected before archive allocation.
    assert!(matches!(result, Err(Error::Limit("archive entries"))));
    // Entries inflate when read, so the corrupt payload is the spine chapter the parse reads.
    let mut corrupt = minimal_epub("<html><body><p>payload</p></body></html>");
    let payload = corrupt
        .windows(7)
        .position(|part| part == b"payload")
        .unwrap();
    corrupt[payload] = b'X';
    assert!(matches!(
        parse(&corrupt, Format::Epub, Limits::default()),
        Err(Error::Io(_)) | Err(Error::Zip(_))
    ));
}

#[test]
fn entry_names_beyond_the_stored_identifier_bound_are_refused() {
    // Given a packaged entry whose name exceeds storage's 512-byte identifier bound.
    let long = format!("EPUB/{}.xhtml", "x".repeat(512));
    let bytes = archive(&[(long.as_str(), b"<html/>", CompressionMethod::Stored)]);
    // When the book is read.
    let result = parse(&bytes, Format::Epub, Limits::default());
    // Then it is refused before any block copies the name.
    assert!(matches!(result, Err(Error::Limit(_))), "{result:?}");
}

#[test]
fn a_forged_size_zip_bomb_fails_after_its_declared_bytes() {
    // Given a 33 KB EPUB whose chapter declares 1 KiB in both headers but inflates to 32 MiB.
    let bomb = include_bytes!("../../../../tests/fixtures/reader/zip-bomb.epub");
    // When the chapter is streamed under its admitted declared size.
    let result = parse(bomb, Format::Epub, Limits::default());
    // Then reading stops one byte past the declaration instead of inflating the payload
    // (the ZIP reader's size check and the archive's bound meet at that same byte).
    assert!(
        matches!(&result, Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::InvalidData),
        "{result:?}"
    );
}

#[test]
fn a_large_real_book_streams_every_spine_chapter() {
    // Given Project Gutenberg's public-domain War and Peace (#2600, about 370 XHTML spine
    // items), with only its front-matter contents <table> removed (tables are unsupported).
    let book = include_bytes!("../../../../tests/fixtures/reader/war-and-peace-pg2600.epub");
    // When it is parsed one spine chapter at a time.
    let document = parse(book, Format::Epub, Limits::default()).unwrap();
    // Then the whole reading order and its text survive.
    assert!(document.spine.len() > 300, "{}", document.spine.len());
    assert!(document.blocks.len() > 10_000, "{}", document.blocks.len());
    assert!(
        document
            .blocks
            .iter()
            .any(|block| block.text.contains("Well, Prince, so Genoa and Lucca"))
    );
}
