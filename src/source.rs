//! Split a document into independent R inputs. Markdown handles fences and
//! nested examples. Air sees only R, with the original line and column numbers.
use std::borrow::Cow;
use std::path::Path;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::{AnalysisError, Lines};

/// Counts for recognised, closed R fences. Dynamic eval options are
/// included in selected since the checker never executes a document.
#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct Chunks {
    pub selected: usize,
    pub skipped: usize,
    pub uncertain: usize,
}

pub(crate) struct Unit<'a> {
    pub code: Cow<'a, str>,
    pub offset: usize,
    pub chunk: Option<String>,
}

fn document(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rmd") || ext.eq_ignore_ascii_case("qmd"))
}

pub fn supports(path: &Path) -> bool {
    document(path)
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("r"))
}

pub(crate) fn units<'a>(
    path: &Path,
    text: &'a str,
    counts: &mut Chunks,
) -> Result<Vec<Unit<'a>>, AnalysisError> {
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !document(path) {
        return Ok(vec![Unit {
            code: source.into(),
            offset: 0,
            chunk: None,
        }]);
    }
    let lines = Lines::new(source);
    // A container tag such as <details> can hide a following executable
    // fence inside a CommonMark HTML block. Neutralise just the markup in
    // the Markdown view, preserving byte offsets and the original R text.
    let markdown = container_view(source);
    let mut events =
        Parser::new_ext(&markdown, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS).into_offset_iter();
    let mut chunks = Vec::new();
    while let Some((event, span)) = events.next() {
        let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event else {
            continue;
        };
        let Some(options) = r_options(&info) else {
            continue;
        };
        let open = lines.position(span.start);
        let mut cursor = source[span.clone()]
            .find('\n')
            .map_or(span.end, |n| span.start + n + 1);
        let mut code = String::new();
        for (event, part) in events.by_ref() {
            if matches!(event, Event::End(TagEnd::CodeBlock)) {
                break;
            }
            if let Event::Text(text) = event {
                // Markdown removes list indentation and blockquote markers.
                // Restore their width so annotations point at the original R.
                code.extend(
                    source[cursor..part.start]
                        .chars()
                        .map(|c| if c == '\r' { c } else { ' ' }),
                );
                if markdown[part.clone()] != source[part.clone()] {
                    code.push_str(&source[part.clone()]);
                } else {
                    code.push_str(&text);
                }
                cursor = part.end;
            }
        }
        let closing = &source[cursor..span.end];
        if !closing.contains("```") && !closing.contains("~~~") {
            return Err(AnalysisError {
                at: Some(open),
                message: "Unclosed R chunk".into(),
            });
        }
        let Some(label) = chunk_name(options, &code, counts) else {
            continue;
        };
        counts.selected += 1;
        chunks.push(Unit {
            code: code.into(),
            offset: open.line,
            chunk: Some(label),
        });
    }
    Ok(chunks)
}

fn container_view(source: &str) -> Cow<'_, str> {
    let mut view = Cow::Borrowed(source);
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if let Some(tag) = trimmed.strip_prefix('<') {
            let name = tag
                .trim_start_matches('/')
                .split([' ', '>', '\t'])
                .next()
                .unwrap_or("");
            if [
                "details",
                "summary",
                "div",
                "section",
                "article",
                "aside",
                "figure",
                "figcaption",
            ]
            .iter()
            .any(|candidate| name.eq_ignore_ascii_case(candidate))
            {
                let at = start + line.len() - trimmed.len();
                view.to_mut().replace_range(at..at + 1, "x");
            }
        }
        start += line.len();
    }
    view
}

// Require knitr/Quarto's braced engine. Plain highlighted examples and
// inline R snippets are prose for the purpose of this check.
fn r_options(info: &str) -> Option<&str> {
    let header = info.trim().strip_prefix('{')?.strip_suffix('}')?.trim();
    let end = header.find([',', ' ', '\t']).unwrap_or(header.len());
    header[..end]
        .eq_ignore_ascii_case("r")
        .then(|| header[end..].trim())
}

// Read only literal labels and opt-outs. Other options can be arbitrary R
// expressions. Never evaluate them or interpret the document's YAML.
fn chunk_name(options: &str, code: &str, counts: &mut Chunks) -> Option<String> {
    let mut label = "";
    let mut enabled = Some(true);
    for (i, part) in header_fields(options).enumerate() {
        if let Some((key, value)) = part.split_once('=') {
            match key.trim() {
                "label" => label = value,
                "eval" => {
                    enabled = match value.trim() {
                        "FALSE" => Some(false),
                        "TRUE" => Some(true),
                        _ => None,
                    }
                }
                _ => {}
            }
        } else if i == 0 {
            label = part;
        }
    }
    let mut margin = None;
    for line in code
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty())
    {
        let Some(option) = line.strip_prefix("#|") else {
            break;
        };
        if option.trim().is_empty() || option.trim_start().starts_with('#') {
            continue;
        }
        // Only a top-level key is an option. Indented text can belong to
        // a YAML block scalar, e.g. a caption containing "eval: false".
        let indent = option.len() - option.trim_start().len();
        if indent != *margin.get_or_insert(indent) {
            continue;
        }
        let Some((key, value)) = option.split_once([':', '=']) else {
            continue;
        };
        match key.trim() {
            "label" => label = value,
            "eval" => {
                enabled = value
                    .split('#')
                    .next()?
                    .trim()
                    .to_ascii_lowercase()
                    .parse()
                    .ok()
            }
            _ => {}
        }
    }
    match enabled {
        Some(false) => {
            counts.skipped += 1;
            return None;
        }
        None => counts.uncertain += 1,
        Some(true) => {}
    }
    let label = label.trim().trim_matches(['\'', '"']);
    Some(if label.is_empty() || label.contains(char::is_control) {
        "<chunk>".into()
    } else {
        format!("<chunk {label}>")
    })
}

// A comma inside a caption or a call does not introduce another option.
fn header_fields(header: &str) -> impl Iterator<Item = &str> {
    let mut quote = None;
    let mut escape = false;
    let mut depth = 0usize;
    header.split(move |c| {
        if let Some(end) = quote {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == end {
                quote = None;
            }
        } else {
            match c {
                '\'' | '"' | '`' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => return true,
                _ => {}
            }
        }
        false
    })
}
