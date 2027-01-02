use serde_json::json;
use tdector_file::io::generate_typst_content;
use tdector_file::project::{Project, Segment, Token, load_project_from_json};

fn assign_words(project: &mut Project, glosses: &[(&str, &str)]) {
    for token in &mut project.segments[0].tokens {
        token.word_id = project
            .words
            .insert(token.original.clone(), String::new(), None)
            .expect("insert token");
        if let Some((_, gloss)) = glosses.iter().find(|(word, _)| *word == token.original) {
            project.words.set_gloss(token.word_id, (*gloss).into());
        }
    }
}

fn derived_project() -> Project {
    load_project_from_json(json!({
        "version": 2,
        "project_name": "Script study",
        "formation": [
            {
                "description": "Script [PUA]",
                "type": "nonmorphological",
                "command": "fn transform(word) { \"\u{f0010}\" }"
            },
            {
                "description": "plural_*",
                "type": "inflection",
                "command": "fn transform(word) { word + \"[s]\" }"
            }
        ],
        "vocabulary": {
            "original": [
                {"word": "stem", "meaning": "stone [gift] #power"},
                {"word": "\u{f0010}", "meaning": "unrelated surface gloss"}
            ],
            "formatted": [{"word": [0, 0]}, {"word": [0, 0, 1]}]
        },
        "sentences": [{"words": [0, -1, -2], "meaning": "Three forms."}]
    }))
    .expect("valid script-mapping and suffix chains should load")
}

#[test]
fn typst_exports_derived_base_gloss_and_escaped_formation_chain() {
    let project = derived_project();
    let output = generate_typst_content(&project);

    assert!(output.contains(r"text(size: 8pt)[stone \[gift\] \#power (Script \[PUA\])])"));
    assert!(
        output.contains(r"text(size: 8pt)[stone \[gift\] \#power (Script \[PUA\]; plural\_\*)])")
    );
    assert!(output.contains("align(center, \"\u{f0010}\")"));
    assert!(output.contains("align(center, \"\u{f0010}[s]\")"));
    assert!(!output.contains("unrelated surface gloss"));
}

#[test]
fn typst_uses_the_current_shared_gloss_for_every_derived_form() {
    let mut project = derived_project();
    let stem = project.segments[0].tokens[0].word_id;
    assert!(project.words.set_gloss(stem, "new meaning".into()));
    let output = generate_typst_content(&project);

    assert_eq!(output.matches("text(size: 8pt)[new meaning").count(), 3);
    assert!(!output.contains("stone"));
    assert!(output.contains(r"new meaning (Script \[PUA\]; plural\_\*)"));
}

#[test]
fn typst_preserves_plain_tokens_empty_glosses_and_text_escaping() {
    let mut project = Project {
        project_name: "Plain [study]".into(),
        segments: vec![Segment {
            tokens: vec![
                Token {
                    original: "#word".into(),
                    ..Default::default()
                },
                Token {
                    original: "unknown".into(),
                    ..Default::default()
                },
            ],
            translation: "A [translation] #tag.\n".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assign_words(&mut project, &[("#word", "literal_*\r\n")]);
    let output = generate_typst_content(&project);

    assert_eq!(
        output,
        concat!(
            "#set page(paper: \"a4\")\n",
            "#set text(size: 12pt)\n",
            "= Plain \\[study\\]\n\n",
            "#block(inset: 10pt, stroke: none)[\n  ",
            "#box(stack(dir: ttb, align(center, text(size: 8pt)[literal\\_\\*]), v(0.5em), align(center, \"#word\"))) #h(5pt) ",
            "#box(stack(dir: ttb, align(center, text(size: 8pt)[]), v(0.5em), align(center, \"unknown\")))",
            "\n\n  *trans:* A \\[translation\\] \\#tag.\n]\n#v(1em)\n"
        )
    );
}

#[test]
fn typst_adds_default_gaps_only_at_implicit_word_boundaries() {
    let segment = Segment {
        tokens: ["12", "30", "ab", "cd", "well", "being", "東", "京", "end"]
            .map(|word| Token {
                original: word.into(),
                ..Default::default()
            })
            .into(),
        separators: [
            (0, ":".into()),
            (2, String::new()),
            (4, "-".into()),
            (6, String::new()),
            (7, ". ".into()),
            (8, "!".into()),
        ]
        .into(),
        ..Default::default()
    };
    let mut project = Project {
        segments: vec![segment],
        ..Default::default()
    };
    assign_words(&mut project, &[("12", "twelve"), ("30", "thirty")]);
    let joined = generate_typst_content(&project);
    assert!(joined.contains("text(size: 8pt)[twelve thirty]"));
    for text in ["12:30", "abcd", "well-being", "東京. end!"] {
        assert!(
            joined.contains(&format!("align(center, \"{text}\")")),
            "{joined}"
        );
    }
    assert_eq!(joined.matches("#h(5pt)").count(), 3);

    project.segments[0].separators.remove(&2);
    let spaced = generate_typst_content(&project);
    assert!(spaced.contains("align(center, \"ab\"))) #h(5pt) #box("));
    assert!(spaced.contains("align(center, \"cd\")"));
    assert_eq!(spaced.matches("#h(5pt)").count(), 4);

    project.segments[0].separators.insert(2, "  --  ".into());
    project.segments[0].leading_separator = "\"".into();
    project.segments[0].separators.insert(1, "\\\"".into());
    let literal = generate_typst_content(&project);
    assert!(literal.contains(r#"align(center, "\"12:30\\\"ab  --  cd")"#));
    assert_eq!(literal.matches("#h(5pt)").count(), 2);
}
