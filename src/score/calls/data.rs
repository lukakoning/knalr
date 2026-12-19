//! Grouping for a single operation and direct data.table updates.
use air_r_syntax::RSubset;
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Walker, argument_name, callee, parameter, unparenthesized};

fn literal(value: &Expr) -> Option<String> {
    let node = match value {
        Expr::RIdentifier(id) => id.syntax(),
        Expr::AnyRValue(key) if key.as_r_string_value().is_some() => key.syntax(),
        _ => return None,
    };
    Some(
        node.text_trimmed()
            .to_string()
            .trim_matches(['\'', '"', '`'])
            .to_owned(),
    )
}

fn keys(value: &Expr) -> SyntaxResult<Option<String>> {
    let Expr::RCall(call) = value else {
        return Ok(literal(value));
    };
    if !callee(&call.function()?)?.is_some_and(|(pkg, name)| {
        matches!(pkg.as_str(), "" | "base") && matches!(name.as_str(), "c" | "." | "list")
    }) {
        return Ok(None);
    }
    let mut keys = Vec::new();
    for arg in call.arguments()?.items().iter() {
        let Some(key) = arg?.value().as_ref().and_then(literal) else {
            return Ok(None);
        };
        keys.push(key);
    }
    Ok((!keys.is_empty()).then(|| keys.join(", ")))
}

impl Walker<'_> {
    pub(super) fn local_grouping(
        &mut self,
        ctx: Context,
        args: &[Argument],
        key: &str,
    ) -> SyntaxResult<()> {
        if let Some(value) = args
            .iter()
            .find(|a| a.name.as_deref() == Some(key))
            .and_then(|a| a.value.as_ref())
            && value.syntax().text_trimmed() != "NULL"
        {
            let at = self
                .lines
                .position(value.syntax().text_trimmed_range().start().into());
            self.observe(ctx, "local grouping", at, keys(value)?, None);
        }
        Ok(())
    }

    pub(in crate::score) fn table_context(
        &mut self,
        subset: &RSubset,
        ctx: Context,
    ) -> SyntaxResult<()> {
        let Expr::RIdentifier(table) = unparenthesized(subset.function()?)? else {
            return Ok(());
        };
        // Start at the named receiver and follow only updates that return
        // that table. A row selection or projection can create a new table.
        let name = table.syntax().text_trimmed().to_string();
        let mut current = subset.clone();
        while self.table_step(&current, ctx, &name)? {
            let Some(next) = crate::score::binding_parent(current.syntax()).and_then(RSubset::cast)
            else {
                break;
            };
            current = next;
        }
        Ok(())
    }

    fn table_step(&mut self, subset: &RSubset, ctx: Context, table: &str) -> SyntaxResult<bool> {
        let mut args = Vec::new();
        for item in subset.arguments()?.items().iter() {
            let item = item?;
            args.push(Argument {
                name: argument_name(&item)?,
                value: item.value(),
                source: Some(item),
            });
        }
        let Some(j) = parameter(&args, &["i", "j"], 1).and_then(|i| args[i].value.clone()) else {
            return Ok(false);
        };
        self.local_grouping(ctx, &args, "by")?;
        self.local_grouping(ctx, &args, "keyby")?;
        let mut columns = Vec::new();
        let token = match unparenthesized(j)? {
            Expr::RBinaryExpression(x) if x.operator()?.text_trimmed() == ":=" => {
                columns.extend(literal(&x.left()?));
                x.operator()?
            }
            Expr::RCall(call)
                if callee(&call.function()?)?.is_some_and(|(pkg, name)| {
                    matches!(pkg.as_str(), "" | "data.table") && name == ":="
                }) =>
            {
                for arg in call.arguments()?.items().iter() {
                    columns.extend(argument_name(&arg?)?);
                }
                let Some(token) = call.function()?.syntax().last_token() else {
                    return Ok(false);
                };
                token
            }
            _ => return Ok(false),
        };
        let name = if columns.is_empty() {
            table.to_owned()
        } else {
            format!("{table}[{}]", columns.join(", "))
        };
        let at = self
            .lines
            .position(token.text_trimmed_range().start().into());
        self.observe(ctx, "in-place update", at, Some(name), None);
        Ok(true)
    }
}
