use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use knalr::compare::{Change, Kind, Located, Snapshot, compare_with_limits};
use serde::Serialize;

use crate::{
    Format, Options,
    config::{DEFAULT_LIMIT, Limits},
    git, output,
};

#[derive(Serialize)]
struct Review {
    #[serde(flatten)]
    versions: output::Versions,
    base: Option<String>,
    head: Option<String>,
    #[serde(flatten)]
    thresholds: Limits,
    #[serde(skip_serializing_if = "knalr::Weights::is_empty")]
    weights: knalr::Weights,
    #[serde(skip)]
    presentation: crate::config::ReportSettings,
    files_changed: usize,
    base_chunks: knalr::Chunks,
    head_chunks: knalr::Chunks,
    regressions: usize,
    changes: Vec<Change>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    head_findings: Vec<Located>,
    errors: Vec<String>,
}

pub(super) fn run(request: git::Request<'_>, options: &Options) -> ExitCode {
    let mut report = review(
        git::read(request, &options.paths),
        options.max_complexity,
        options.summary || options.explain || options.advisories,
    );
    if !options.explain && !options.summary {
        report.changes.retain_mut(|c| {
            if c.regression || c.kind == Kind::Ambiguous {
                return true;
            }
            if !options.advisories {
                return false;
            }
            // An existing finding can gain a new interaction even when its
            // score stays the same or decreases.
            let Some(after) = &mut c.after else {
                return false;
            };
            after.region.advisories = after
                .region
                .review_notes(c.before.as_ref().map(|b| &b.region));
            !after.region.advisories.is_empty()
        });
    }
    for item in &mut report.head_findings {
        output::prepare(
            &mut item.region,
            report.presentation,
            options.explain,
            true,
            None,
        );
        if options.summary {
            item.region.contributions.clear();
        }
    }
    for change in &mut report.changes {
        if let Some(item) = &mut change.before {
            output::prepare(
                &mut item.region,
                report.presentation,
                options.explain,
                false,
                None,
            );
        }
        if let Some(item) = &mut change.after {
            output::prepare(
                &mut item.region,
                report.presentation,
                options.explain,
                change.regression,
                change.largest_new_contribution.as_ref(),
            );
        }
        if options.summary {
            for item in change.before.iter_mut().chain(&mut change.after) {
                item.region.contributions.clear();
            }
        }
    }
    let status = if !report.errors.is_empty() {
        2
    } else if options.fail && report.regressions > 0 {
        1
    } else {
        0
    };
    if let Err(e) = render(&report, options)
        && e.kind() != io::ErrorKind::BrokenPipe
    {
        eprintln!("knalr: {e}");
        return ExitCode::from(2);
    }
    ExitCode::from(status)
}

fn review(input: Result<git::Diff, String>, limit: Option<usize>, inventory: bool) -> Review {
    let mut report = Review {
        versions: output::VERSIONS,
        base: None,
        head: None,
        thresholds: Limits::uniform(limit.unwrap_or(DEFAULT_LIMIT)),
        weights: knalr::Weights::default(),
        presentation: Default::default(),
        files_changed: 0,
        base_chunks: Default::default(),
        head_chunks: Default::default(),
        regressions: 0,
        changes: vec![],
        head_findings: vec![],
        errors: vec![],
    };
    let diff = match input {
        Ok(diff) => diff,
        Err(error) => {
            report.errors.push(error);
            return report;
        }
    };
    if limit.is_none() {
        report.thresholds = diff.thresholds;
    }
    report.base = Some(diff.base);
    report.weights = diff.weights;
    report.presentation = diff.report;
    report.head = Some(diff.head);
    report.files_changed = diff.files.len();
    let snapshot = || {
        if inventory {
            Snapshot::with_inventory()
        } else {
            Snapshot::default()
        }
    };
    let mut before = snapshot();
    let mut after = snapshot();
    for file in diff.files {
        for (side, snapshot, source) in [
            ("base", &mut before, file.before),
            ("head", &mut after, file.after),
        ] {
            if let Some(bytes) = source
                && let Err(error) = add_source(snapshot, &file.path, &bytes, &report.weights)
            {
                report
                    .errors
                    .push(format!("{side} {}{error}", file.path.display()));
            }
        }
    }
    report.base_chunks = before.chunks;
    report.head_chunks = after.chunks;
    // A parse error can hide a move across files. Never present an incomplete
    // comparison as a list of confident additions or deletions.
    if report.errors.is_empty() {
        report.changes =
            compare_with_limits(before, after, |unit| report.thresholds.effective(unit));
        report.regressions = report.changes.iter().filter(|c| c.regression).count();
    } else {
        for item in after.into_regions() {
            if item.region.score > report.thresholds.effective(item.region.unit) {
                report.head_findings.push(item);
            }
        }
    }
    report
}

fn add_source(
    snapshot: &mut Snapshot,
    path: &Path,
    bytes: &[u8],
    weights: &knalr::Weights,
) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!(": {e}"))?;
    snapshot.add_with_weights(path, text, weights).map_err(|e| {
        let location =
            e.at.map_or(String::new(), |p| format!(":{}:{}", p.line, p.column));
        format!("{location}: {}", e.message)
    })
}

fn render(report: &Review, options: &Options) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if matches!(options.format, Format::Text) && !report.weights.is_empty() {
        writeln!(out, "Using project weights from the base knalr.toml")?;
    }
    if matches!(options.format, Format::Json) {
        serde_json::to_writer(&mut out, report)?;
        writeln!(out)?;
    } else if !report.errors.is_empty() {
        for error in &report.errors {
            eprintln!("knalr: incomplete comparison: {error}");
        }
        for item in &report.head_findings {
            write!(out, "Head only (uncompared)  ")?;
            output::header(&mut out, &item.path, &item.region, &report.thresholds)?;
            let limit = report.thresholds.effective(item.region.unit);
            let score = item.region.score.to_string();
            if options.explain {
                writeln!(out)?;
                output::details(&mut out, &item.region, &score, Some(limit), None, true)?;
            } else {
                output::summary(&mut out, &item.region, &score, limit)?;
            }
        }
    } else {
        for change in &report.changes {
            let item = change.after.as_ref().or(change.before.as_ref()).unwrap();
            let old = change
                .before
                .as_ref()
                .map_or("-".into(), |r| r.region.score.to_string());
            let new = change
                .after
                .as_ref()
                .map_or("-".into(), |r| r.region.score.to_string());
            output::header(&mut out, &item.path, &item.region, &report.thresholds)?;
            if options.summary {
                write!(out, "  [{:?}]", change.kind)?;
                output::summary(
                    &mut out,
                    &item.region,
                    &format!("{old} -> {new}"),
                    report.thresholds.effective(item.region.unit),
                )?;
                continue;
            }
            writeln!(out, "  [{:?}]", change.kind)?;
            output::details(
                &mut out,
                &item.region,
                &format!("{old} -> {new}"),
                change
                    .regression
                    .then_some(report.thresholds.effective(item.region.unit)),
                change.largest_new_contribution.as_ref(),
                options.explain,
            )?;
            if options.explain
                && change.kind == Kind::Moved
                && let Some(base) = &change.before
            {
                writeln!(
                    out,
                    "  from {}:{}  {}",
                    base.path.display(),
                    base.region.at.line,
                    base.region.name
                )?;
            }
        }
        let ambiguous = report
            .changes
            .iter()
            .filter(|c| c.kind == Kind::Ambiguous)
            .count();
        writeln!(
            out,
            "Changed R files: {}   Regressions: {}   Ambiguous regions: {}",
            report.files_changed, report.regressions, ambiguous
        )?;
    }
    out.flush()
}
