use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use knalr::compare::{Change, Kind, Snapshot, compare};
use serde::Serialize;

use crate::{Format, Options, git};

#[derive(Serialize)]
struct Review {
    schema_version: u8,
    base: Option<String>,
    head: Option<String>,
    max_complexity: usize,
    files_changed: usize,
    regressions: usize,
    changes: Vec<Change>,
    forwarding: Option<Vec<knalr::Forwarding>>,
    errors: Vec<String>,
}

pub(super) fn run(request: git::Request<'_>, options: &Options) -> ExitCode {
    let report = review(git::read(request, &options.paths), options);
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

fn review(input: Result<git::Diff, String>, options: &Options) -> Review {
    let max_complexity = options.max_complexity;
    let mut report = Review {
        schema_version: 1,
        base: None,
        head: None,
        max_complexity,
        files_changed: 0,
        regressions: 0,
        changes: vec![],
        forwarding: None,
        errors: vec![],
    };
    let diff = match input {
        Ok(diff) => diff,
        Err(error) => {
            report.errors.push(error);
            return report;
        }
    };
    if options.forwarders {
        match git::package::new_findings(&options.paths, &diff.base, &diff.head) {
            Ok(findings) => report.forwarding = Some(findings),
            Err(error) => report.errors.push(error),
        }
    }
    report.base = Some(diff.base);
    report.head = Some(diff.head);
    report.files_changed = diff.files.len();
    let mut before = Snapshot::default();
    let mut after = Snapshot::default();
    for file in diff.files {
        for (side, snapshot, source) in [
            ("base", &mut before, file.before),
            ("head", &mut after, file.after),
        ] {
            if let Some(bytes) = source
                && let Err(error) = add_source(snapshot, &file.path, &bytes)
            {
                report
                    .errors
                    .push(format!("{side} {}{error}", file.path.display()));
            }
        }
    }
    // A parse error can hide a move across files. Never present an incomplete
    // comparison as a list of confident additions or deletions.
    if report.errors.is_empty() {
        report.changes = compare(before, after, max_complexity);
        report.regressions = report.changes.iter().filter(|c| c.regression).count();
    }
    report
}

fn add_source(snapshot: &mut Snapshot, path: &Path, bytes: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!(": {e}"))?;
    snapshot.add(path, text).map_err(|e| {
        let location =
            e.at.map_or(String::new(), |p| format!(":{}:{}", p.line, p.column));
        format!("{location}: {}", e.message)
    })
}

fn render(report: &Review, options: &Options) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if matches!(options.format, Format::Json) {
        serde_json::to_writer(&mut out, report)?;
        writeln!(out)?;
    } else if !report.errors.is_empty() {
        for error in &report.errors {
            eprintln!("knalr: incomplete comparison: {error}");
        }
    } else {
        for change in &report.changes {
            if !change.regression && change.kind != Kind::Ambiguous && !options.explain {
                continue;
            }
            let item = change.after.as_ref().or(change.before.as_ref()).unwrap();
            let at = item.region.at;
            let old = change
                .before
                .as_ref()
                .map_or("-".into(), |r| r.region.score.to_string());
            let new = change
                .after
                .as_ref()
                .map_or("-".into(), |r| r.region.score.to_string());
            write!(
                out,
                "{}:{}:{}  {}  {old} -> {new}  [{:?}]",
                item.path.display(),
                at.line,
                at.column,
                item.region.name,
                change.kind
            )?;
            if change.regression {
                write!(out, "  above {}", report.max_complexity)?;
            }
            writeln!(out)?;
            if let Some(p) = &change.largest_new_contribution {
                writeln!(
                    out,
                    "  {}:{}  +{}  {}",
                    p.at.line, p.at.column, p.points, p.kind
                )?;
            }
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
        if let Some(notes) = &report.forwarding {
            for note in notes {
                let first = &note.chain[0];
                let names = note
                    .chain
                    .iter()
                    .map(|site| site.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" -> ");
                writeln!(
                    out,
                    "{}:{}  [{}]  {}  ({} unchanged arguments)",
                    first.path.display(),
                    first.at.line,
                    note.rule,
                    names,
                    note.arguments
                )?;
            }
            writeln!(out, "New forwarding findings: {}", notes.len())?;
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
