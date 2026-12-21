use std::ops::Range;

use tdector_app::Session;
use tdector_eval::{TokenizationRule, TokenizedLine};

use super::state::AsyncFileResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Sentences,
    Dictionary,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sentences => "sentences",
            Self::Dictionary => "dictionary",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum ImportTarget {
    Text(Source),
    Script,
}

/// Keep the original input for import and index the nonblank lines for scrolling.
#[derive(Default)]
pub(crate) struct ImportFile {
    pub name: String,
    pub text: String,
    lines: Vec<Range<usize>>,
}

impl ImportFile {
    pub fn new(name: String, text: String) -> Self {
        let mut offset = 0;
        let lines = text
            .split_inclusive('\n')
            .filter_map(|raw| {
                let start = offset;
                offset += raw.len();
                let line = raw.lines().next()?;
                (!line.trim().is_empty()).then_some(start..start + line.len())
            })
            .collect();
        Self { name, text, lines }
    }

    pub fn count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> &str {
        &self.text[self.lines[index].clone()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tokenizer {
    Words,
    Characters,
    Custom,
}

pub(crate) struct ImportDialog {
    pub revision: u64,
    pub sentences: ImportFile,
    pub dictionary: ImportFile,
    pub replace_text: bool,
    // The receiver belongs to this dialog. Closing it also discards late picker results.
    pub pending_read: Option<AsyncFileResult<(ImportTarget, String, String)>>,
    pub tokenizer: Tokenizer,
    pub custom_script: String,
    pub selected: Option<(Source, usize)>,
    pub test_text: String,
    pub preview: tdector_app::Result<TokenizedLine>,
}

impl ImportDialog {
    pub fn new(revision: u64) -> Self {
        Self {
            revision,
            sentences: ImportFile::default(),
            dictionary: ImportFile::default(),
            replace_text: false,
            pending_read: None,
            tokenizer: Tokenizer::Words,
            custom_script: TokenizationRule::default_whitespace()
                .command
                .trim()
                .to_owned(),
            selected: None,
            test_text: String::new(),
            preview: Ok(TokenizedLine::default()),
        }
    }

    pub fn name(&self) -> &str {
        if self.sentences.name.is_empty() {
            &self.dictionary.name
        } else {
            &self.sentences.name
        }
    }

    pub fn file(&self, source: Source) -> &ImportFile {
        match source {
            Source::Sentences => &self.sentences,
            Source::Dictionary => &self.dictionary,
        }
    }

    pub fn set_file(&mut self, source: Source, file: ImportFile) {
        match source {
            Source::Sentences => self.sentences = file,
            Source::Dictionary => self.dictionary = file,
        }
        self.select_first_line(source);
    }

    pub fn set_script(&mut self, script: String) {
        self.custom_script = script;
        self.tokenizer = Tokenizer::Custom;
        self.refresh_preview();
    }

    pub fn select_first_line(&mut self, source: Source) {
        let selected = [source, Source::Sentences, Source::Dictionary]
            .into_iter()
            .find(|&s| self.file(s).count() > 0);
        if let Some(s) = selected {
            self.select_line(s, 0);
        } else {
            self.selected = None;
            self.test_text.clear();
            self.preview = Ok(TokenizedLine::default());
        }
    }

    pub fn select_line(&mut self, source: Source, index: usize) {
        self.selected = Some((source, index));
        self.test_text = self.file(source).line(index).to_owned();
        self.refresh_preview();
    }

    pub fn rule(&self) -> TokenizationRule {
        match self.tokenizer {
            Tokenizer::Words => TokenizationRule::default_whitespace(),
            Tokenizer::Characters => TokenizationRule::default_character(),
            Tokenizer::Custom => TokenizationRule {
                description: "Custom tokenization".into(),
                command: self.custom_script.clone(),
                cached_ast: tdector_eval::default_cached_ast(),
            },
        }
    }

    pub fn refresh_preview(&mut self) {
        self.preview = Session::preview_tokenization(&self.rule(), &self.test_text);
    }

    pub fn can_import(&self) -> bool {
        self.pending_read.is_none() && (self.sentences.count() > 0 || self.dictionary.count() > 0)
    }
}
