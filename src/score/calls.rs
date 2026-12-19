mod callbacks;
mod data;
mod masks;
mod methods;
mod quotation;
mod tables;
mod transformations;
pub(super) use methods::{argument_binding, method_assignment, registered_method};
pub(super) use transformations::Transformations;

// Control flow expressed through calls in R. Only special-case known
// direct spellings. Do not evaluate the callee or load a package.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Context, Expr, RArgument, RBinaryExpression, Rule, Walker};

type Pipe = (Expr, &'static str);

struct Argument {
    name: Option<String>,
    value: Option<Expr>,
    // Implicit pipe inputs have no argument node in the call.
    source: Option<RArgument>,
}

enum Role {
    Callback(callbacks::Callback),
    Quotation(quotation::Mode),
    Conditional(Rule, &'static [&'static str]),
    Mask(masks::Mask),
    Transform(transformations::Transform),
    Table(Rule),
    Handlers(Handler),
    BindEvent,
}

enum Handler {
    TryCatch,
    TryFetch,
    Calling,
}

pub(super) fn known(name: &str) -> bool {
    matches!(
        name,
        "Recall"
            | "return"
            | "invisible"
            | "identity"
            | "reactiveVal"
            | "reactiveValues"
            | "bindCache"
            | "isolate"
            | "req"
            | "validate"
            | "need"
            | "on.exit"
            | "rowwise"
            | "sum"
            | "mean"
            | "n"
    ) || classify("", name).is_some()
}

fn classify(package: &str, name: &str) -> Option<Role> {
    use Role::*;
    match (package, name) {
        // Only formals before ... participate in R's partial matching.
        ("" | "base", "ifelse") => Some(Conditional(Rule::Ifelse, &["test", "yes", "no"])),
        ("" | "base", "switch") => Some(Conditional(Rule::Switch, &[])),
        ("" | "data.table", "fifelse") => {
            Some(Conditional(Rule::Fifelse, &["test", "yes", "no", "na"]))
        }
        ("" | "dplyr", "if_else") => Some(Conditional(
            Rule::IfElse,
            &["condition", "true", "false", "missing"],
        )),
        ("" | "dplyr", "filter" | "filter_out") => Some(Mask(masks::Mask::Filter)),
        ("" | "dplyr", "when_all") => Some(Mask(masks::Mask::All)),
        ("" | "dplyr", "when_any") => Some(Mask(masks::Mask::Any)),
        ("" | "dplyr", "case_when") => Some(Table(Rule::CaseWhen)),
        ("" | "dplyr", "replace_when") => Some(Table(Rule::ReplaceWhen)),
        ("" | "data.table", "fcase") => Some(Table(Rule::Fcase)),
        ("" | "base", "tryCatch") => Some(Handlers(Handler::TryCatch)),
        ("" | "rlang", "try_fetch") => Some(Handlers(Handler::TryFetch)),
        ("" | "base", "withCallingHandlers") => Some(Handlers(Handler::Calling)),
        ("" | "shiny", "bindEvent") => Some(BindEvent),
        _ => transformations::classify(package, name)
            .map(Transform)
            .or_else(|| callbacks::mapping(package, name).map(Callback))
            .or_else(|| quotation::classify(package, name).map(Quotation)),
    }
}

impl Walker<'_> {
    pub(super) fn returned_value(&self, node: &super::Node, ctx: Context) -> bool {
        let Some(arg) = super::binding_parent(node).and_then(RArgument::cast) else {
            return false;
        };
        let Some(call) = arg.syntax().ancestors().find_map(RCall::cast) else {
            return false;
        };
        let Some((pkg, name)) = call.function().ok().and_then(|v| callee(&v).ok().flatten()) else {
            return false;
        };
        matches!(name.as_str(), "return" | "identity" | "invisible")
            && (pkg == "base"
                || (pkg.is_empty() && self.lookup(ctx, &name) == super::bindings::Origin::Unknown))
    }

    pub(super) fn call(
        &mut self,
        call: RCall,
        incoming: Context,
        pipe: Option<Pipe>,
    ) -> SyntaxResult<()> {
        let ctx = incoming.child();
        let function = unparenthesized(call.function()?)?;
        let Some((package, name)) = callee(&function)? else {
            if let Some((lhs, _)) = pipe {
                self.push(lhs, ctx);
            }
            // A computed callee can itself contain a function or decision.
            self.work.extend(call.syntax().children().map(|n| (n, ctx)));
            return Ok(());
        };
        let Some(token) = function.syntax().last_token() else {
            return Ok(());
        };
        let bare = package.is_empty();
        if bare
            && matches!(name.as_str(), "." | "..")
            && self.unquoted.contains(&call.syntax().text_trimmed_range())
        {
            return Ok(());
        }
        let same_name = self.regions[ctx.region].name.trim_matches(['`', '\'', '"']) == name;
        let role = classify(&package, &name);
        let recall = ctx.explicit_function && name == "Recall" && (bare || package == "base");
        // Walking up from every verb to its function is quadratic in the
        // number of steps of a long pipe.
        use super::bindings::Origin;
        let mut origin = if bare && (same_name || recall || role.is_some() || ctx.scope.is_some()) {
            self.lookup(ctx, &name)
        } else {
            Origin::Unknown
        };
        // A reactiveValues container isn't a function. R skips it when
        // looking up a callee of the same name.
        if matches!(origin, Origin::Fields(_)) {
            origin = Origin::Unknown;
        }
        if origin == Origin::Unknown
            && matches!(package.as_str(), "" | "shiny")
            && name == "isolate"
        {
            let isolated = Context {
                isolated: true,
                ..ctx
            };
            for value in arguments(&call, pipe)?.into_iter().filter_map(|a| a.value) {
                self.push(value, isolated);
            }
            return Ok(());
        }
        if let Origin::Reactive(binding) = origin {
            let write = pipe.is_some() || call.arguments()?.items().iter().next().is_some();
            let at = self
                .lines
                .position(token.text_trimmed_range().start().into());
            self.reactive_access(ctx, binding, name.clone(), at, write);
        } else if origin == Origin::Unknown
            && matches!(package.as_str(), "" | "shiny")
            && name.starts_with("update")
            && name.ends_with("Input")
        {
            let args = arguments(&call, pipe.clone())?;
            if let Some(i) = parameter(&args, &["session", "inputId"], 1)
                && let Some(Expr::AnyRValue(value)) = &args[i].value
                && let Some(id) = value.as_r_string_value()
            {
                let name = id.syntax().text_trimmed().to_string();
                let at = self
                    .lines
                    .position(token.text_trimmed_range().start().into());
                self.observe(
                    ctx,
                    "input update",
                    at,
                    Some(name.trim_matches(['\'', '"']).into()),
                    None,
                );
            }
        }
        if origin == Origin::Unknown {
            let category = match (package.as_str(), name.as_str()) {
                ("" | "dplyr", "group_by" | "ungroup" | "rowwise") => Some("grouping"),
                ("" | "shiny", "req" | "validate" | "need") => Some("validation"),
                ("" | "base", "on.exit") => Some("cleanup"),
                ("" | "base", "return") => Some("return"),
                _ if matches!(
                    &role,
                    Some(Role::Transform(transformations::Transform::Join))
                ) =>
                {
                    Some("join")
                }
                _ => None,
            };
            if let Some(kind) = category {
                let at = self
                    .lines
                    .position(token.text_trimmed_range().start().into());
                if name == "rowwise" {
                    self.transformations.group(&call, ctx.region, at);
                }
                self.observe(ctx, kind, at, Some(name.clone()), None);
            }
        }
        if origin == Origin::Function(ctx.region) || (recall && origin == Origin::Unknown) {
            self.add(ctx, token, Rule::Recursion);
        } else if let Some(role) = role.filter(|_| origin == Origin::Unknown) {
            return match role {
                Role::Quotation(mode) => self.quotation(call, ctx, pipe, mode, incoming.evaluated),
                Role::Callback(callback) => {
                    let args = arguments(&call, pipe)?;
                    self.callback(call, incoming, args, &name, callback)
                }
                Role::Conditional(kind, formals) => {
                    self.conditional(call, ctx, pipe, kind, formals)
                }
                Role::Mask(mask) => self.mask(call, incoming, pipe, mask),
                Role::Transform(kind) => {
                    let args = arguments(&call, pipe)?;
                    if name == "group_by" && transformations::has_groups(&args) {
                        let at = self
                            .lines
                            .position(token.text_trimmed_range().start().into());
                        self.transformations.group(&call, ctx.region, at);
                    }
                    if let Some(key) = match name.as_str() {
                        "mutate" | "summarise" | "summarize" | "reframe" | "slice" => Some(".by"),
                        "slice_min" | "slice_max" | "slice_head" | "slice_tail"
                        | "slice_sample" => Some("by"),
                        _ => None,
                    } {
                        self.local_grouping(ctx, &args, key)?;
                    }
                    self.record_transform(&call, ctx, kind, &args);
                    // A verb such as rename_with() also accepts a formula.
                    // Record the table edge, then visit each argument once.
                    if let Some(callback) = callbacks::mapping(&package, &name) {
                        return self.callback(call, incoming, args, &name, callback);
                    }
                    for value in args.into_iter().filter_map(|a| a.value) {
                        self.push(value, ctx);
                    }
                    Ok(())
                }
                Role::Table(kind) => self.table(call, ctx, pipe, kind),
                Role::Handlers(mode) => self.handlers(call, ctx, pipe, mode),
                Role::BindEvent => {
                    self.bind_event(ctx, arguments(&call, pipe)?);
                    Ok(())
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
        rule: Rule,
        formals: &[&str],
    ) -> SyntaxResult<()> {
        let Some(token) = unparenthesized(call.function()?)?.syntax().last_token() else {
            return Ok(());
        };
        let at = self.add(ctx, token, rule);
        let args = arguments(&call, pipe)?;
        let test = selector_argument(&args, formals);
        for (i, arg) in args.into_iter().enumerate() {
            if let Some(value) = arg.value {
                let metadata =
                    rule == Rule::IfElse && matches!(arg.name.as_deref(), Some("ptype" | "size"));
                self.push(
                    value,
                    if Some(i) == test || metadata {
                        ctx
                    } else {
                        ctx.nested(rule.label(), at)
                    },
                );
            }
        }
        Ok(())
    }

    fn handlers(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        mode: Handler,
    ) -> SyntaxResult<()> {
        // A calling handler may simply observe a condition and resume.
        // Keep it distinct from handlers that supply a recovery value.
        let rule = match mode {
            Handler::Calling => Rule::CallingHandler,
            _ => Rule::Handler,
        };
        let args = arguments(&call, pipe)?;
        let expression = selector_argument(&args, &["expr"]);
        for (i, arg) in args.into_iter().enumerate() {
            if let Some(label) = arg.name
                && Some(i) != expression
                && !(label == "finally" && matches!(mode, Handler::TryCatch))
                && let Some(token) = arg.source.and_then(|arg| arg.syntax().first_token())
            {
                let at = self.add(ctx, token, rule);
                let form = if matches!(arg.value, Some(Expr::RFunctionDefinition(_))) {
                    "inline handler"
                } else if matches!(arg.value, Some(Expr::RIdentifier(_))) {
                    "handler reference"
                } else {
                    "handler expression"
                };
                self.observe(ctx, form, at, Some(label), None);
            }
            if let Some(value) = arg.value {
                self.push(value, ctx);
            }
        }
        Ok(())
    }
}

pub(super) fn unparenthesized(mut value: Expr) -> SyntaxResult<Expr> {
    while let Expr::RParenthesizedExpression(group) = value {
        value = group.body()?;
    }
    Ok(value)
}

pub(super) fn callee(expr: &Expr) -> SyntaxResult<Option<(String, String)>> {
    let (package, name) = match unparenthesized(expr.clone())? {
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
            source: Some(arg),
            value,
        });
    }
    if let Some((lhs, _)) = pipe {
        args.insert(
            0,
            Argument {
                name: None,
                value: Some(lhs),
                source: None,
            },
        );
    }
    Ok(args)
}

// Only formals before ... are eligible for partial matching. Match the selector
// before taking a positional value.
fn selector_argument(args: &[Argument], formals: &[&str]) -> Option<usize> {
    let Some((&selector, other)) = formals.split_first() else {
        // switch always selects on the first input, even with a result named EXPR.
        return Some(0);
    };
    args.iter()
        .position(|a| a.name.as_deref() == Some(selector))
        .or_else(|| {
            args.iter().position(|a| {
                a.name.as_deref().is_some_and(|name| {
                    !name.is_empty()
                        && selector.starts_with(name)
                        && !other.iter().any(|arg| arg.starts_with(name))
                })
            })
        })
        .or_else(|| args.iter().position(|a| a.name.is_none()))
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

fn pipe_input(call: &RCall) -> Option<Pipe> {
    call.syntax()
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
        })
}

// Compare the effective inputs rather than the spelling of the pipe.
pub(crate) fn site_inputs(call: &RCall) -> Vec<(Option<String>, Expr)> {
    arguments(call, pipe_input(call))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|arg| Some((arg.name, arg.value?)))
        .collect()
}

pub(crate) fn block_body(call: &RCall) -> Option<Expr> {
    let (pkg, name) = callee(&call.function().ok()?).ok()??;
    let callbacks::Callback::Block(formals, _) = callbacks::mapping(&pkg, &name)? else {
        return None;
    };
    let args = arguments(call, pipe_input(call)).ok()?;
    args[parameter(&args, formals, formals.len() - 1)?]
        .value
        .clone()
}

pub(crate) fn event_input(call: &RCall) -> Option<Expr> {
    let (_, name) = callee(&call.function().ok()?).ok()??;
    if !matches!(name.as_str(), "observeEvent" | "eventReactive") {
        return None;
    }
    let args = arguments(call, pipe_input(call)).ok()?;
    args[parameter(&args, &["eventExpr"], 0)?].value.clone()
}
