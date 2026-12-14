mod callbacks;
mod masks;
mod methods;
mod quotation;
mod tables;
pub(super) use methods::{binding_name, registered_method};

// Control flow expressed through calls in R. Only special-case known
// direct spellings. Do not evaluate the callee or load a package.
use air_r_syntax::{RCall, RFunctionDefinition};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Context, Expr, RArgument, RBinaryExpression, Token, Walker};

type Pipe = (Expr, &'static str);

struct Argument {
    name: Option<String>,
    value: Option<Expr>,
    separator: Option<Token>,
}

enum Role {
    Callback(callbacks::Callback),
    Quotation(quotation::Mode),
    Conditional(&'static str, &'static str),
    Mask(masks::Mask),
    Table(&'static str),
    Handlers(Handler),
}

enum Handler {
    TryCatch,
    TryFetch,
    Calling,
}

// Resolve a call once, before checking if a local parameter shadows it.
fn classify(package: &str, name: &str) -> Option<Role> {
    use Role::*;
    match (package, name) {
        ("" | "base", "ifelse") => Some(Conditional("ifelse", "test")),
        ("" | "base", "switch") => Some(Conditional("switch", "EXPR")),
        ("" | "data.table", "fifelse") => Some(Conditional("fifelse", "test")),
        ("" | "dplyr", "if_else") => Some(Conditional("if_else", "condition")),
        ("" | "dplyr", "filter" | "filter_out") => Some(Mask(masks::Mask::Filter)),
        ("" | "dplyr", "when_all") => Some(Mask(masks::Mask::All)),
        ("" | "dplyr", "when_any") => Some(Mask(masks::Mask::Any)),
        ("" | "dplyr", "case_when") => Some(Table("case_when")),
        ("" | "dplyr", "replace_when") => Some(Table("replace_when")),
        ("" | "data.table", "fcase") => Some(Table("fcase")),
        ("" | "base", "tryCatch") => Some(Handlers(Handler::TryCatch)),
        ("" | "rlang", "try_fetch") => Some(Handlers(Handler::TryFetch)),
        ("" | "base", "withCallingHandlers") => Some(Handlers(Handler::Calling)),
        _ => callbacks::mapping(package, name)
            .map(Callback)
            .or_else(|| quotation::classify(package, name).map(Quotation)),
    }
}

impl Walker<'_> {
    pub(super) fn call(
        &mut self,
        call: RCall,
        incoming: Context,
        pipe: Option<Pipe>,
    ) -> SyntaxResult<()> {
        let ctx = incoming.child();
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
        let role = classify(&package, &name);
        let local = (bare && (same_name || role.is_some()))
            .then(|| {
                call.syntax()
                    .ancestors()
                    .find_map(RFunctionDefinition::cast)
            })
            .flatten();
        let shadowed = local.as_ref().is_some_and(|f| has_parameter(f, &name));
        let recursive = same_name
            && !shadowed
            && local.is_some_and(|f| {
                f.syntax()
                    .parent()
                    .is_some_and(|p| RBinaryExpression::can_cast(p.kind()))
            });
        if recursive {
            self.add(ctx, token, "recursion", 1);
        } else if let Some(role) = role.filter(|_| !shadowed) {
            return match role {
                Role::Quotation(mode) => self.quotation(call, ctx, pipe, mode, incoming.evaluated),
                Role::Callback(callback) => self.callback(call, ctx, pipe, &name, callback),
                Role::Conditional(kind, selector) => {
                    self.conditional(call, ctx, pipe, kind, selector)
                }
                Role::Mask(mask) => self.mask(call, incoming, pipe, mask),
                Role::Table(kind) => self.table(call, ctx, pipe, kind),
                Role::Handlers(mode) => {
                    if let Some((lhs, _)) = pipe {
                        self.push(lhs, ctx);
                    }
                    self.handlers(call, ctx, mode)
                }
            };
        }
        if let Some((lhs, _)) = pipe {
            self.push(lhs, ctx);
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
        let Some(token) = call.function()?.syntax().last_token() else {
            return Ok(());
        };
        let at = self.add(ctx, token, kind, ctx.depth + 1);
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
                        ctx.nested(kind, at)
                    },
                );
            }
        }
        Ok(())
    }

    fn handlers(&mut self, call: RCall, ctx: Context, mode: Handler) -> SyntaxResult<()> {
        // A calling handler may simply observe a condition and resume.
        // Keep it distinct from handlers that supply a recovery value.
        let kind = match mode {
            Handler::Calling => "calling handler",
            _ => "handler",
        };
        for arg in call.arguments()?.items().iter() {
            let arg = arg?;
            if let Some(label) = argument_name(&arg)?
                && label != "expr"
                && !(label == "finally" && matches!(mode, Handler::TryCatch))
                && let Some(token) = arg.syntax().first_token()
            {
                self.add(ctx, token, kind, ctx.depth + 1);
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
            separator: arg
                .syntax()
                .first_token()
                .and_then(|token| token.prev_token())
                .filter(|token| token.text_trimmed() == ","),
            value,
        });
    }
    if let Some((lhs, _)) = pipe {
        args.insert(
            0,
            Argument {
                name: None,
                value: Some(lhs),
                separator: None,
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
