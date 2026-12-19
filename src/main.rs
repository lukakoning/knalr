mod config;
mod git;
mod output;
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
    /// Score .R files and R chunks in .Rmd and .qmd documents without executing them
    Check(Options),
}

#[derive(Args)]
struct Options {
    /// Files or directories to scan recursively
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,

    /// Read UTF-8 from stdin using this virtual filename and its project settings
    #[arg(long, value_name="PATH", conflicts_with_all=["paths","staged","base","head"])]
    stdin_filename: Option<PathBuf>,

    /// Set one limit for every unit, overriding all knalr.toml limits (default 15)
    #[arg(long)]
    max_complexity: Option<usize>,

    /// Show all units and all contributions in source order
    #[arg(long)]
    explain: bool,

    /// List all scores compactly, omitting contribution details
    #[arg(long, conflicts_with = "explain")]
    summary: bool,

    /// Include passing units with review notes, without changing the exit status
    #[arg(long, conflicts_with_all = ["summary", "explain"])]
    advisories: bool,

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

    /// Choose text or versioned JSON for the same findings
    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

fn main() -> ExitCode {
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        let args: Vec<_> = std::env::args_os().take_while(|a| a != "--").collect();
        if error.exit_code() == 2
            && (args.iter().any(|a| a == "--format=json")
                || args
                    .windows(2)
                    .any(|a| a[0] == "--format" && a[1] == "json"))
        {
            let mut report = serde_json::json!(output::VERSIONS);
            report["errors"] = serde_json::json!([{"message":error.to_string(),"kind":"usage"}]);
            let _ = writeln!(io::stdout().lock(), "{report}");
            std::process::exit(2);
        }
        error.exit()
    });
    let Command::Check(options) = cli.command;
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
    let report = scan::check(&options);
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
            if !report.weights.is_empty() {
                writeln!(out, "Using project weights from knalr.toml")?;
            }
            for error in &report.errors {
                eprint!("{}", error.path.display());
                if let Some(at) = error.issue.at {
                    eprint!(":{}:{}", at.line, at.column);
                }
                eprintln!(": error: {}", error.issue.message);
            }
            for file in &report.files {
                for region in &file.regions {
                    let limit = report.thresholds.effective(region.unit);
                    output::header(&mut out, &file.path, region, &report.thresholds)?;
                    if options.summary {
                        output::summary(&mut out, region, &region.score.to_string(), limit)?;
                        continue;
                    }
                    writeln!(out)?;
                    output::details(
                        &mut out,
                        region,
                        &region.score.to_string(),
                        (region.score > limit).then_some(limit),
                        None,
                        options.explain,
                    )?;
                }
            }
            writeln!(
                out,
                "Files scored: {}   Above {}: {}   Errors: {}",
                report.files_scored,
                if report.thresholds.limits.is_empty() {
                    report.thresholds.max_complexity.to_string()
                } else {
                    "limit".into()
                },
                report.above_limit,
                report.errors.len()
            )?;
        }
    }
    out.flush()
}
