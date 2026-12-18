//! Link adjacent if statements without inferring which branch ran.
use std::collections::BTreeSet;

use air_r_syntax::{RExpressionStatement, RIfStatement};
use biome_rowan::{AstNode, SyntaxResult};

use super::{Context, Expr, Walker, binding_parent, bindings, calls};
use crate::Position;

pub(super) struct Test {
    at: Position,
    previous: Position,
    names: BTreeSet<String>,
}

fn name(value: &Expr) -> SyntaxResult<Option<String>> {
    Ok(match value {
        Expr::RIdentifier(id) => Some(id.syntax().text_trimmed().to_string()),
        Expr::RExtractExpression(field) if field.operator()?.text_trimmed() == "$" => {
            let Expr::RIdentifier(id) = field.left()? else {
                return Ok(None);
            };
            Some(format!(
                "{}${}",
                id.syntax().text_trimmed(),
                field.right()?.syntax().text_trimmed()
            ))
        }
        _ => None,
    })
}

fn branch_writes(body: Expr) -> SyntaxResult<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let statements = match calls::unparenthesized(body)? {
        Expr::RBracedStatements(group) => group
            .statements()
            .syntax()
            .children()
            .filter_map(RExpressionStatement::cast)
            .map(|s| s.expression())
            .collect::<SyntaxResult<Vec<_>>>()?,
        single => vec![single],
    };
    for expr in statements {
        match calls::unparenthesized(expr)? {
            Expr::RBinaryExpression(binary) => {
                let target = match binary.operator()?.text_trimmed() {
                    "<-" | "=" => binary.left()?,
                    "->" => binary.right()?,
                    _ => continue,
                };
                if let Some(key) = name(&target)? {
                    names.insert(key);
                }
            }
            Expr::RBreakExpression(_) | Expr::RNextExpression(_) => return Ok(BTreeSet::new()),
            Expr::RCall(call)
                if calls::callee(&call.function()?)?.is_some_and(|(pkg, f)| {
                    matches!(
                        (pkg.as_str(), f.as_str()),
                        ("" | "base", "return" | "stop")
                            | ("" | "rlang", "abort")
                            | ("" | "cli", "cli_abort")
                    )
                }) =>
            {
                return Ok(BTreeSet::new());
            }
            _ => {}
        }
    }
    Ok(names)
}

impl Walker<'_> {
    pub(super) fn previous_writes(
        &mut self,
        branch: &RIfStatement,
        at: Position,
    ) -> SyntaxResult<Option<usize>> {
        let Some(stmt) = binding_parent(branch.syntax())
            .and_then(RExpressionStatement::cast)
            .and_then(|s| s.syntax().prev_sibling())
            .and_then(RExpressionStatement::cast)
        else {
            return Ok(None);
        };
        let Expr::RIfStatement(previous) = calls::unparenthesized(stmt.expression()?)? else {
            return Ok(None);
        };
        let mut names = branch_writes(previous.consequence()?)?;
        if let Some(clause) = previous.else_clause() {
            names.extend(branch_writes(clause.alternative()?)?);
        }
        if names.is_empty() {
            return Ok(None);
        }
        let previous = self
            .lines
            .position(previous.syntax().text_trimmed_range().start().into());
        self.tests.push(Test {
            at,
            previous,
            names,
        });
        Ok(Some(self.tests.len() - 1))
    }

    // Reuse the normal walk so quotes and deferred callbacks keep their
    // usual boundaries. A repeated read needs only one link per test.
    pub(super) fn test_read(
        &mut self,
        ctx: Context,
        index: usize,
        value: &Expr,
    ) -> SyntaxResult<()> {
        let test = &mut self.tests[index];
        if test.names.is_empty()
            || !bindings::local_name(value.syntax())
            || bindings::assigned(value.syntax())?
        {
            return Ok(());
        }
        let Some(key) = name(value)? else {
            return Ok(());
        };
        if test.names.remove(&key) {
            let (at, previous) = (test.at, test.previous);
            self.observe(ctx, "dependent test", at, Some(key), Some(previous));
        }
        Ok(())
    }
}
