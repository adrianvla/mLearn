use crate::svg_in_writing;

fn written(svg: &str) -> Option<String> {
    let bytes = svg_in_writing(svg.as_bytes(), "zh-Hant")?;
    Some(String::from_utf8(bytes).unwrap())
}

#[test]
fn the_root_of_a_picture_gets_the_writing_and_nothing_else_changes() {
    for (svg, expected) in [
        ("<svg/>", "<svg xml:lang=\"zh-Hant\"/>"),
        (
            "<svg width=\"9\"><text lang=\"ja\">骨</text></svg>",
            "<svg xml:lang=\"zh-Hant\" width=\"9\"><text lang=\"ja\">骨</text></svg>",
        ),
        (
            "<s:svg xmlns:s=\"http://www.w3.org/2000/svg\"><s:text>骨</s:text></s:svg>",
            "<s:svg xml:lang=\"zh-Hant\" xmlns:s=\"http://www.w3.org/2000/svg\"><s:text>骨</s:text></s:svg>",
        ),
        (
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- <svg> -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"svg11.dtd\">\n<svg\n>骨</svg>\n",
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- <svg> -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"svg11.dtd\">\n<svg xml:lang=\"zh-Hant\"\n>骨</svg>\n",
        ),
    ] {
        assert_eq!(written(svg).as_deref(), Some(expected));
    }
}

#[test]
fn a_picture_that_names_its_language_or_is_broken_stays_as_it_is() {
    for svg in [
        "<svg lang=\"ja\">骨</svg>",
        "<svg xml:lang='ja'>骨</svg>",
        "<svg><text>骨</svg>",
        "<svg><text>骨</text>",
        "<svg width=\"9\" width=\"9\">骨</svg>",
        "<svg/><svg/>",
        "<html><svg/></html>",
        "骨",
        "",
        "<?xml version=\"1.0\" encoding=\"Big5\"?><svg/>",
    ] {
        assert_eq!(written(svg), None, "{svg}");
    }
    assert_eq!(svg_in_writing(b"<svg>\xff</svg>", "zh-Hant"), None);
}
