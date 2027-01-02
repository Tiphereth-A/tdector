//! Command syntax and validation that must complete before any input is read.

use std::path::{Path, PathBuf};

use clap::builder::TypedValueParser;
use clap::{Args, Parser, Subcommand, ValueEnum};
use tdector_app::SegmentId;
use tdector_app::api::{FormationKind, LookupKind, Pagination, RuleSelector, SegmentSort};

use crate::error::{Failure, Result};

pub const SEGMENT_HELP: &str =
    "One-based sentence or dictionary ID, e.g. S1 for [S1] or D1 for [D1]";
const INDICES: &str = "Pass a sentence ID (S1) or dictionary item ID (D1) as a positional argument. Bare numbers are rejected. Token and rule indices are zero-based. Formation edits that regroup dictionary meanings report changed IDs in moved_segments. Rule indices refer to the loaded snapshot and may change after saving. Headless commands never open dialogs.";

#[derive(Debug, Parser)]
#[command(name = "tdector", version, about, after_help = INDICES, propagate_version = true)]
pub struct Cli {
    /// Load this project; '-' reads UTF-8 JSON from stdin
    #[arg(short, long, global = true, value_name = "FILE")]
    pub project: Option<PathBuf>,
    /// Emit a versioned JSON report (incompatible with artifacts on stdout)
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Launch or control a native GUI session (opt-in gui-control feature)
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    Gui(crate::gui::GuiArgs),
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    #[command(name = "__gui-host", hide = true)]
    GuiHost,
    /// Show project counts and supported saved format
    Info,
    /// Parse, migrate, validate references, and reconstruct derived words without saving
    Validate,
    /// Create a project or explicitly replace its text, retaining vocabulary and rules
    New {
        #[command(flatten)]
        inputs: NewProjectOptions,
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        save: SaveOptions,
    },
    #[command(subcommand, after_help = INDICES)]
    Segment(SegmentCommand),
    #[command(subcommand)]
    Vocab(VocabCommand),
    #[command(subcommand, about = "Read or edit segment comments or shared word comments", after_help = INDICES)]
    Comment(CommentCommand),
    /// Look up an exact word in the project
    Lookup {
        word: String,
        #[arg(long, value_enum, default_value = "usage")]
        kind: LookupArg,
        #[command(flatten)]
        page: PageOptions,
    },
    #[command(subcommand)]
    Similar(SimilarCommand),
    #[command(subcommand, after_help = INDICES)]
    Rule(RuleCommand),
    #[command(subcommand, after_help = INDICES)]
    Formation(FormationCommand),
    #[command(subcommand)]
    Tokenize(TokenizeCommand),
    /// Export saved JSON or Typst; output defaults to stdout
    Export {
        #[arg(value_enum)]
        format: ExportFormat,
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Apply a version-2 JSON command list and save only after every command succeeds
    Batch {
        file: PathBuf,
        #[command(flatten)]
        save: SaveOptions,
    },
}

#[derive(Debug, Subcommand)]
pub enum SegmentCommand {
    List {
        #[arg(long, default_value = "")]
        filter: String,
        #[arg(long, value_enum, default_value = "index")]
        sort: SortArg,
        #[arg(long)]
        descending: bool,
        #[command(flatten)]
        page: PageOptions,
    },
    /// Show a sentence or dictionary item and its annotated tokens
    Show {
        #[arg(value_name = "ID", help = SEGMENT_HELP)]
        segment: SegmentId,
    },
    Translate {
        #[arg(value_name = "ID", help = SEGMENT_HELP)]
        segment: SegmentId,
        #[command(flatten)]
        text: TextOptions,
        #[command(flatten)]
        save: SaveOptions,
    },
}

#[derive(Debug, Subcommand)]
pub enum VocabCommand {
    List {
        #[command(flatten)]
        page: PageOptions,
    },
    /// Read an exact base vocabulary entry and its own comment
    Get {
        word: String,
        /// Persistent word ID from vocab list or segment show, required for duplicate roots
        #[arg(long)]
        word_id: Option<tdector_app::WordId>,
    },
    Set {
        word: String,
        /// Persistent word ID from vocab list or segment show, required for duplicate roots
        #[arg(long)]
        word_id: Option<tdector_app::WordId>,
        #[command(flatten)]
        text: TextOptions,
        #[command(flatten)]
        save: SaveOptions,
    },
    Search {
        text: String,
        #[arg(long, default_value_t = 20, value_parser = positive)]
        limit: usize,
    },
}

#[derive(Debug, Subcommand)]
pub enum CommentCommand {
    /// Distinguish the editable comment from inherited annotation text
    Get {
        #[command(flatten)]
        target: CommentTarget,
    },
    /// Token coordinates edit a shared base/derived word comment, affecting all uses
    Set {
        #[command(flatten)]
        target: CommentTarget,
        #[command(flatten)]
        text: TextOptions,
        #[command(flatten)]
        save: SaveOptions,
    },
}

#[derive(Debug, Subcommand)]
pub enum SimilarCommand {
    Segments {
        #[arg(value_name = "ID", help = SEGMENT_HELP)]
        segment: SegmentId,
        #[arg(long, default_value_t = 20, value_parser = positive)]
        limit: usize,
    },
    Tokens {
        word: String,
        #[arg(long, default_value_t = 20, value_parser = token_limit)]
        limit: usize,
    },
}

#[derive(Debug, Subcommand)]
pub enum RuleCommand {
    List {
        #[command(flatten)]
        page: PageOptions,
    },
    Show {
        #[command(flatten)]
        selector: Selector,
    },
    /// Compile and register transform(word); the receipt has no persistent rule ID
    Add {
        #[arg(long)]
        description: String,
        #[arg(long = "type", value_enum)]
        kind: FormationArg,
        #[arg(long, value_name = "FILE")]
        script_file: PathBuf,
        #[command(flatten)]
        save: SaveOptions,
    },
    /// Evaluate a stored rule or a standalone script without applying it
    Preview {
        #[command(flatten)]
        selector: Selector,
        #[arg(long, value_name = "FILE", conflicts_with_all = ["rule", "rule_index"])]
        script_file: Option<PathBuf>,
        #[arg(long)]
        word: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum FormationCommand {
    /// Set a parent for a word with an unambiguous ID and a matching rule result
    Apply {
        #[command(flatten)]
        selector: Selector,
        #[arg(long)]
        word: String,
        #[arg(long)]
        base: String,
        #[command(flatten)]
        save: SaveOptions,
    },
    Chain {
        #[command(flatten)]
        target: TokenTarget,
    },
    /// Redirect ALL occurrences matching this token's word ID to its immediate parent
    Pop {
        #[command(flatten)]
        target: TokenTarget,
        #[command(flatten)]
        save: SaveOptions,
    },
}

#[derive(Debug, Subcommand)]
pub enum TokenizeCommand {
    /// Tokenize exactly one line; this does not preview the full document import pipeline
    Preview {
        #[arg(long)]
        line: String,
        #[command(flatten)]
        tokenizer: TokenizerOptions,
    },
}

#[derive(Debug, Args)]
#[group(multiple = true)]
pub struct SaveOptions {
    /// Write saved-project JSON to a separate file, or '-' for raw stdout
    #[arg(short, long, value_name = "FILE", conflicts_with_all = ["in_place", "dry_run"])]
    pub output: Option<PathBuf>,
    /// Atomically replace --project; no-op edits do not rewrite it
    #[arg(long, conflicts_with = "dry_run")]
    pub in_place: bool,
    /// Execute and serialize in memory without saving
    #[arg(long)]
    pub dry_run: bool,
    /// Allow replacing an existing separate output file
    #[arg(long, requires = "output", conflicts_with_all = ["in_place", "dry_run"])]
    pub overwrite: bool,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub struct TextOptions {
    #[arg(long)]
    pub text: Option<String>,
    /// Read exact UTF-8 contents, preserving trailing newlines; '-' reads stdin
    #[arg(long, value_name = "FILE")]
    pub text_file: Option<PathBuf>,
    /// Set empty text; a gloss retains its vocabulary entry
    #[arg(long)]
    pub clear: bool,
}

#[derive(Debug, Args)]
#[group(multiple = true)]
pub struct PageOptions {
    #[arg(long, conflicts_with = "all")]
    pub offset: Option<usize>,
    #[arg(long, conflicts_with = "all", value_parser = positive)]
    pub limit: Option<usize>,
    #[arg(long)]
    pub all: bool,
}

impl PageOptions {
    pub fn pagination(&self) -> Pagination {
        Pagination {
            offset: self.offset.unwrap_or(0),
            limit: if self.all {
                None
            } else {
                Some(self.limit.unwrap_or(50))
            },
        }
    }
}

#[derive(Debug, Args)]
#[group(multiple = true)]
pub struct Selector {
    /// Exact, case-sensitive description; duplicates require --rule-index
    #[arg(long, conflicts_with = "rule_index")]
    pub rule: Option<String>,
    /// Zero-based index in the currently loaded snapshot
    #[arg(long)]
    pub rule_index: Option<usize>,
}

impl Selector {
    pub fn selection(&self) -> RuleSelector {
        RuleSelector {
            rule: self.rule.clone(),
            rule_index: self.rule_index,
        }
    }
    fn require(&self) -> Result<()> {
        if self.rule.is_none() && self.rule_index.is_none() {
            return Err(Failure::syntax(
                "Specify exactly one of --rule or --rule-index",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Args)]
pub struct CommentTarget {
    #[arg(value_name = "ID", help = SEGMENT_HELP)]
    pub segment: SegmentId,
    #[arg(long)]
    pub token: Option<usize>,
}

#[derive(Debug, Args)]
pub struct TokenTarget {
    #[arg(value_name = "ID", help = SEGMENT_HELP)]
    pub segment: SegmentId,
    #[arg(long)]
    pub token: usize,
}

/// Shared input contract for headless, GUI and interactive project creation.
#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("inputs")
    .required(true)
    .multiple(true)
    .args(["sentences", "dictionary"])))]
pub struct NewProjectOptions {
    /// UTF-8 sentence text, one sentence per line
    #[arg(long, value_name = "FILE")]
    pub sentences: Option<PathBuf>,
    /// UTF-8 dictionary text, one meaning per line. Repeated keywords get separate copies
    #[arg(long, value_name = "FILE")]
    pub dictionary: Option<PathBuf>,
    /// Use a built-in tokenizer or a UTF-8 Rhai file defining tokenize(line)
    #[arg(long, value_name = "whitespace|character|FILE",
        value_parser = clap::builder::PathBufValueParser::new().map(TokenizerOptions::from_selector))]
    pub tokenizer: TokenizerOptions,
    /// Keep vocabulary, word comments and formation rules from the current project
    #[arg(long)]
    pub replace_text: bool,
}

impl NewProjectOptions {
    pub fn paths(&self) -> [(&'static str, Option<&Path>); 3] {
        [
            ("sentence", self.sentences.as_deref()),
            ("dictionary", self.dictionary.as_deref()),
            ("tokenizer", self.tokenizer.tokenizer_script.as_deref()),
        ]
    }
}

#[derive(Debug, Clone, Args)]
#[group(multiple = true)]
pub struct TokenizerOptions {
    /// Built-in strategy (default: whitespace)
    #[arg(long, value_enum, conflicts_with = "tokenizer_script")]
    pub tokenizer: Option<TokenizerArg>,
    /// UTF-8 Rhai source defining tokenize(line); '-' reads stdin
    #[arg(long, value_name = "FILE")]
    pub tokenizer_script: Option<PathBuf>,
}

impl TokenizerOptions {
    fn from_selector(value: PathBuf) -> Self {
        let tokenizer = value
            .to_str()
            .and_then(|s| TokenizerArg::from_str(s, false).ok());
        Self {
            tokenizer,
            tokenizer_script: tokenizer.is_none().then_some(value),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TokenizerArg {
    Whitespace,
    Character,
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormat {
    Json,
    Typst,
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SortArg {
    Index,
    Text,
    TokenCount,
}
impl From<SortArg> for SegmentSort {
    fn from(value: SortArg) -> Self {
        match value {
            SortArg::Index => Self::Index,
            SortArg::Text => Self::Text,
            SortArg::TokenCount => Self::TokenCount,
        }
    }
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LookupArg {
    /// Find every sentence and dictionary item containing the word
    Usage,
    /// Match dictionary keywords, or sentence-initial words if there is no dictionary
    Headword,
}
impl From<LookupArg> for LookupKind {
    fn from(value: LookupArg) -> Self {
        match value {
            LookupArg::Usage => Self::Usage,
            LookupArg::Headword => Self::Headword,
        }
    }
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FormationArg {
    Derivation,
    Inflection,
    Nonmorphological,
}
impl From<FormationArg> for FormationKind {
    fn from(value: FormationArg) -> Self {
        match value {
            FormationArg::Derivation => Self::Derivation,
            FormationArg::Inflection => Self::Inflection,
            FormationArg::Nonmorphological => Self::Nonmorphological,
        }
    }
}

fn positive(value: &str) -> std::result::Result<usize, String> {
    value
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| "Limit must be a positive integer".into())
}
fn token_limit(value: &str) -> std::result::Result<usize, String> {
    positive(value).and_then(|n| {
        if n <= 20 {
            Ok(n)
        } else {
            Err("Token similarity limit must be from 1 through 20".into())
        }
    })
}

pub fn is_stdin(path: &Path) -> bool {
    path == Path::new("-")
}

impl Cli {
    pub fn save_options(&self) -> Option<&SaveOptions> {
        match &self.command {
            Command::New { save, .. }
            | Command::Batch { save, .. }
            | Command::Segment(SegmentCommand::Translate { save, .. })
            | Command::Vocab(VocabCommand::Set { save, .. })
            | Command::Comment(CommentCommand::Set { save, .. })
            | Command::Rule(RuleCommand::Add { save, .. })
            | Command::Formation(
                FormationCommand::Apply { save, .. } | FormationCommand::Pop { save, .. },
            ) => Some(save),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        let needs_project = match &self.command {
            Command::New { inputs, .. } => {
                if self.project.is_some() != inputs.replace_text {
                    return Err(Failure::syntax(
                        "new with --project requires --replace-text, and --replace-text requires --project",
                    ));
                }
                false
            }
            Command::Tokenize(_) => false,
            Command::Rule(RuleCommand::Preview {
                script_file: Some(_),
                ..
            }) => false,
            _ => true,
        };
        if needs_project && self.project.is_none() {
            return Err(Failure::syntax("This command requires --project FILE|-"));
        }
        match &self.command {
            Command::Rule(RuleCommand::Show { selector })
            | Command::Rule(RuleCommand::Preview {
                selector,
                script_file: None,
                ..
            })
            | Command::Formation(FormationCommand::Apply { selector, .. }) => selector.require()?,
            _ => {}
        }
        if let Some(save) = self.save_options() {
            if usize::from(save.output.is_some())
                + usize::from(save.in_place)
                + usize::from(save.dry_run)
                != 1
            {
                return Err(Failure::syntax(
                    "Every edit requires exactly one of --output, --in-place, or --dry-run",
                ));
            }
            if save.in_place && self.project.as_deref().is_none_or(is_stdin) {
                return Err(Failure::syntax("--in-place requires a real --project path"));
            }
            if save.output.as_deref().is_some_and(is_stdin) && (self.json || save.overwrite) {
                return Err(Failure::syntax(
                    "--output - conflicts with --json and --overwrite",
                ));
            }
        }
        if let Command::Export {
            output, overwrite, ..
        } = &self.command
            && output.as_deref().is_none_or(is_stdin)
            && (self.json || *overwrite)
        {
            return Err(Failure::syntax(
                "Export to stdout conflicts with --json and --overwrite",
            ));
        }
        let mut stdin_count = usize::from(self.project.as_deref().is_some_and(is_stdin));
        let mut count = |path: Option<&Path>| {
            stdin_count += usize::from(path.is_some_and(is_stdin));
        };
        match &self.command {
            Command::New { inputs, .. } => {
                for (_, path) in inputs.paths() {
                    count(path);
                }
            }
            Command::Batch { file, .. } => count(Some(file)),
            Command::Rule(RuleCommand::Add { script_file, .. }) => count(Some(script_file)),
            Command::Rule(RuleCommand::Preview { script_file, .. }) => {
                count(script_file.as_deref())
            }
            Command::Tokenize(TokenizeCommand::Preview { tokenizer, .. }) => {
                count(tokenizer.tokenizer_script.as_deref())
            }
            Command::Segment(SegmentCommand::Translate { text, .. })
            | Command::Vocab(VocabCommand::Set { text, .. })
            | Command::Comment(CommentCommand::Set { text, .. }) => {
                count(text.text_file.as_deref())
            }
            _ => {}
        }
        if stdin_count > 1 {
            return Err(Failure::syntax("Only one input source may consume stdin"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_row_commands_require_one_displayed_segment_id() {
        for command in [
            &["segment", "show"][..],
            &["segment", "translate", "--clear", "--dry-run"],
            &["similar", "segments"],
            &["comment", "get"],
            &["comment", "set", "--clear", "--dry-run"],
            &["formation", "chain", "--token", "0"],
            &["formation", "pop", "--token", "0", "--dry-run"],
        ] {
            let parse = |selector: &[&str]| {
                Cli::try_parse_from(
                    ["tdector", "-p", "test.json"]
                        .iter()
                        .chain(command)
                        .chain(selector),
                )
            };
            for invalid in [
                &[][..],
                &["0"],
                &["1"],
                &["24"],
                &["S0"],
                &["S"],
                &["S+1"],
                &["D0"],
                &["D"],
                &["-1"],
                &["D+1"],
                &["D1x"],
                &["S1", "D1"],
                &["--segment", "1"],
                &["--segment", "D1"],
                &["--segment=1"],
                &["--sentence", "1"],
                &["--dictionary", "1"],
            ] {
                assert!(parse(invalid).is_err(), "{command:?} {invalid:?}");
            }
            for id in ["S1", "D1", "S24", "D24"] {
                parse(&[id]).expect("one valid segment ID");
            }
        }
    }
}
