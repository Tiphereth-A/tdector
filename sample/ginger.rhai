// The Ginger dictionary separates the keyword and definition with a tab.
fn tokenize(line) {
    if !line.contains("\t") {
        return tokenize_sentence(line);
    }

    let tokens = [];
    let words = line.split();
    for (word, index) in words {
        // Preserve the keyword and part-of-speech abbreviation (e.g. "k.").
        if index < 2 {
            tokens.push([0, word]);
            continue;
        }
        let final_dot = word.ends_with(".");
        let stem = if final_dot { word[0..word.len()-1] } else { word };

        if stem != "" {
            tokens.push([0, stem]);
        }
        if final_dot {
            let boundary = if index + 1 < words.len() { ". " } else { "." };
            tokens.push([1, boundary]);
        }
    }
    tokens
}

// Keep punctuation and its surrounding spaces together. A single space
// between words is already implicit in the project format.
fn tokenize_sentence(line) {
    let tokens = [];
    let category = 0;
    let part = "";
    for ch in line {
        let next = if " .()@―".contains(ch) { 1 } else { 0 };
        if next != category {
            if part != "" && part != " " {
                tokens.push([category, part]);
            }
            category = next;
            part = "";
        }
        part += ch;
    }
    if part != "" {
        tokens.push([category, part]);
    }
    tokens
}
