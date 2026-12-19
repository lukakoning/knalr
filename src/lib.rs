//! Source-level complexity analysis of R code.

mod advisory;
pub mod compare;
mod score;
mod source;
mod validate;
pub use advisory::{Advisory, TestLink};
pub use score::Weights;
pub use source::{Chunks, supports};
use std::path::Path;

use air_r_syntax::RRoot;
use biome_diagnostics::{Diagnostic, PrintDescription};
use biome_rowan::AstNode;
use serde::Serialize;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Contribution {
    pub at: Position,
    pub kind: &'static str,
    pub points: usize,
    #[serde(skip)]
    pub base_points: usize,
    /// Cost of a matched contribution whose nesting changed in a Git review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_points: Option<usize>,
    /// Number of enclosing decision and loop bodies.
    pub depth: usize,
    pub parent: Option<&'static str>,
    pub parent_at: Option<Position>,
    #[serde(skip)]
    pub guard_candidate: bool,
    #[serde(skip)]
    pub sum_candidate: bool,
    /// A bounded line from the scored snapshot. Keep source out of JSON artifacts.
    #[serde(skip)]
    pub excerpt: String,
    #[serde(skip)]
    pub indent: usize,
    #[serde(skip)]
    pub marker: usize,
    #[serde(skip)]
    pub width: usize,
}

/// The scoring unit is independent of its display name and configured limit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitKind {
    Script,
    Chunk,
    Function,
    Callback,
    Method,
    Shiny,
    Test,
}

/// The cost of one enclosing level across its depth-sensitive descendants.
#[derive(Debug, Serialize)]
pub struct NestingGroup {
    pub at: Position,
    pub kind: &'static str,
    pub points: usize,
    #[serde(skip)]
    pub decisions: usize,
}

#[derive(Debug, Serialize)]
pub struct ChildSummary {
    pub count: usize,
    pub highest_score: usize,
    pub highest_at: Position,
}

/// Descriptive observations never participate in scoring or enforcement.
#[derive(Debug, Serialize)]
pub struct Observation {
    pub kind: &'static str,
    pub at: Position,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related_at: Option<Position>,
    /// Only covered conditions need a comparison key. Never serialize R source.
    #[serde(skip)]
    pub(crate) covered_condition: Option<Box<str>>,
}

#[derive(Debug, Serialize)]
pub struct SharedState {
    pub name: String,
    pub declared_at: Position,
    /// Locations of distinct units accessing this binding.
    pub writers: Vec<Position>,
    pub readers: Vec<Position>,
}

#[derive(Debug, Serialize)]
pub struct Region {
    pub unit: UnitKind,
    pub name: String,
    pub at: Position,
    pub enclosing: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<ChildSummary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub observations: Vec<Observation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_state: Vec<SharedState>,
    /// Optional review notes. These never affect the score or Git matching.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub advisories: Vec<Advisory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosing_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub callback: Option<String>,
    /// Earlier start when a pipe supplies the deferred expression.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span_start: Option<Position>,
    /// Inclusive physical span, including comments and nested definitions.
    pub lines: usize,
    pub max_depth: usize,
    /// Extra prepared table inputs across joins and binds, independent of score.
    pub transformation_branches: usize,
    /// Maximum number of nested branches along a table input.
    pub transformation_depth: usize,
    pub score: usize,
    #[serde(skip)]
    pub base_points: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largest_nesting_group: Option<NestingGroup>,
    pub contribution_count: usize,
    pub contributions: Vec<Contribution>,
    /// Optional review guidance populated for findings by the CLI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion_at: Option<Position>,
}

#[derive(Debug, Serialize)]
pub struct AnalysisError {
    pub at: Option<Position>,
    pub message: String,
}

/// Score one UTF-8 source file. Reject recovered syntax trees to prevent
/// invalid source from looking like a successful reduction in complexity.
pub fn analyze(source: &str) -> Result<Vec<Region>, AnalysisError> {
    Ok(analyze_path(Path::new("source.R"), source)?.unwrap_or_default())
}

/// Documents without R chunks are skipped, including in mixed-language projects.
pub fn analyze_path(path: &Path, text: &str) -> Result<Option<Vec<Region>>, AnalysisError> {
    analyze_with_coverage(path, text, false, &mut Chunks::default())
}

/// Include script rows that only have advisory observations.
pub fn inventory(path: &Path, text: &str) -> Result<Option<Vec<Region>>, AnalysisError> {
    analyze_with_coverage(path, text, true, &mut Chunks::default())
}

// Both Air's tree and Biome's parent-linked cursors can drop recursively,
// even when analysis itself uses an iterative walk. Keep creation, use and
// destruction on the same thread. Ordinary files need no worker.
fn with_parser_stack<T: Send>(
    text: &str,
    f: impl FnOnce() -> Result<T, AnalysisError> + Send,
) -> Result<T, AnalysisError> {
    let pipes = text.matches("|>").count() + text.matches("%>%").count();
    if pipes < 256 {
        return f();
    }
    if pipes > 32_768 {
        return Err(AnalysisError {
            at: None,
            message: "Too many pipe markers in one R input to analyse safely (maximum 32768)"
                .into(),
        });
    }
    let stack = (pipes * 4096).max(8 << 20);
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, f)
            .map_err(|e| AnalysisError {
                at: None,
                message: format!("Cannot allocate R parser stack: {e}"),
            })?;
        handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

/// Accumulate notebook coverage even when all chunks are disabled.
pub fn analyze_with_coverage(
    path: &Path,
    text: &str,
    inventory: bool,
    counts: &mut Chunks,
) -> Result<Option<Vec<Region>>, AnalysisError> {
    analyze_with_weights(path, text, inventory, counts, &Weights::default())
}

/// Score a file or document using the same project weights as a Git snapshot.
pub fn analyze_with_weights(
    path: &Path,
    text: &str,
    inventory: bool,
    counts: &mut Chunks,
    weights: &Weights,
) -> Result<Option<Vec<Region>>, AnalysisError> {
    let units = source::units(path, text, counts)?;
    if units.is_empty() {
        return Ok(None);
    }
    let mut regions = Vec::new();
    for unit in units {
        regions.extend(with_parser_stack(unit.code.as_ref(), || {
            let (tree, lines) = parse(&unit)?;
            score_file(&tree, &lines, unit.chunk.as_deref(), inventory, weights)
        })?);
    }
    regions.sort_by_key(|region| region.at);
    Ok(Some(regions))
}

fn parse<'a>(unit: &'a source::Unit<'_>) -> Result<(RRoot, Lines<'a>), AnalysisError> {
    let source = unit.code.as_ref();
    let mut lines = Lines::new(source);
    lines.offset = unit.offset;
    let parsed = air_r_parser::parse(source, Default::default());
    if parsed.has_errors() {
        let diagnostic = &parsed.diagnostics()[0];
        return Err(AnalysisError {
            at: diagnostic
                .location()
                .span
                .map(|s| lines.position(s.start().into())),
            message: PrintDescription(diagnostic).to_string(),
        });
    }
    let tree = parsed.tree();
    validate::check(&tree, &lines)?;
    Ok((tree, lines))
}

fn score_file(
    tree: &RRoot,
    lines: &Lines<'_>,
    chunk: Option<&str>,
    inventory: bool,
    weights: &Weights,
) -> Result<Vec<Region>, AnalysisError> {
    let mut regions =
        score::regions(tree.syntax().clone(), lines, inventory, weights).map_err(|error| {
            AnalysisError {
                at: None,
                message: format!("Incomplete R syntax tree: {error:?}"),
            }
        })?;
    if let Some(chunk) = chunk
        && let Some(script) = regions.first_mut()
        && script.unit == UnitKind::Script
    {
        script.name = chunk.into();
        script.unit = UnitKind::Chunk;
    }
    Ok(regions)
}

impl Region {
    fn is_script(&self) -> bool {
        matches!(self.unit, UnitKind::Script | UnitKind::Chunk)
    }
}

// Exact, length-delimited tokens avoid treating comments or indentation as an
// edit while retaining punctuation, literals and the boundaries between tokens.
fn normalized(node: &air_r_syntax::RSyntaxNode) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for token in node.descendants_tokens(biome_rowan::Direction::Next) {
        let text = token.text_trimmed();
        write!(result, "{}:{text}", text.len()).unwrap();
    }
    result
}

// Air uses UTF-8 byte offsets. Report one-based Unicode scalar columns.
struct Lines<'a> {
    source: &'a str,
    starts: Vec<usize>,
    offset: usize,
}

impl<'a> Lines<'a> {
    fn new(source: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        Self {
            source,
            starts,
            offset: 0,
        }
    }

    fn excerpt(&self, at: Position) -> (String, usize, usize) {
        let line = at.line - self.offset;
        let start = self.starts[line - 1];
        let end = self.starts.get(line).copied().unwrap_or(self.source.len());
        let line = self.source[start..end].trim_end();
        let content = line.trim_start();
        let indent = line[..line.len() - content.len()].chars().count();
        let offset = if content.chars().nth(100).is_some() {
            at.column.saturating_sub(indent + 51)
        } else {
            0
        };
        let mut chars = content
            .chars()
            .skip(offset)
            .map(|c| if c.is_control() { ' ' } else { c });
        let mut text = String::new();
        if offset > 0 {
            text.push('…');
        }
        text.extend(chars.by_ref().take(100));
        if chars.next().is_some() {
            text.push('…');
        }
        let before = at.column - 1 - indent - offset + usize::from(offset > 0);
        let prefix: String = text.chars().take(before).collect();
        (text, indent, prefix.width())
    }

    fn position(&self, byte: usize) -> Position {
        let line = self.starts.partition_point(|&start| start <= byte);
        let prefix = &self.source[self.starts[line - 1]..byte];
        Position {
            line: self.offset + line,
            column: prefix.chars().count() + 1,
        }
    }
}
