//! Syntax restrictions enforced by R beyond the pinned Air grammar.
use crate::{AnalysisError, Lines};
use air_r_syntax::{AnyRExpression as Expr, RRoot, RSyntaxNode as Node};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};
use std::collections::HashSet;

fn extraction_root(mut expr: Expr) -> SyntaxResult<Option<Node>> {
    loop {
        expr = match expr {
            Expr::RExtractExpression(x) => x.left()?,
            Expr::RSubset(x) => x.function()?,
            Expr::RSubset2(x) => x.function()?,
            Expr::RIdentifier(x) if x.syntax().text_trimmed() == "_" => {
                return Ok(Some(x.into_syntax()));
            }
            _ => return Ok(None),
        };
    }
}

fn invalid_escape(s: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    while let Some((at, ch)) = chars.next() {
        if ch == '\\'
            && let Some((_, escape)) = chars.next()
            && !matches!(
                escape,
                ' ' | 'a' | 'b' | 'f' | 'n' | 'r' | 't' | 'v' | '\\' | '\'' | '"' | '\x60' | '0'
                    ..='7' | 'x' | 'u' | 'U' | '\r' | '\n'
            )
        {
            return Some(at);
        }
    }
    None
}

pub(super) fn check(root: &RRoot, lines: &Lines<'_>) -> Result<(), AnalysisError> {
    let error = |node: &Node, message: &str| AnalysisError {
        at: Some(lines.position(node.text_trimmed_range().start().into())),
        message: message.into(),
    };
    // Visit parents first. An underscore is legal only where a pipe
    // explicitly consumed it. Nested pipe calls own their own placeholders.
    let mut allowed = HashSet::new();
    for node in root.syntax().descendants() {
        match Expr::cast(node.clone()) {
            Some(Expr::RFunctionDefinition(f)) => {
                let mut seen = HashSet::new();
                if let Ok(params) = f.parameters() {
                    for param in params.items().iter().flatten() {
                        if let Ok(name) = param.name() {
                            let raw = name.syntax().text_trimmed().to_string();
                            if !seen.insert(raw.trim_matches('\x60').to_owned()) {
                                return Err(error(name.syntax(), "Repeated formal argument"));
                            }
                        }
                    }
                }
            }
            Some(Expr::RBinaryExpression(b))
                if b.operator().is_ok_and(|op| op.text_trimmed() == "|>") =>
            {
                let Ok(rhs) = b.right() else { continue };
                if let Expr::RCall(call) = &rhs {
                    let mut found = false;
                    if let Ok(args) = call.arguments() {
                        for arg in args.items().iter().flatten() {
                            if let Some(Expr::RIdentifier(id)) = arg.value()
                                && id.syntax().text_trimmed() == "_"
                            {
                                if found || arg.name_clause().is_none() {
                                    return Err(error(
                                        id.syntax(),
                                        "A pipe placeholder must be a single named argument",
                                    ));
                                }
                                found = true;
                                allowed.insert(id.syntax().text_trimmed_range().start());
                            }
                        }
                    }
                } else if let Ok(Some(id)) = extraction_root(rhs.clone())
                    && !matches!(rhs, Expr::RIdentifier(_))
                {
                    allowed.insert(id.text_trimmed_range().start());
                } else {
                    return Err(error(
                        rhs.syntax(),
                        "Expected a call or placeholder extraction after |>",
                    ));
                }
            }
            Some(Expr::RIdentifier(id))
                if id.syntax().text_trimmed() == "_"
                    && !allowed.remove(&node.text_trimmed_range().start()) =>
            {
                return Err(error(&node, "Invalid use of the pipe placeholder"));
            }
            Some(Expr::AnyRValue(value)) if value.as_r_string_value().is_some() => {
                let literal = node.text_trimmed().to_string();
                if literal.starts_with(['\'', '"'])
                    && let Some(offset) = invalid_escape(&literal)
                {
                    let start: usize = node.text_trimmed_range().start().into();
                    return Err(AnalysisError {
                        at: Some(lines.position(start + offset)),
                        message: "Unrecognised string escape".into(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}
