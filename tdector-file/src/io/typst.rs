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

        for group in segment.word_groups() {
            if group.start > 0 {
                content.push_str(" #h(5pt) ");
            }
            // A wide gloss must not open a gap inside a joined word.
            let mut glosses = Vec::new();
            let mut text = String::new();
            for index in group {
                let token = &segment.tokens[index];
                let base = token.base_word.as_ref().unwrap_or(&token.original);
                let mut gloss = project.vocabulary.get(base).cloned().unwrap_or_default();
                let formations: Vec<_> = token
                    .formation_rule_indices
                    .iter()
                    .filter_map(|index| project.formation_rules.get(*index))
                    .map(|rule| rule.description.as_str())
                    .collect();
                if !formations.is_empty() {
                    gloss.push_str(&format!(" ({})", formations.join("; ")));
                }
                if !gloss.is_empty() {
                    glosses.push(escape_typst(&gloss));
                }
                let (prefix, word, suffix) = segment.word_parts(index);
                text.push_str(prefix);
                text.push_str(word);
                text.push_str(suffix);
            }
            let gloss = glosses.join(" ");
            // Typst markup collapses spaces and rewrites punctuation such as
            // "--". A string preserves the tokenizer's literal boundaries.
            let text = text.replace('\\', r"\\").replace('"', r#"\""#);
            content.push_str(&format!(
                r#"#box(stack(dir: ttb, align(center, text(size: 8pt)[{gloss}]), v(0.5em), align(center, "{text}")))"#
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
