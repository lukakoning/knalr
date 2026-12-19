//! A flat lookup is easy to scan. A decision in a result requires the reader
//! to keep track of the row that selected it.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Expr, Pipe, Rule, Walker, arguments, parameter};

impl Walker<'_> {
    pub(super) fn table(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        rule: Rule,
    ) -> SyntaxResult<()> {
        let Some(token) = super::unparenthesized(call.function()?)?
            .syntax()
            .last_token()
        else {
            return Ok(());
        };
        let kind = rule.label();
        let at = if matches!(
            ctx.parent,
            Some("case_when" | "replace_when" | "fcase" | "ifelse" | "if_else" | "fifelse")
        ) {
            self.add(ctx, token, rule)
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
        let mut bounds = Bounds::default();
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
                if !is_result {
                    self.case_row(&mut bounds, &value, ctx, at)?;
                } else if arg.name.as_deref() == Some("default") {
                    self.case_fallback(ctx, &value, at);
                }
                self.push(value, if is_result { result } else { ctx });
            } else if arg.name.as_deref() == Some(".default") {
                self.case_fallback(ctx, &value, at);
                self.push(value, result);
            } else if let Expr::RBinaryExpression(row) = super::unparenthesized(value.clone())?
                && row.operator()?.text_trimmed() == "~"
            {
                self.case_row(&mut bounds, &row.left()?, ctx, at)?;
                self.push(row.left()?, ctx);
                self.push(row.right()?, result);
            } else {
                self.push(value, ctx);
            }
        }
        Ok(())
    }
}

// For each identifier and direction keep the broadest earlier threshold.
// Ignore calls, masks, computed bounds, and comparisons across variables.
#[derive(Default)]
struct Bounds(std::collections::BTreeMap<(String, bool), (f64, bool, crate::Position)>);

impl Walker<'_> {
    fn case_fallback(&mut self, ctx: Context, value: &Expr, table: crate::Position) {
        let at = self
            .lines
            .position(value.syntax().text_trimmed_range().start().into());
        self.observe(ctx, "case default", at, None, Some(table));
    }

    fn case_row(
        &mut self,
        bounds: &mut Bounds,
        expr: &Expr,
        ctx: Context,
        table: crate::Position,
    ) -> SyntaxResult<()> {
        let at = self
            .lines
            .position(expr.syntax().text_trimmed_range().start().into());
        let condition = super::unparenthesized(expr.clone())?;
        let kind = match &condition {
            Expr::RCall(call)
                if super::callee(&call.function()?)?.is_some_and(|(pkg, name)| {
                    matches!(pkg.as_str(), "" | "base") && name == "is.na"
                }) =>
            {
                "case is.na"
            }
            _ if condition.syntax().text_trimmed() == "TRUE" => "case TRUE",
            _ => "case row",
        };
        self.observe(ctx, kind, at, None, Some(table));
        self.check_bound(bounds, &condition, ctx);
        Ok(())
    }

    fn check_bound(&mut self, bounds: &mut Bounds, expr: &Expr, ctx: Context) {
        let Some(Expr::RBinaryExpression(test)) = super::unparenthesized(expr.clone()).ok() else {
            return;
        };
        let (Ok(Expr::RIdentifier(id)), Ok(token), Ok(rhs)) =
            (test.left(), test.operator(), test.right())
        else {
            return;
        };
        let (greater, inclusive) = match token.text_trimmed() {
            ">" => (true, false),
            ">=" => (true, true),
            "<" => (false, false),
            "<=" => (false, true),
            _ => return,
        };
        let Ok(value) = rhs
            .syntax()
            .text_trimmed()
            .to_string()
            .trim_end_matches('L')
            .parse::<f64>()
        else {
            return;
        };
        if !value.is_finite() {
            return;
        }
        let value = if greater { value } else { -value };
        let name = id.syntax().text_trimmed().to_string();
        let at = self
            .lines
            .position(token.text_trimmed_range().start().into());
        let key = (name.clone(), greater);
        if let Some(&(prev, closed, earlier)) = bounds.0.get(&key)
            && (value > prev || (value == prev && (closed || !inclusive)))
        {
            self.observe(ctx, "covered threshold", at, Some(name), Some(earlier));
        } else {
            bounds.0.insert(key, (value, inclusive, at));
        }
    }
}
