//! Distinguish storing syntax from immediately evaluating it.
use air_r_syntax::{RCall, RUnaryExpression};
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Expr, Pipe, Walker, arguments, selector_argument};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Evaluate,
    Quote,
    Substitute,
    Capture,
    CaptureList,
    Data,
}

pub(super) fn classify(package: &str, name: &str) -> Option<Mode> {
    Some(match (package, name) {
        ("" | "base", "eval" | "eval.parent") | ("" | "rlang", "eval_tidy" | "eval_bare") => {
            Mode::Evaluate
        }
        ("" | "base", "quote" | "expression") => Mode::Quote,
        ("" | "base", "substitute") => Mode::Substitute,
        ("" | "base", "alist") => Mode::Data,
        ("" | "rlang", "expr" | "quo") => Mode::Capture,
        ("" | "rlang", "exprs" | "quos") => Mode::CaptureList,
        _ => return None,
    })
}

impl Walker<'_> {
    pub(super) fn quotation(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        mode: Mode,
        evaluated: bool,
    ) -> SyntaxResult<()> {
        let args = arguments(&call, pipe)?;
        let formals: &[&str] = match super::callee(&call.function()?)?
            .as_ref()
            .map(|(_, n)| n.as_str())
        {
            Some("eval.parent") => &["expr", "n"],
            Some("eval_tidy") => &["expr", "data", "env"],
            Some("eval") => &["expr", "envir", "enclos"],
            _ => &["expr", "env"],
        };
        let expr = selector_argument(&args, formals);
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            match mode {
                Mode::Evaluate => self.push(
                    value,
                    Context {
                        evaluated: Some(i) == expr,
                        ..ctx
                    },
                ),
                Mode::Data => {}
                Mode::Substitute if Some(i) != expr => self.push(value, ctx),
                Mode::Quote | Mode::Substitute | Mode::Capture if evaluated => {
                    self.push(value, ctx)
                }
                Mode::CaptureList
                    if matches!(
                        arg.name.as_deref(),
                        Some(".named" | ".ignore_empty" | ".unquote_names")
                    ) =>
                {
                    self.push(value, ctx)
                }
                Mode::Capture | Mode::CaptureList => self.injections(value, ctx)?,
                Mode::Quote | Mode::Substitute => {}
            }
        }
        Ok(())
    }

    // !! and !!! evaluate an operand while building a tidy expression.
    // Once we find one, leave its subtree to the regular walker.
    fn injections(&mut self, value: Expr, ctx: Context) -> SyntaxResult<()> {
        let mut pending = vec![value.into_syntax()];
        while let Some(node) = pending.pop() {
            if let Some(first) = RUnaryExpression::cast(node.clone())
                && first.operator()?.text_trimmed() == "!"
                && let Expr::RUnaryExpression(second) = first.argument()?
                && second.operator()?.text_trimmed() == "!"
            {
                self.push(second.argument()?, ctx);
            } else {
                pending.extend(node.children());
            }
        }
        Ok(())
    }
}
