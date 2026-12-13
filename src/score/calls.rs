mod callbacks;
mod methods;
pub(super) use methods::{binding_name, registered_method};

// Control flow expressed through calls in R. Only special-case known
// direct spellings. Do not evaluate the callee or load a package.
use air_r_syntax::{RCall, RFunctionDefinition};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Context, Expr, RArgument, RBinaryExpression, Walker};

type Pipe = (Expr, &'static str);

struct Argument {
    name: Option<String>,
    value: Option<Expr>,
}

impl Walker<'_> {
    pub(super) fn call(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
    ) -> SyntaxResult<()> {
        let function = call.function()?;
        let Some((package, name)) = callee(&function)? else {
            if let Some((lhs, _)) = pipe {
                self.push(lhs, ctx);
            }
            // A computed callee can itself contain a function or decision.
            self.work.extend(call.syntax().children().map(|n| (n, ctx)));
            return Ok(());
        };
        let Some(token) = function.syntax().first_token() else {
            return Ok(());
        };
        let bare = package.is_empty();
        let same_name = self.regions[ctx.region].name.trim_matches('`') == name;
        let callback = callbacks::mapping(&package, &name);
        let special = callback.is_some()
            || matches!(
                name.as_str(),
                "quote"
                    | "expression"
                    | "alist"
                    | "substitute"
                    | "ifelse"
                    | "fifelse"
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
            self.add(ctx, token, "recursion", 1);
        } else if let Some(callback) = callback
            && !shadowed
        {
            return self.callback(call, ctx, pipe, &name, callback);
        } else {
            match name.as_str() {
                "quote" | "expression" | "alist" if base => return Ok(()),
                "substitute" if base => return self.substitute(call, ctx, pipe),
                "ifelse" if base => return self.conditional(call, ctx, pipe, "ifelse", "test"),
                "fifelse" if (bare && !shadowed) || package == "data.table" => {
                    return self.conditional(call, ctx, pipe, "fifelse", "test");
                }
                "if_else" if dplyr => {
                    return self.conditional(call, ctx, pipe, "if_else", "condition");
                }
                "switch" if base => return self.conditional(call, ctx, pipe, "switch", "EXPR"),
                _ => {}
            }
        }
        if let Some((lhs, _)) = pipe {
            self.push(lhs, ctx);
        }
        if name == "tryCatch" && base && !recursive {
            return self.handlers(call, ctx);
        }
        self.work.push((call.arguments()?.into_syntax(), ctx));
        Ok(())
    }

    fn conditional(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        kind: &'static str,
        selector: &str,
    ) -> SyntaxResult<()> {
        if let Some(token) = call.syntax().first_token() {
            self.add(ctx, token, kind, ctx.depth + 1);
        }
        let args = arguments(&call, pipe)?;
        let test = parameter(&args, &[selector], 0);
        for (i, arg) in args.into_iter().enumerate() {
            if let Some(value) = arg.value {
                let metadata =
                    kind == "if_else" && matches!(arg.name.as_deref(), Some("ptype" | "size"));
                self.push(
                    value,
                    if Some(i) == test || metadata {
                        ctx
                    } else {
                        ctx.nested(kind)
                    },
                );
            }
        }
        Ok(())
    }

    // Only the expression is captured. substitute() can still evaluate env.
    fn substitute(&mut self, call: RCall, ctx: Context, pipe: Option<Pipe>) -> SyntaxResult<()> {
        let args = arguments(&call, pipe)?;
        let quoted = parameter(&args, &["expr"], 0);
        for (i, arg) in args.into_iter().enumerate() {
            if Some(i) != quoted
                && let Some(value) = arg.value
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
                self.add(ctx, token, "handler", ctx.depth + 1);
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

// Represent the implicit input as an argument before matching named formals.
// A direct placeholder takes its place. Nested magrittr dots still imply
// a first argument. Visit the left side only once even for repeated dots.
fn arguments(call: &RCall, mut pipe: Option<Pipe>) -> SyntaxResult<Vec<Argument>> {
    let mut args = Vec::new();
    for arg in call.arguments()?.items().iter() {
        let arg = arg?;
        let mut value = arg.value();
        if let Some((_, marker)) = &pipe
            && value
                .as_ref()
                .is_some_and(|v| v.syntax().text_trimmed() == *marker)
        {
            value = pipe.take().map(|(lhs, _)| lhs);
        }
        args.push(Argument {
            name: argument_name(&arg)?,
            value,
        });
    }
    if let Some((lhs, _)) = pipe {
        args.insert(
            0,
            Argument {
                name: None,
                value: Some(lhs),
            },
        );
    }
    Ok(args)
}

// Match exact names before assigning the remaining positional arguments.
fn parameter(args: &[Argument], formals: &[&str], target: usize) -> Option<usize> {
    let named = |name: &str| args.iter().position(|a| a.name.as_deref() == Some(name));
    named(formals[target]).or_else(|| {
        let skip = formals[..target]
            .iter()
            .filter(|n| named(n).is_none())
            .count();
        args.iter()
            .enumerate()
            .filter(|(_, a)| a.name.is_none())
            .nth(skip)
            .map(|(i, _)| i)
    })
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

// Reuse argument matching when Git needs a stable event identity.
pub(crate) fn event_input(call: &RCall) -> Option<Expr> {
    let (_, name) = callee(&call.function().ok()?).ok()??;
    if !matches!(name.as_str(), "observeEvent" | "eventReactive") {
        return None;
    }
    let pipe = call
        .syntax()
        .parent()
        .and_then(RBinaryExpression::cast)
        .and_then(|b| {
            if b.right().ok()?.syntax() != call.syntax() {
                return None;
            }
            let marker = match b.operator().ok()?.text_trimmed() {
                "|>" => "_",
                "%>%" => ".",
                _ => return None,
            };
            Some((b.left().ok()?, marker))
        });
    let args = arguments(call, pipe).ok()?;
    args[parameter(&args, &["eventExpr"], 0)?].value.clone()
}
