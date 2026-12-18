//! dplyr combines filter predicates with AND. Keep those commas in source
//! order with explicit operators so all spellings share one scoring rule.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Pipe, Walker, arguments, callee, parameter, unparenthesized};
use crate::score::LogicalOp;

pub(super) enum Mask {
    Filter,
    All,
    Any,
}

impl Walker<'_> {
    // The comma in c(a, b) represents a run of OR (if_any) or AND
    // (if_all). The predicate callback itself keeps its own logical runs.
    pub(super) fn column_mask(
        &mut self,
        incoming: Context,
        name: &str,
        args: &[Argument],
    ) -> SyntaxResult<()> {
        let Some((group, true)) = incoming.logic else {
            return Ok(());
        };
        let Some(cols) = parameter(args, &[".cols"], 0).and_then(|i| args[i].value.clone()) else {
            return Ok(());
        };
        let Expr::RCall(selection) = unparenthesized(cols)? else {
            return Ok(());
        };
        if !callee(&selection.function()?)?
            .is_some_and(|(pkg, f)| matches!(pkg.as_str(), "" | "base") && f == "c")
        {
            return Ok(());
        }
        let items = selection.arguments()?.items();
        let mut names = std::collections::BTreeSet::new();
        for item in items.iter() {
            let item = item?;
            let Some(value) = item.value() else {
                return Ok(());
            };
            if item.name_clause().is_some()
                || !matches!(&value, Expr::RIdentifier(_))
                    && !matches!(&value, Expr::AnyRValue(v) if v.as_r_string_value().is_some())
            {
                return Ok(());
            }
            names.insert(
                value
                    .syntax()
                    .text_trimmed()
                    .to_string()
                    .trim_matches(['\'', '"', '`'])
                    .to_owned(),
            );
        }
        if names.len() >= 2
            && let Some(comma) = items.separators().next()
        {
            self.logical_groups[group].1.push(LogicalOp {
                token: comma?,
                kind: if name == "if_any" { "|" } else { "&" },
            });
        }
        Ok(())
    }

    pub(super) fn mask(
        &mut self,
        call: RCall,
        incoming: Context,
        pipe: Option<Pipe>,
        mask: Mask,
    ) -> SyntaxResult<()> {
        let ctx = incoming.child();
        let args = arguments(&call, pipe)?;
        let filter = matches!(mask, Mask::Filter);
        if filter {
            self.local_grouping(ctx, &args, ".by")?;
            self.transformations.record(
                &call,
                ctx.region,
                super::transformations::Transform::Rows(".data"),
                &args,
            );
        }
        let data = filter.then(|| parameter(&args, &[".data"], 0)).flatten();
        // A filter returns rows. when_all/when_any return a mask that
        // can join an enclosing run of operators.
        let group = self.logic_group(if filter { ctx } else { incoming }, true);
        let kind = if matches!(mask, Mask::Any) { "|" } else { "&" };
        let mut seen = false;
        let mut implicit_input = false;
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            if Some(i) == data || arg.name.is_some() {
                self.push(value, ctx);
                continue;
            }
            // With a piped first predicate there is no comma before the
            // second one. The pipe itself joins those predicates.
            let separator = if implicit_input {
                call.syntax().first_token().and_then(|t| t.prev_token())
            } else {
                arg.source
                    .as_ref()
                    .and_then(|arg| arg.syntax().first_token())
                    .and_then(|t| t.prev_token())
            };
            if seen && let Some(token) = separator {
                self.logical_groups[group].1.push(LogicalOp { token, kind });
            }
            implicit_input = arg.source.is_none();
            self.push(
                value,
                Context {
                    logic: Some((group, true)),
                    ..ctx
                },
            );
            seen = true;
        }
        Ok(())
    }
}
