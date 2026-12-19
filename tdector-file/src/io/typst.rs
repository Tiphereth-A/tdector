use crate::project::Project;

pub fn escape_typst(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '[' | ']' | '#' | '*' | '_' | '`' | '$' | '\\' | '@' | '<' | '>' | '{' | '}' | '"'
            | '~' | '=' | '&' => {
                result.push('\\');
                result.push(c);
            }
            '\r' | '\n' => {}
            _ => result.push(c),
        }
    }
    result
}

#[must_use]
pub fn generate_typst_content(project: &Project) -> String {
    let mut content = String::new();
    content.push_str("#set page(paper: \"a4\")\n");
    content.push_str("#set text(size: 12pt)\n");
    content.push_str(&format!("= {}\n\n", escape_typst(&project.project_name)));

    for segment in &project.segments {
        content.push_str("#block(inset: 10pt, stroke: none)[\n  ");

        for (index, token) in segment.tokens.iter().enumerate() {
            // Match the GUI's annotation: derived tokens inherit their base gloss
            // and show each formation description in chain order.
            let base_word = token.base_word.as_ref().unwrap_or(&token.original);
            let gloss_text = project
                .vocabulary
                .get(base_word)
                .map(|s| s.as_str())
                .unwrap_or("");
            let formations: Vec<_> = token
                .formation_rule_indices
                .iter()
                .filter_map(|index| project.formation_rules.get(*index))
                .map(|rule| rule.description.as_str())
                .collect();
            let gloss = if formations.is_empty() {
                escape_typst(gloss_text)
            } else {
                escape_typst(&format!("{} ({})", gloss_text, formations.join("; ")))
            };
            let (prefix, word, suffix) = segment.word_parts(index);
            let prefix = escape_typst(prefix);
            let original = escape_typst(word);
            let suffix = escape_typst(suffix);

            content.push_str(&format!(
                r#"#box(stack(dir: ttb, align(center, text(size: 8pt)[{gloss}]), v(0.5em), align(center)[{prefix}{original}{suffix}])) #h(5pt) "#
            ));
        }
        content.push_str("\n\n");

        let trans = if segment.translation.is_empty() {
            String::new()
        } else {
            escape_typst(&segment.translation)
        };
        content.push_str(&format!("  *trans:* {trans}\n]\n#v(1em)\n"));
    }

    content
}
