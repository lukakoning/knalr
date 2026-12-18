//! Follow direct function bindings in source order without executing R.
use air_r_syntax::{
    RArgumentNameClause, RBinaryExpression, RExpressionStatement, RExtractExpression,
    RNamespaceExpression,
};
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Expr, Node, Walker, calls};

// In left_join(x, y = y), only the value refers to the local binding.
// Field names and namespace-qualified names are also independent of it.
pub(super) fn local_name(node: &Node) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if RArgumentNameClause::can_cast(parent.kind()) || RNamespaceExpression::can_cast(parent.kind())
    {
        return false;
    }
    if let Some(extract) = RExtractExpression::cast(parent) {
        return extract.left().is_ok_and(|lhs| lhs.syntax() == node);
    }
    true
}

pub(super) fn assigned(node: &Node) -> SyntaxResult<bool> {
    let Some(parent) = node.parent().and_then(RBinaryExpression::cast) else {
        return Ok(false);
    };
    Ok(match parent.operator()?.text_trimmed() {
        "<-" | "=" | "<<-" => parent.left()?.syntax() == node,
        "->" | "->>" => parent.right()?.syntax() == node,
        _ => false,
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Function(usize),
    Local,
    Reactive(crate::Position),
    Fields(crate::Position),
    Parameter(usize),
    Unknown,
}

// Each pending subtree keeps an index into the bindings visible at its start.
// Adding a parameter or a later assignment leaves earlier subtrees unchanged.
pub(super) struct Local {
    name: String,
    origin: Origin,
    parent: Option<usize>,
}

impl Walker<'_> {
    pub(super) fn bind(&mut self, ctx: &mut Context, name: String, origin: Origin) {
        let parent = ctx.scope.replace(self.bindings.len());
        self.bindings.push(Local {
            name,
            origin,
            parent,
        });
    }

    pub(super) fn lookup(&self, ctx: Context, name: &str) -> Origin {
        let mut next = ctx.scope;
        while let Some(index) = next {
            let item = &self.bindings[index];
            if item.name == name {
                return item.origin;
            }
            next = item.parent;
        }
        Origin::Unknown
    }

    pub(super) fn statements(&mut self, list: Node, mut ctx: Context) -> SyntaxResult<()> {
        // A standalone brace group runs in this same R environment.
        // Flatten only unconditional statements, never branch bodies.
        let mut pending = vec![list.children()];
        while let Some(iter) = pending.last_mut() {
            let Some(node) = iter.next() else {
                pending.pop();
                continue;
            };
            let Some(statement) = RExpressionStatement::cast(node.clone()) else {
                self.work.push((node, ctx));
                continue;
            };
            let expression = calls::unparenthesized(statement.expression()?)?;
            if let Expr::RBracedStatements(group) = expression {
                pending.push(group.statements().syntax().children());
                continue;
            }
            self.work.push((node, ctx));
            let Expr::RBinaryExpression(binary) = expression else {
                continue;
            };
            let (target, value) = match binary.operator()?.text_trimmed() {
                "<-" | "=" => (binary.left()?, binary.right()?),
                "->" => (binary.right()?, binary.left()?),
                _ => continue,
            };
            let Expr::RIdentifier(id) = target else {
                continue;
            };
            let label = id.syntax().text_trimmed().to_string();
            let name = label.trim_matches('`');
            let value = calls::unparenthesized(value)?;
            if let Expr::RCall(call) = &value
                && let Some((pkg, f)) = calls::callee(&call.function()?)?
                && matches!(f.as_str(), "reactiveVal" | "reactiveValues")
                && (pkg == "shiny" || (pkg.is_empty() && self.lookup(ctx, &f) == Origin::Unknown))
            {
                let at = self
                    .lines
                    .position(id.syntax().text_trimmed_range().start().into());
                self.reactive_owners.insert(at, ctx.region);
                let origin = if f == "reactiveVal" {
                    Origin::Reactive(at)
                } else {
                    Origin::Fields(at)
                };
                self.bind(&mut ctx, name.to_owned(), origin);
                continue;
            }
            // Track only names that can change how a call is scored.
            if name != self.regions[ctx.region].name.trim_matches(['`', '\'', '"'])
                && !calls::known(name)
                && !matches!(
                    self.lookup(ctx, name),
                    Origin::Reactive(_) | Origin::Fields(_)
                )
            {
                continue;
            }
            // R skips non-functions in function lookup. A plain assignment
            // of data is insufficient evidence of a replacement function.
            if matches!(value, Expr::AnyRValue(_)) {
                if matches!(self.lookup(ctx, name), Origin::Fields(_)) {
                    self.bind(&mut ctx, name.to_owned(), Origin::Unknown);
                }
                continue;
            }
            let origin = if matches!(value, Expr::RFunctionDefinition(_))
                || calls::callee(&value)?
                    .is_some_and(|(pkg, f)| matches!(pkg.as_str(), "" | "base") && f == "identity")
            {
                Origin::Local
            } else {
                Origin::Unknown
            };
            self.bind(&mut ctx, name.to_owned(), origin);
        }
        Ok(())
    }
}
