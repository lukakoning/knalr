//! Shared presentation for a file scan and a Git comparison.
use std::cmp::Reverse;
use std::io::{self, Write};
use std::path::Path;

use crate::config::Limits;
use knalr::{Advisory, Contribution, Position, Region};

#[derive(serde::Serialize)]
pub(super) struct Versions {
    schema_version: u8,
    cli_version: &'static str,
    scoring_version: u8,
}

pub(super) const VERSIONS: Versions = Versions {
    schema_version: 2,
    cli_version: env!("CARGO_PKG_VERSION"),
    scoring_version: 3,
};

/// Full reports retain source order. The short view starts with the biggest
/// new charge in a diff, even if an older decision is more expensive.
pub(super) fn prepare(
    region: &mut Region,
    settings: crate::config::ReportSettings,
    explain: bool,
    finding: bool,
    added: Option<&Contribution>,
) {
    if finding && settings.suggestions {
        let first = added.or_else(|| {
            region
                .contributions
                .iter()
                .min_by_key(|p| (Reverse(p.points), p.at))
        });
        if let Some(first) = first {
            let tip = |p: &Contribution| suggestion(p, region).map(|text| (p.at, text));
            // A Git tip must refer to the highlighted change. In a file
            // scan prefer an actionable contribution among equal costs.
            let selected = if added.is_some() {
                tip(first)
            } else {
                region
                    .contributions
                    .iter()
                    .filter(|p| p.points == first.points)
                    .find_map(tip)
            };
            if let Some((at, text)) = selected {
                region.suggestion = Some(text);
                region.suggestion_at = Some(at);
            }
        }
    }
    if !explain {
        region.contributions.sort_by_key(|p| {
            let priority = added.is_some_and(|new| new.at == p.at);
            (
                !priority,
                Reverse(p.points),
                region.suggestion_at != Some(p.at),
                p.at,
            )
        });
        region.contributions.truncate(settings.highlights.get());
    }
}

fn suggestion(point: &Contribution, region: &Region) -> Option<&'static str> {
    Some(match (point.kind, point.parent) {
        ("case_when" | "replace_when" | "fcase", _)
        | ("ifelse" | "if_else" | "fifelse", Some("case_when" | "replace_when" | "fcase")) => {
            "Try naming the inner decision. Check the order of the cases and how missing values are handled."
        }
        ("ifelse" | "if_else" | "fifelse", Some("ifelse" | "if_else" | "fifelse")) => {
            "Try a flat case_when() or a lookup table. Check which expressions run, missing values and result types."
        }
        ("ifelse" | "if_else" | "fifelse", _) => {
            "Name the condition and check what should happen for NA inputs."
        }
        ("&" | "|" | "implicit &" | "implicit |", _) => {
            "Name the vector masks and check which rows are kept when a value is NA."
        }
        ("&&" | "||", _) => {
            "Name the shared condition. Preserve short-circuit evaluation and NA handling."
        }
        ("handler", _)
            if region
                .contributions
                .iter()
                .filter(|p| p.kind == "handler")
                .count()
                > 1 =>
        {
            "Check whether handlers share a recovery step. Preserve the errors each one catches."
        }
        ("recursion", _) => "Make the stopping condition clear before the recursive calls.",
        ("switch" | "else if", _) => {
            "If each case selects a value, try a lookup table and check the fallback."
        }
        ("for", _) if point.sum_candidate => {
            "If the items are numeric, consider sum(). Check the initial total, empty input, missing values and precision."
        }
        ("if", Some("for" | "while" | "repeat")) if point.guard_candidate => {
            "For a flatter layout, consider next when the condition is false. The guard itself keeps its cost."
        }
        ("if", _) if point.guard_candidate => {
            "Consider an early return for the outer condition. Keep the same result for skipped inputs."
        }
        _ => return None,
    })
}

pub(super) fn header(
    out: &mut impl Write,
    path: &Path,
    region: &Region,
    thresholds: &Limits,
) -> io::Result<()> {
    write!(
        out,
        "{}:{}:{}  ",
        path.display(),
        region.at.line,
        region.at.column
    )?;
    if let Some(call) = &region.callback {
        write!(out, "{call} callback")?;
    } else {
        write!(out, "{}", region.name)?;
    }
    if let (Some(name), Some(at)) = (&region.enclosing_name, region.enclosing) {
        write!(out, " in {name} (line {})", at.line)?;
    }
    if !thresholds.limits.is_empty() {
        write!(
            out,
            "  [{:?} limit {}]",
            region.unit,
            thresholds.effective(region.unit)
        )?;
    }
    Ok(())
}

pub(super) fn summary(
    out: &mut impl Write,
    region: &Region,
    score: &str,
    limit: usize,
) -> io::Result<()> {
    write!(
        out,
        "  score {score}/{limit}  depth {}  lines {}",
        region.max_depth, region.lines
    )?;
    if let Some(children) = &region.children {
        write!(
            out,
            "  children {}  highest {} at {}:{}",
            children.count,
            children.highest_score,
            children.highest_at.line,
            children.highest_at.column
        )?;
    }
    if region.transformation_branches > 0 {
        write!(
            out,
            "  data branches {}  data depth {}",
            region.transformation_branches, region.transformation_depth
        )?;
    }
    observations(out, region)?;
    if let Some(state) = region.shared_state.first() {
        write!(
            out,
            "  shared {} (writers {}, readers {})",
            state.name,
            state.writers.len(),
            state.readers.len()
        )?;
        if region.shared_state.len() > 1 {
            write!(
                out,
                "  +{} more shared values",
                region.shared_state.len() - 1
            )?;
        }
    }
    writeln!(out)
}

fn observations(out: &mut impl Write, region: &Region) -> io::Result<()> {
    // Bound the text inventory even for servers with many readers or
    // case tables with hundreds of rows. Keep individual sites in JSON.
    let mut groups = std::collections::BTreeMap::new();
    for item in &region.observations {
        let label = if item.kind == "input read" && item.related_at.is_some() {
            "event input"
        } else {
            item.kind
        };
        let (_, count) = groups.entry(label).or_insert((item, 0usize));
        *count += 1;
    }
    for (label, (item, count)) in groups {
        if count > 1 {
            write!(out, "  {} x{} (first at {})", label, count, item.at.line)?;
            continue;
        }
        write!(out, "  {} at {}", label, item.at.line)?;
        if let Some(name) = &item.name {
            write!(out, " {name}")?;
        }
        if let Some(other) = item.related_at {
            write!(out, " (see line {})", other.line)?;
        }
    }
    Ok(())
}

fn sites(positions: &[Position]) -> String {
    positions
        .iter()
        .map(|p| format!("{}:{}", p.line, p.column))
        .collect::<Vec<_>>()
        .join(", ")
}

fn join_aggregate(out: &mut impl Write, at: Position, join: Position) -> io::Result<()> {
    writeln!(
        out,
        "Check whether the join at {}:{} lets a row contribute more than once to the calculation at {}:{}.",
        join.line, join.column, at.line, at.column
    )
}

fn advisory(out: &mut impl Write, note: &Advisory) -> io::Result<()> {
    write!(out, "  Advisory  ")?;
    match note {
        Advisory::DecisionDepth { depth } => writeln!(out, "Decisions reach depth {depth}."),
        Advisory::DataDepth { depth } => writeln!(out, "Table preparation reaches depth {depth}."),
        Advisory::JoinAggregate { at, related_at } => join_aggregate(out, *at, *related_at),
        Advisory::DependentTests { name, tests } => writeln!(
            out,
            "Follow changes to {name} through the tests at {}.",
            sites(tests)
        ),
        Advisory::DependencyChain { links } => {
            let start = links[0].from;
            write!(out, "Follow the tests at {}:{}", start.line, start.column)?;
            for link in links {
                let names = link.names.iter().map(String::as_str).collect::<Vec<_>>();
                write!(
                    out,
                    " -> {}:{} ({})",
                    link.to.line,
                    link.to.column,
                    names.join(", ")
                )?;
            }
            writeln!(out, ".")
        }
        Advisory::SharedWriters { name, writers } => {
            writeln!(out, "Units at {} write shared {name}.", sites(writers))
        }
        Advisory::CoveredCases {
            count,
            at: Some(at),
            related_at: Some(related_at),
        } => {
            write!(
                out,
                "The case at {}:{} is covered by the condition at {}:{}.",
                at.line, at.column, related_at.line, related_at.column
            )?;
            if *count > 1 {
                write!(out, " {count} cases are covered in total.")?;
            }
            writeln!(out)
        }
        Advisory::CoveredCases { count, .. } => {
            writeln!(
                out,
                "The number of covered cases increased to {count}. See --explain for all locations."
            )
        }
    }
}

pub(super) fn details(
    out: &mut impl Write,
    region: &Region,
    score: &str,
    exceeded: Option<usize>,
    added: Option<&Contribution>,
    explain: bool,
) -> io::Result<()> {
    let unit = if region.lines == 1 { "line" } else { "lines" };
    write!(out, "  Cognitive complexity {score}")?;
    if let Some(limit) = exceeded {
        write!(out, " exceeds the limit of {limit}")?;
    }
    writeln!(
        out,
        "  ({} {unit}, depth {})",
        region.lines, region.max_depth
    )?;
    let base = region.base_points;
    for note in &region.advisories {
        advisory(out, note)?;
    }
    let nesting = region.score - base;
    if exceeded.is_some() && nesting > 0 {
        let unit = if base == 1 { "point" } else { "points" };
        let extra = if nesting == 1 { "point" } else { "points" };
        writeln!(
            out,
            "  {base} base {unit} + {nesting} nesting {extra} = {}",
            region.score
        )?;
    }
    if region.transformation_branches > 0 {
        let branches = region.transformation_branches;
        let unit = if branches == 1 { "branch" } else { "branches" };
        writeln!(
            out,
            "  Data transformations  {branches} {unit}, depth {}",
            region.transformation_depth
        )?;
    }

    if explain
        && region.contribution_count == 0
        && !region.observations.is_empty()
        && matches!(
            region.unit,
            knalr::UnitKind::Script | knalr::UnitKind::Chunk
        )
    {
        observations(out, region)?;
        writeln!(out)?;
    }

    // Rank highlights before selection, then present the marked source in
    // reading order. JSON keeps the most important charge first.
    let mut points: Vec<_> = region.contributions.iter().collect();
    points.sort_by_key(|p| p.at);
    let width = points.last().map_or(1, |p| p.at.line.to_string().len());
    let margin = points.iter().map(|p| p.indent).min().unwrap_or(0);
    let mut shown: Option<&Contribution> = None;
    for point in points {
        let line = point.at.line;
        let indent = (point.indent - margin).min(32);
        if shown.is_none_or(|p| p.at.line != line) {
            if shown.is_some_and(|p| p.at.line + 1 < line) {
                writeln!(out, "  {:>width$} | …", "")?;
            }
            writeln!(out, "  {line:>width$} | {:indent$}{}", "", point.excerpt)?;
            shown = Some(point);
        }
        write!(out, "  {:>width$} | ", "")?;
        if shown.is_some_and(|p| p.excerpt == point.excerpt) {
            let offset = indent + point.marker;
            write!(out, "{:offset$}{} ", "", "^".repeat(point.width))?;
        } else {
            // A long line may have multiple clipped windows. Do not draw
            // a caret against a different window of the same line.
            write!(out, "column {}  ", point.at.column)?;
        }
        write!(out, "+{}  {}", point.points, point.kind)?;
        if let (Some(parent), Some(at)) = (point.parent, point.parent_at) {
            write!(out, " inside {parent} at {}:{}", at.line, at.column)?;
        }
        if explain && point.depth > 0 {
            if point.points == point.base_points {
                write!(out, "  (fixed)")?;
            } else {
                write!(
                    out,
                    "  ({} + {} for nesting)",
                    point.base_points,
                    point.points - point.base_points
                )?;
            }
        }
        if let Some(old) = point.previous_points {
            write!(out, "  [was +{old}]")?;
        } else if added.is_some_and(|new| new.at == point.at) {
            write!(out, "  [unmatched]")?;
        }
        writeln!(out)?;
    }
    if explain {
        for state in &region.shared_state {
            write!(
                out,
                "  Shared {} declared at {}:{}. Units at {} write it.",
                state.name,
                state.declared_at.line,
                state.declared_at.column,
                sites(&state.writers)
            )?;
            if !state.readers.is_empty() {
                write!(out, " Read by code at {}.", sites(&state.readers))?;
            }
            writeln!(out)?;
        }
        for item in &region.observations {
            if let Some(earlier) = item.related_at {
                match (item.kind, &item.name) {
                    ("join aggregate", _) => {
                        write!(out, "  ")?;
                        join_aggregate(out, item.at, earlier)?;
                    }
                    ("grouped input", _) => writeln!(
                        out,
                        "  The call ending at {}:{} uses grouping from {}:{}.",
                        item.at.line, item.at.column, earlier.line, earlier.column
                    )?,
                    ("covered threshold", Some(name)) => writeln!(
                        out,
                        "  The threshold for {name} at {}:{} is covered by the earlier test at {}:{}.",
                        item.at.line, item.at.column, earlier.line, earlier.column
                    )?,
                    ("covered row", _) => writeln!(
                        out,
                        "  The row at {}:{} follows TRUE at {}:{} and cannot be selected.",
                        item.at.line, item.at.column, earlier.line, earlier.column
                    )?,
                    _ => {}
                }
            }
            if item.kind == "join"
                && let Some(source) = item.related_at
            {
                writeln!(
                    out,
                    "  The join at {}:{} uses a second table prepared at {}:{}.",
                    item.at.line, item.at.column, source.line, source.column
                )?;
            }
            if item.kind == "dependent test"
                && let (Some(name), Some(previous)) = (&item.name, item.related_at)
            {
                writeln!(
                    out,
                    "  The if at {}:{} tests {name}, which the if at {}:{} may change.",
                    item.at.line, item.at.column, previous.line, previous.column
                )?;
            }
        }
    }
    let omitted = region.contribution_count - region.contributions.len();
    if omitted > 0 {
        let remaining = region.score - region.contributions.iter().map(|p| p.points).sum::<usize>();
        let label = if omitted == 1 {
            "contribution adds"
        } else {
            "contributions add"
        };
        let unit = if remaining == 1 { "point" } else { "points" };
        writeln!(
            out,
            "  … {omitted} more {label} {remaining} {unit} (use --explain)"
        )?;
    }
    if exceeded.is_some()
        && let Some(group) = &region.largest_nesting_group
    {
        if group.points == group.decisions {
            writeln!(
                out,
                "  The {} at {}:{} adds 1 nesting point to each of {} decisions.",
                group.kind, group.at.line, group.at.column, group.decisions
            )?;
        } else {
            writeln!(
                out,
                "  The {} at {}:{} adds {} nesting points across {} decisions.",
                group.kind, group.at.line, group.at.column, group.points, group.decisions
            )?;
        }
    }
    if let (Some(tip), Some(at)) = (region.suggestion, region.suggestion_at) {
        writeln!(out, "  Tip at {}:{}  {tip}", at.line, at.column)?;
    }
    if region.contribution_count > 0 {
        writeln!(out)?;
    }
    Ok(())
}
