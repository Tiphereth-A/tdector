// The Ginger dictionary separates the keyword and definition with a tab.
fn tokenize(line) {
    let dictionary = line.contains("\t");
    let tokens = [];
    for (word, index) in line.split() {
        // Preserve the keyword and part-of-speech abbreviation (e.g. "k.").
        if dictionary && index < 2 {
            tokens.push([0, word]);
            continue;
        }
        let final_dot = word.ends_with(".");
        let stem = if final_dot { word[0..word.len()-1] } else { word };

        if stem != "" {
            let parts = if dictionary { split_joined(stem) } else { [stem] };
            for part in parts {
                tokens.push([0, part]);
            }
        }
        if final_dot {
            tokens.push([1, "."]);
        }
    }
    tokens
}

// Match the annotated dictionary's word boundaries for these joined forms.
fn split_joined(word) {
    switch word {
        "jel" => ["je", "l"],
        "jef" => ["je", "f"],
        "jeqr" => ["je", "qr"],
        "jehuzu" => ["je", "huzu"],
        "sjeep" => ["sje", "ep"],
        "ppjefam" => ["ppje", "fam"],
        _ => [word],
    }
}
