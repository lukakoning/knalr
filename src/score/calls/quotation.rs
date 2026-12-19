//! Distinguish storing syntax from immediately evaluating it.
use air_r_syntax::{RCall, RUnaryExpression};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{
    Context, Expr, Pipe, Walker, arguments, parameter, selector_argument, unparenthesized,
};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Evaluate,
    Quote,
    Bquote,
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
        ("" | "base", "bquote") => Mode::Bquote,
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
        let mut args = arguments(&call, pipe)?;
        if matches!(mode, Mode::Bquote) {
            let names = ["expr", "where", "splice"];
            // These three prefixes are distinct even at one character.
            for arg in &mut args {
                if let Some(label) = &mut arg.name
                    && !label.is_empty()
                    && let Some(full) = names.iter().find(|n| n.starts_with(label.as_str()))
                {
                    *label = (*full).into();
                }
            }
            let splice = parameter(&args, &names, 2)
                .and_then(|i| args[i].value.clone())
                .map(unparenthesized)
                .transpose()?
                .is_some_and(|v| matches!(v, Expr::RTrueExpression(_)));
            if let Some(i) = parameter(&args, &names, 0)
                && let Some(template) = args[i].value.take()
            {
                self.bquote(template, ctx, splice, evaluated)?;
            }
        }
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
                Mode::Bquote => self.push(value, ctx),
                Mode::Substitute if Some(i) != expr => self.push(value, ctx),
                Mode::Quote | Mode::Substitute if evaluated => self.push(value, ctx),
                Mode::CaptureList
                    if matches!(
                        arg.name.as_deref(),
                        Some(".named" | ".ignore_empty" | ".unquote_names")
                    ) =>
                {
                    self.push(value, ctx)
                }
                Mode::Capture | Mode::CaptureList => {
                    self.injections(&value, ctx)?;
                    if evaluated && matches!(mode, Mode::Capture) {
                        self.push(value, ctx);
                    }
                }
                Mode::Quote | Mode::Substitute => {}
            }
        }
        Ok(())
    }

    // .() runs in the construction context, even inside a stored function
    // or a branch. If eval() consumes the template, skip those sites on
    // the second walk so they cannot inherit the template's owner or depth.
    fn bquote(
        &mut self,
        template: Expr,
        ctx: Context,
        splice: bool,
        evaluated: bool,
    ) -> SyntaxResult<()> {
        let mut pending = vec![template.syntax().clone()];
        while let Some(node) = pending.pop() {
            if let Some(call) = RCall::cast(node.clone())
                && let Expr::RIdentifier(id) = call.function()?
                && match id.syntax().text_trimmed().to_string().trim_matches('`') {
                    "." => true,
                    ".." => splice,
                    _ => false,
                }
            {
                if self.unquoted.insert(node.text_trimmed_range())
                    && let Some(arg) = call.arguments()?.items().iter().next()
                    && let Some(operand) = arg?.value()
                {
                    self.push(operand, ctx);
                }
            } else {
                pending.extend(node.children());
            }
        }
        if evaluated {
            self.push(template, ctx);
        }
        Ok(())
    }

    // !! and !!! evaluate an operand while building a tidy expression.
    // Once we find one, leave its subtree to the regular walker.
    fn injections(&mut self, value: &Expr, ctx: Context) -> SyntaxResult<()> {
        let mut pending = vec![value.syntax().clone()];
        while let Some(node) = pending.pop() {
            if let Some(first) = RUnaryExpression::cast(node.clone())
                && first.operator()?.text_trimmed() == "!"
                && let Expr::RUnaryExpression(second) = first.argument()?
                && second.operator()?.text_trimmed() == "!"
            {
                if self.unquoted.insert(node.text_trimmed_range()) {
                    self.push(second.argument()?, ctx);
                }
            } else {
                pending.extend(node.children());
            }
        }
        Ok(())
    }
}
