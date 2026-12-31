use super::*;

const NAMES: [(&str, &str); 25] = [
    ("form/bern", "Bern/name/place\tBern\t-\t0"),
    ("form/lukas", "Lukas/name/person\tLukas\tfirst\t0"),
    ("form/hamburg", "Hamburg/name/place\tHamburg\t-\t0"),
    ("form/ham", "haben/verb\tham\tpi1p pi3p\t90"),
    ("form/burg", "Burg/noun/die\tBurg\tns gs ds as\t90"),
    ("form/frau", "Frau/noun/die\tFrau\tns gs ds as\t9000"),
    ("form/herr", "Herr/noun/der\tHerr\tns\t9000"),
    (
        "form/zeit",
        "Zeit/noun/die\tZeit\tns gs ds as\t9000\nZeit/name/person\tZeit\tfamily\t0",
    ),
    (
        "form/klein",
        "klein/adjective\tklein\tpos-\t900\nKlein/name/person\tKlein\tfamily\t0",
    ),
    (
        "form/koch",
        "Koch/noun/der\tKoch\tns ds as\t900\nKoch/name/person\tKoch\talone family\t0",
    ),
    (
        "form/richter",
        "Richter/noun/der\tRichter\tns ds as np gp ap\t900\nRichter/name/person\tRichter\talone family\t0",
    ),
    (
        "form/rose",
        "Rose/noun/die\tRose\tns gs ds as\t900\nRose/name/person\tRose\tone first\t0",
    ),
    (
        "form/halle",
        "Halle/noun/die\tHalle\tns gs ds as\t900\nHalle/name/place\tHalle\tthere\t0",
    ),
    (
        "form/elbe",
        "Elbe/noun/die\tElbe\tns gs ds as\t9\nElbe/name/place\tElbe\tmostly alone there article\t0",
    ),
    ("form/in", "in/preposition\tin\t-\t9000"),
    ("form/ist", "sein/verb\tist\tpi3s\t9000"),
    ("form/heißt", "heißen/verb\theißt\tpi2s pi3s pi2p\t900"),
    ("form/schwarze", "schwarz/adjective\tschwarze\tpos-e\t900"),
    (
        "form/meer",
        "Meer/noun/das\tMeer\tns ds as\t900\nSchwarzes Meer/name/place\tSchwarze Meer\t-\t0",
    ),
    (
        "form/kurz",
        "kurz/adjective\tkurz\tpos-\t900\nKurz/name/person\tKurz\tfamily\t0",
    ),
    (
        "form/mark",
        "Mark/noun/die\tMark\tns gs ds as np gp dp ap\t900\nMark/name/person\tMark\tmostly alone first\t0",
    ),
    (
        "form/milliarden",
        "Milliarde/noun/die\tMilliarden\tnp gp dp ap\t90",
    ),
    (
        "form/jonas",
        "Jona/name/person\tJonas\tfirst\t0\nJonas/name/person\tJonas\tfirst\t0",
    ),
    (
        "form/lena",
        "Lena/name/person\tLena\tfirst\t0\nLena/name/place\tLena\tknown article\t0",
    ),
    (
        "form/clinton",
        "Clinton/name/person\tClinton\tfamily\t0\nClinton/name/place\tClinton\t-\t0",
    ),
];

fn found_at(text: &str, piece: &str) -> Vec<String> {
    let mut words = NAMES.to_vec();
    words.push(("form/heisst", NAMES[16].1));
    let found = read_with(&with_words(Fixture::load(), &words), text);
    let here = at(&found, &[place(text, piece, 0)]);
    here.iter()
        .flat_map(|one| names(one))
        .map(String::from)
        .collect()
}

#[test]
fn a_name_is_named_as_one_and_is_no_compound() {
    for (text, piece, name) in [
        ("Lukas kommt.", "Lukas", "de:name/Lukas/person"),
        ("Er ist in Bern.", "Bern", "de:name/Bern/place"),
        ("Er ist in Hamburg.", "Hamburg", "de:name/Hamburg/place"),
        (
            "Er sieht das Schwarze Meer.",
            "Schwarze Meer",
            "de:name/Schwarzes Meer/place",
        ),
    ] {
        assert_eq!(found_at(text, piece), [name], "{piece} in {text}");
    }
    assert_eq!(
        found_at("Er sieht das Schwarze Meer.", "Meer"),
        ["de:word/Meer/noun/das"],
        "its words stay words"
    );
}

#[test]
fn the_sentence_says_whether_a_word_is_a_name() {
    let (koch, cook) = ("de:name/Koch/person", "de:word/Koch/noun/der");
    let (rose, flower) = ("de:name/Rose/person", "de:word/Rose/noun/die");
    let (halle, hall) = ("de:name/Halle/place", "de:word/Halle/noun/die");
    let (elbe, elf) = ("de:name/Elbe/place", "de:word/Elbe/noun/die");
    for (text, piece, wanted) in [
        ("Frau Klein kommt.", "Klein", vec!["de:name/Klein/person"]),
        ("Herr Koch kommt.", "Koch", vec![koch]),
        ("Die Frau Koch kommt.", "Koch", vec![koch, cook]),
        ("Herr Zeit kommt.", "Zeit", vec!["de:name/Zeit/person"]),
        ("Die Frau hat Zeit.", "Zeit", vec!["de:word/Zeit/noun/die"]),
        (
            "Er sieht die Frau Zeit.",
            "Zeit",
            vec!["de:word/Zeit/noun/die"],
        ),
        ("Lukas Koch kommt.", "Koch", vec![koch]),
        ("Er heißt Koch.", "Koch", vec![koch, cook]),
        ("Der Koch kommt.", "Koch", vec![cook]),
        ("Er ist Koch.", "Koch", vec![cook]),
        (
            "Herr Richter kommt.",
            "Richter",
            vec!["de:name/Richter/person", "de:word/Richter/noun/der"],
        ),
        ("Rose kommt.", "Rose", vec![rose, flower]),
        ("Die Rose kommt.", "Rose", vec![flower]),
        ("Er ist in Halle.", "Halle", vec![halle, hall]),
        ("Er ist in der Halle.", "Halle", vec![hall]),
        ("Er sieht die Elbe.", "Elbe", vec![elbe, elf]),
        (
            "Er sieht Mark.",
            "Mark",
            vec!["de:name/Mark/person", "de:word/Mark/noun/die"],
        ),
        ("Er hat 5 Mark.", "Mark", vec!["de:word/Mark/noun/die"]),
        (
            "Er hat Milliarden Mark.",
            "Mark",
            vec!["de:word/Mark/noun/die"],
        ),
        ("Jonas kommt.", "Jonas", vec!["de:name/Jonas/person"]),
        ("Clinton kommt.", "Clinton", vec!["de:name/Clinton/person"]),
        ("Lena kommt.", "Lena", vec!["de:name/Lena/person"]),
        ("Die Lena ist tief.", "Lena", vec!["de:name/Lena/place"]),
        (
            "Er ist in Clinton.",
            "Clinton",
            vec!["de:name/Clinton/place"],
        ),
        (
            "Kurz ist der Tisch.",
            "Kurz",
            vec!["de:word/kurz/adjective"],
        ),
    ] {
        assert_eq!(found_at(text, piece), wanted, "{piece} in {text}");
    }
}

#[test]
fn a_name_says_what_it_is_and_nobody_is_asked_about_it() {
    let fixture = with_words(Fixture::load(), &NAMES);
    let asked = |name: &str| {
        let input = json!({"of": "items", "items": [name], "seen": []});
        let page: LinksPage = serde_json::from_value(call(&fixture, "links", input)?).unwrap();
        page.check(&language(), false).unwrap();
        Ok::<_, String>(page.items.into_iter().next().unwrap())
    };
    for (name, label, title) in [
        ("de:name/Bern/place", "Name of a place", "Bern"),
        ("de:name/Klein/person", "Name of a person", "Klein"),
        (
            "de:name/Schwarzes Meer/place",
            "Name of a place",
            "Schwarzes Meer",
        ),
    ] {
        let item = asked(name).unwrap();
        assert_eq!(
            (item.label.as_str(), item.shown[0].v.as_str()),
            (label, title)
        );
        assert!(item.links.is_empty() && item.listed.is_none() && item.not_studied);
        let input = json!({"item": name, "own": null, "links": [], "options": null});
        let page: AskPage = serde_json::from_value(call(&fixture, "ask", input).unwrap()).unwrap();
        assert!(page.questions.is_empty() && page.left_out.is_empty());
    }
    for unknown in ["de:name/Bern/person", "de:name/Quark/place", "de:name/Bern"] {
        assert!(asked(unknown).is_err(), "{unknown}");
    }
}
