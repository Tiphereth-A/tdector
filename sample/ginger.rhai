// The Ginger dictionary separates the keyword and definition with a tab.
// Ordinary sentences use whitespace alone.
fn tokenize(line) {
    let words = line.split();
    if !line.contains("\t") {
        return words;
    }

    let tokens = [];
    for (word, index) in words {
        // Preserve the keyword and part-of-speech abbreviation (e.g. "k.").
        if index < 2 {
            tokens.push(word);
            continue;
        }
        let stem = if word.ends_with(".") { word[0..word.len()-1] } else { word };

        // Match the annotated project's word boundaries for these joined forms.
        tokens += switch stem {
            "jel" => ["je", "l"],
            "jef" => ["je", "f"],
            "jeqr" => ["je", "qr"],
            "jehuzu" => ["je", "huzu"],
            "sjeep" => ["sje", "ep"],
            "ppjefam" => ["ppje", "fam"],
            _ => [stem],
        };
    }
    tokens
}
