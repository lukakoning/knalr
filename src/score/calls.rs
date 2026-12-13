//! Control flow expressed through calls in R. Only special-case known
//! direct spellings. Do not evaluate the callee or load a package.
use air_r_syntax::{RCall, RFunctionDefinition};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Context, Expr, RArgument, RBinaryExpression, Walker};

impl Walker<'_> {
    pub(super) fn call(&mut self, call: RCall, ctx: Context) -> SyntaxResult<()> {
        let function = call.function()?;
        let Some((package, name)) = callee(&function)? else {
            // A computed callee can itself contain a function or decision.
            self.work.extend(call.syntax().children().map(|n| (n, ctx)));
            return Ok(());
        };
        let Some(token) = function.syntax().first_token() else {
            return Ok(());
        };
        let bare = package.is_empty();
        let same_name = self.regions[ctx.region].name.trim_matches('`') == name;
        let special = matches!(
            name.as_str(),
            "quote"
                | "expression"
                | "alist"
                | "substitute"
                | "ifelse"
                | "if_else"
                | "switch"
                | "tryCatch"
        );
        let local = (bare && (same_name || special))
            .then(|| {
                call.syntax()
                    .ancestors()
                    .find_map(RFunctionDefinition::cast)
            })
            .flatten();
        let shadowed = local.as_ref().is_some_and(|f| has_parameter(f, &name));
        let base = (bare && !shadowed) || package == "base";
        let dplyr = (bare && !shadowed) || package == "dplyr";
        let recursive = same_name
            && !shadowed
            && local.is_some_and(|f| {
                f.syntax()
                    .parent()
                    .is_some_and(|p| RBinaryExpression::can_cast(p.kind()))
            });
        if recursive {
            self.add(ctx.region, token, "recursion", 1);
        } else {
            match name.as_str() {
                "quote" | "expression" | "alist" if base => return Ok(()),
                "substitute" if base => return self.substitute(call, ctx),
                "ifelse" if base => return self.conditional(call, ctx, "ifelse", "test"),
                "if_else" if dplyr => return self.conditional(call, ctx, "if_else", "condition"),
                "switch" if base => return self.conditional(call, ctx, "switch", "EXPR"),
                "tryCatch" if base => return self.handlers(call, ctx),
                _ => {}
            }
        }
        self.work.push((call.arguments()?.into_syntax(), ctx));
        Ok(())
    }

    fn conditional(
        &mut self,
        call: RCall,
        ctx: Context,
        kind: &'static str,
        selector: &str,
    ) -> SyntaxResult<()> {
        if let Some(token) = call.syntax().first_token() {
            self.add(ctx.region, token, kind, ctx.depth + 1);
        }
        let args = call.arguments()?.items();
        let test = selector_index(&args, selector)?;
        for (i, arg) in args.iter().enumerate() {
            let arg = arg?;
            let label = argument_name(&arg)?;
            if let Some(value) = arg.value() {
                let metadata =
                    kind == "if_else" && matches!(label.as_deref(), Some("ptype" | "size"));
                self.push(
                    value,
                    if Some(i) == test || metadata {
                        ctx
                    } else {
                        ctx.nested()
                    },
                );
            }
        }
        Ok(())
    }

    // Only the expression is captured. substitute() can still evaluate env.
    fn substitute(&mut self, call: RCall, ctx: Context) -> SyntaxResult<()> {
        let args = call.arguments()?.items();
        let quoted = selector_index(&args, "expr")?;
        for (i, arg) in args.iter().enumerate() {
            if Some(i) != quoted
                && let Some(value) = arg?.value()
            {
                self.push(value, ctx);
            }
        }
        Ok(())
    }

    fn handlers(&mut self, call: RCall, ctx: Context) -> SyntaxResult<()> {
        for arg in call.arguments()?.items().iter() {
            let arg = arg?;
            if let Some(label) = argument_name(&arg)?
                && !matches!(label.as_str(), "expr" | "finally")
                && let Some(token) = arg.syntax().first_token()
            {
                self.add(ctx.region, token, "handler", ctx.depth + 1);
            }
            if let Some(value) = arg.value() {
                self.push(value, ctx);
            }
        }
        Ok(())
    }
}

fn callee(expr: &Expr) -> SyntaxResult<Option<(String, String)>> {
    let (package, name) = match expr {
        Expr::RIdentifier(id) => (String::new(), id.syntax().text_trimmed().to_string()),
        Expr::RNamespaceExpression(ns) => (
            ns.left()?.syntax().text_trimmed().to_string(),
            ns.right()?.syntax().text_trimmed().to_string(),
        ),
        _ => return Ok(None),
    };
    Ok(Some((package, name.trim_matches('`').into())))
}

fn argument_name(arg: &RArgument) -> SyntaxResult<Option<String>> {
    arg.name_clause()
        .map(|c| {
            Ok(c.name()?
                .syntax()
                .text_trimmed()
                .to_string()
                .trim_matches(['`', '\'', '"'])
                .into())
        })
        .transpose()
}

// R matches explicit names before positional arguments.
fn selector_index(args: &air_r_syntax::RArgumentList, name: &str) -> SyntaxResult<Option<usize>> {
    let mut first_unnamed = None;
    for (i, arg) in args.iter().enumerate() {
        let label = argument_name(&arg?)?;
        if label.as_deref() == Some(name) {
            return Ok(Some(i));
        }
        if label.is_none() && first_unnamed.is_none() {
            first_unnamed = Some(i);
        }
    }
    Ok(first_unnamed)
}

fn has_parameter(function: &RFunctionDefinition, name: &str) -> bool {
    let Ok(parameters) = function.parameters() else {
        return false;
    };
    parameters.items().iter().flatten().any(|arg| {
        arg.name()
            .is_ok_and(|n| n.syntax().text_trimmed().to_string().trim_matches('`') == name)
    })
}
