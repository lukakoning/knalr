//! Source-level complexity analysis of R code.

pub mod compare;
mod score;

use air_r_syntax::RRoot;
use biome_diagnostics::{Diagnostic, PrintDescription};
use biome_rowan::AstNode;
use serde::Serialize;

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
    /// Number of enclosing decision and loop bodies.
    pub depth: usize,
    pub parent: Option<&'static str>,
    pub parent_at: Option<Position>,
    #[serde(skip)]
    pub guard_candidate: bool,
    /// A bounded line from the scored snapshot. Keep source out of JSON artifacts.
    #[serde(skip)]
    pub excerpt: String,
}

#[derive(Debug, Serialize)]
pub struct Region {
    pub name: String,
    pub at: Position,
    pub enclosing: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosing_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub callback: Option<String>,
    /// Inclusive physical span, including comments and nested definitions.
    pub lines: usize,
    pub max_depth: usize,
    pub score: usize,
    pub contribution_count: usize,
    pub contributions: Vec<Contribution>,
    /// Optional review guidance populated for findings by the CLI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct AnalysisError {
    pub at: Option<Position>,
    pub message: String,
}

/// Score one UTF-8 source file. Reject recovered syntax trees to prevent
/// invalid source from looking like a successful reduction in complexity.
pub fn analyze(source: &str) -> Result<Vec<Region>, AnalysisError> {
    let (tree, lines) = parse(source)?;
    let mut regions = score_file(&tree, &lines)?;
    regions.sort_by_key(|region| region.at);
    Ok(regions)
}

fn parse(source: &str) -> Result<(RRoot, Lines<'_>), AnalysisError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let lines = Lines::new(source);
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
    Ok((parsed.tree(), lines))
}

fn score_file(tree: &RRoot, lines: &Lines<'_>) -> Result<Vec<Region>, AnalysisError> {
    score::regions(tree.syntax().clone(), lines).map_err(|error| AnalysisError {
        at: None,
        message: format!("Incomplete R syntax tree: {error:?}"),
    })
}

// Air uses UTF-8 byte offsets. Report one-based Unicode scalar columns.
struct Lines<'a> {
    source: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(source: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        Self { source, starts }
    }

    fn excerpt(&self, at: Position) -> String {
        let start = self.starts[at.line - 1];
        let end = self
            .starts
            .get(at.line)
            .copied()
            .unwrap_or(self.source.len());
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
        text
    }

    fn position(&self, byte: usize) -> Position {
        let line = self.starts.partition_point(|&start| start <= byte);
        let prefix = &self.source[self.starts[line - 1]..byte];
        Position {
            line,
            column: prefix.chars().count() + 1,
        }
    }
}
