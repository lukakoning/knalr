//! A flat lookup is easy to scan. A decision in a result requires the reader
//! to keep track of the row that selected it.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Expr, Pipe, Walker, arguments, parameter};

impl Walker<'_> {
    pub(super) fn table(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        kind: &'static str,
    ) -> SyntaxResult<()> {
        let Some(token) = super::unparenthesized(call.function()?)?
            .syntax()
            .last_token()
        else {
            return Ok(());
        };
        let at = if matches!(ctx.parent, Some("case_when" | "replace_when" | "fcase")) {
            self.add(ctx, token, kind, ctx.depth + 1)
        } else {
            let at = self
                .lines
                .position(token.text_trimmed_range().start().into());
            self.nesting
                .push(crate::score::nesting::Level::new(ctx, kind, at, false));
            at
        };
        let result = ctx.nested(kind, at);
        let args = arguments(&call, pipe)?;
        let input = (kind == "replace_when")
            .then(|| parameter(&args, &["x"], 0))
            .flatten();
        let mut next_is_value = false;
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            if Some(i) == input {
                self.push(value, ctx);
            } else if kind == "fcase" {
                // fcase alternates condition and value, excluding the named fallback.
                let is_result = match arg.name.as_deref() {
                    Some("default") => true,
                    _ => {
                        let is_value = next_is_value;
                        next_is_value = !next_is_value;
                        is_value
                    }
                };
                self.push(value, if is_result { result } else { ctx });
            } else if arg.name.as_deref() == Some(".default") {
                self.push(value, result);
            } else if let Expr::RBinaryExpression(row) = super::unparenthesized(value.clone())?
                && row.operator()?.text_trimmed() == "~"
            {
                self.push(row.left()?, ctx);
                self.push(row.right()?, result);
            } else {
                self.push(value, ctx);
            }
        }
        Ok(())
    }
}
