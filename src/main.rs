mod git;
mod review;
mod scan;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use scan::Report;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Score R files without executing them
    Check(Options),
}

#[derive(Args)]
struct Options {
    /// Files or directories to scan recursively
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,

    /// Scores strictly above this value are findings
    #[arg(long, default_value_t = 15)]
    max_complexity: usize,

    /// Show every region and its individual contributions in text mode
    #[arg(long)]
    explain: bool,

    /// Exit with status 1 for over-limit scores
    #[arg(long)]
    fail: bool,

    /// Compare HEAD with the exact staged contents, ignoring unstaged edits
    #[arg(long, conflicts_with_all = ["base", "head"])]
    staged: bool,

    /// Compare this revision with the working tree, including untracked R files
    #[arg(long, value_name = "REV")]
    base: Option<String>,

    /// Compare the merge base with this exact commit, ignoring local edits
    #[arg(long, value_name = "REV", requires = "base")]
    head: Option<String>,

    /// JSON always includes all regions and their contributions
    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

fn main() -> ExitCode {
    let Command::Check(options) = Cli::parse().command;
    if options.staged {
        return review::run(git::Request::Staged, &options);
    }
    if let Some(base) = &options.base {
        let request = match &options.head {
            Some(head) => git::Request::Revisions { base, head },
            None => git::Request::Worktree(base),
        };
        return review::run(request, &options);
    }
    let report = scan::check(&options.paths, options.max_complexity);
    let status = if !report.errors.is_empty() {
        2
    } else if options.fail && report.above_limit > 0 {
        1
    } else {
        0
    };
    if let Err(error) = display(&report, &options)
        && error.kind() != io::ErrorKind::BrokenPipe
    {
        eprintln!("knalr: {error}");
        return ExitCode::from(2);
    }
    ExitCode::from(status)
}

fn display(report: &Report, options: &Options) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    match options.format {
        Format::Json => {
            serde_json::to_writer(&mut out, report)?;
            writeln!(out)?;
        }
        Format::Text => {
            for error in &report.errors {
                eprint!("{}", error.path.display());
                if let Some(at) = error.issue.at {
                    eprint!(":{}:{}", at.line, at.column);
                }
                eprintln!(": error: {}", error.issue.message);
            }
            for file in &report.files {
                for region in &file.regions {
                    let exceeded = region.score > report.max_complexity;
                    if !exceeded && !options.explain {
                        continue;
                    }
                    write!(
                        out,
                        "{}:{}:{}  {}  score {}",
                        file.path.display(),
                        region.at.line,
                        region.at.column,
                        region.name,
                        region.score
                    )?;
                    if let Some(at) = region.enclosing {
                        write!(out, "  (inside function at {}:{})", at.line, at.column)?;
                    }
                    if exceeded {
                        write!(out, "  [above {}]", report.max_complexity)?;
                    }
                    writeln!(out)?;
                    if options.explain {
                        for point in &region.contributions {
                            writeln!(
                                out,
                                "  {}:{}  +{}  {}",
                                point.at.line, point.at.column, point.points, point.kind
                            )?;
                        }
                    }
                }
            }
            show_wrappers(&mut out, report.forwarding.as_deref())?;
            writeln!(
                out,
                "Files scored: {}   Above {}: {}   Errors: {}",
                report.files.len(),
                report.max_complexity,
                report.above_limit,
                report.errors.len()
            )?;
        }
    }
    out.flush()
}

fn show_wrappers(out: &mut impl Write, findings: Option<&[knalr::Forwarding]>) -> io::Result<()> {
    for finding in findings.unwrap_or_default() {
        let first = &finding.chain[0];
        let last = finding.chain.last().unwrap();
        let route = finding
            .chain
            .iter()
            .map(|site| site.name.as_str())
            .collect::<Vec<_>>()
            .join(" -> ");
        let noun = if finding.arguments == 1 {
            "argument"
        } else {
            "arguments"
        };
        writeln!(
            out,
            "{}:{}:{}  {route}  [{}]",
            first.path.display(),
            first.at.line,
            first.at.column,
            finding.rule
        )?;
        writeln!(
            out,
            "  {} {noun} passed unchanged. Could callers use {}() directly?",
            finding.arguments, last.name
        )?;
    }
    Ok(())
}
