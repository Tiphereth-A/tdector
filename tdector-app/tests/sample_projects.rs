use tdector_app::Session;

#[test]
fn epigraph_matches_the_right_to_left_inscriptions() {
    let mut session = Session::default();
    session
        .load_json(include_str!("../../sample/epigraph.json"))
        .expect("Epigraph project");
    let project = session.project();
    let lines: Vec<_> = include_str!("../../sample/epigraph.txt").lines().collect();
    assert_eq!(project.segments.len(), lines.len());
    for (segment, line) in project.segments.iter().zip(&lines) {
        let words: Vec<_> = segment.tokens.iter().map(|t| t.original.as_str()).collect();
        assert_eq!(words.join(" "), *line);
        for token in &segment.tokens {
            let mut chars = token.original.chars();
            if project.formation(token).is_some() {
                assert!(matches!(chars.next_back(), Some('\u{f0000}'..='\u{f0006}')));
            }
            assert!(chars.all(|c| matches!(c, '\u{f0007}'..='\u{f0040}')));
        }
    }

    // Statue, in visual order: RI NA + singular mark, GI BU GU, NA MI.
    assert_eq!(
        lines[6],
        "\u{f0024}\u{f001b}\u{f0000} \u{f0010}\u{f000a}\u{f0012} \u{f001b}\u{f0018}"
    );
    // Tablet alpha has 3154 at the right and the same "create" as the obelisk.
    assert!(lines[13].ends_with("\u{f003b}\u{f003c}\u{f0038}\u{f003a}"));
    let tablet = &project.segments[13].tokens[0];
    let obelisk = &project.segments[0].tokens[6];
    assert_eq!(
        project
            .words
            .ancestors(tablet.word_id)
            .last()
            .map(|w| w.spelling.as_str()),
        Some("\u{f001f}\u{f002f}\u{f0032}")
    );
    assert_eq!(
        project.words.ancestors(tablet.word_id).last(),
        project.words.ancestors(obelisk.word_id).last()
    );
}

#[test]
fn bundled_projects_load_and_roundtrip_through_the_headless_api() {
    for name in ["ginger", "epigraph"] {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sample/{name}.json"));
        let json = std::fs::read_to_string(path).expect("bundled sample");
        let stored: serde_json::Value = serde_json::from_str(&json).expect("sample JSON");
        assert_eq!(
            stored["version"],
            tdector_core::consts::domain::PROJECT_VERSION,
            "{name}"
        );
        assert!(stored.get("glosses").is_none(), "{name}");
        assert!(
            stored["words"]
                .as_array()
                .expect("word records")
                .iter()
                .all(|w| w["gloss"].is_string()),
            "{name}"
        );
        let mut session = Session::default();
        session
            .load_json(&json)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!session.project().segments.is_empty(), "{name}");
        assert!(!session.is_dirty(), "{name}");
        let snapshot = session.save_snapshot().expect("save bundled sample");
        let mut reloaded = Session::default();
        reloaded
            .load_json(std::str::from_utf8(&snapshot.bytes).expect("JSON"))
            .expect("reload bundled sample");
        assert_eq!(
            snapshot.bytes,
            reloaded.save_snapshot().expect("resave").bytes,
            "{name}"
        );
    }
}
