//! dplyr combines filter predicates with AND. Keep those commas in source
//! order with explicit operators so all spellings share one scoring rule.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Pipe, Walker, arguments, parameter};
use crate::score::LogicalOp;

pub(super) enum Mask {
    Filter,
    All,
    Any,
}

impl Walker<'_> {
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
            self.transformations.record(
                &call,
                ctx.region,
                super::transformations::Transform::Rows(".data"),
                &args,
            );
        }
        let data = filter.then(|| parameter(&args, &[".data"], 0)).flatten();
        // A filter returns rows. Only when_all/when_any return a mask that
        // can join an enclosing run of operators.
        let group = self.logic_group(if filter { ctx } else { incoming }, true);
        let kind = if matches!(mask, Mask::Any) { "|" } else { "&" };
        let mut seen = false;
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            if Some(i) == data || arg.name.is_some() {
                self.push(value, ctx);
                continue;
            }
            if seen
                && let Some(token) = arg
                    .source
                    .and_then(|arg| arg.syntax().first_token())
                    .and_then(|token| token.prev_token())
                && token.text_trimmed() == ","
            {
                self.logical_groups[group].1.push(LogicalOp { token, kind });
            }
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
