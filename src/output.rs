//! Shared presentation for a file scan and a Git comparison.
use std::cmp::Reverse;
use std::io::{self, Write};

use knalr::{Contribution, Region};

pub(super) const SCHEMA_VERSION: u8 = 2;

/// Full reports retain source order. The short view starts with the biggest
/// new charge in a diff, even if an older decision is more expensive.
pub(super) fn prepare(
    region: &mut Region,
    explain: bool,
    finding: bool,
    added: Option<&Contribution>,
) {
    if finding {
        let first = added.or_else(|| {
            region
                .contributions
                .iter()
                .min_by_key(|p| (Reverse(p.points), p.at))
        });
        region.suggestion = first.map(|point| {
            if region.name == "<script>" && matches!(point.kind, "if" | "else") {
                "Check whether a named condition would make the script's main steps clearer."
            } else {
                suggestion(point)
            }
        });
    }
    if !explain {
        region.contributions.sort_by_key(|p| {
            let priority = added.is_some_and(|new| new.at == p.at);
            (!priority, Reverse(p.points), p.at)
        });
        region.contributions.truncate(3);
    }
}

fn suggestion(point: &Contribution) -> &'static str {
    match (point.kind, point.parent) {
        ("ifelse" | "if_else" | "fifelse", Some("ifelse" | "if_else" | "fifelse")) => {
            "Try a flat case_when() or a lookup table. Check missing values and result types."
        }
        ("ifelse" | "if_else" | "fifelse", _) => {
            "Name the condition and check what should happen for NA inputs."
        }
        ("&" | "|", _) => "Name the vector masks and check which rows are kept when a value is NA.",
        ("&&" | "||", _) => {
            "Name the shared condition. Preserve short-circuit evaluation and NA handling."
        }
        ("handler", _) => {
            "Check whether handlers share a recovery step. Preserve the errors each one catches."
        }
        ("recursion", _) => "Make the stopping condition clear before the recursive calls.",
        ("switch" | "else if", _) => {
            "If each case selects a value, try a lookup table and check the fallback."
        }
        ("for" | "while" | "repeat", _) => {
            "If the loop only counts or combines values, try a summary such as sum() or any()."
        }
        ("if", Some("for" | "while" | "repeat")) => {
            "If the rest of the iteration can be skipped, handle that case first with next."
        }
        ("if", Some("if" | "else if" | "else")) | ("else", _) => {
            "Handle exceptional inputs first if an early return would remove a level of nesting."
        }
        _ => "Look for repeated checks and express the shared rule once.",
    }
}

/// Finish the header, then show the exact lines from the scored snapshot.
pub(super) fn details(
    out: &mut impl Write,
    region: &Region,
    added: Option<&Contribution>,
) -> io::Result<()> {
    let unit = if region.lines == 1 { "line" } else { "lines" };
    writeln!(
        out,
        "  ({} {unit}, depth {})",
        region.lines, region.max_depth
    )?;
    for point in &region.contributions {
        write!(
            out,
            "  {}:{}  +{}  {}",
            point.at.line, point.at.column, point.points, point.kind
        )?;
        if let Some(parent) = point.parent {
            write!(out, " inside {parent}")?;
        }
        if added.is_some_and(|new| new.at == point.at) {
            write!(out, "  [new]")?;
        }
        writeln!(out, "  | {}", point.excerpt)?;
    }
    let omitted = region.contribution_count - region.contributions.len();
    if omitted > 0 {
        writeln!(out, "  … {omitted} more (use --explain)")?;
    }
    if let Some(tip) = region.suggestion {
        writeln!(out, "  Tip  {tip}")?;
    }
    Ok(())
}
