//! Only special-case known argument positions. A model formula is data.
use air_r_syntax::{RBinaryExpression, RCall};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Walker, arguments, callee, methods, parameter};
use crate::UnitKind;

type Formals = &'static [&'static str];

pub(super) enum Callback {
    Block(Formals, UnitKind),
    Formula(Formals),
    NamedFormulas(Formals),
}

pub(super) fn mapping(package: &str, name: &str) -> Option<Callback> {
    use Callback::{Block, Formula, NamedFormulas};

    // List formals up to and including the deferred argument.
    Some(match (package, name) {
        ("" | "testthat", "test_that") => Block(&["desc", "code"], UnitKind::Test),
        ("" | "testthat", "describe" | "it") => Block(&["description", "code"], UnitKind::Test),
        ("" | "shiny", "observe" | "reactive") => Block(&["x"], UnitKind::Shiny),
        ("" | "shiny", "observeEvent") => Block(&["eventExpr", "handlerExpr"], UnitKind::Shiny),
        ("" | "shiny", "eventReactive") => Block(&["eventExpr", "valueExpr"], UnitKind::Shiny),
        (
            "" | "shiny",
            "renderUI" | "renderText" | "renderPrint" | "renderTable" | "renderPlot"
            | "renderCachedPlot" | "renderImage",
        )
        | ("" | "shiny" | "DT", "renderDataTable")
        | ("" | "DT", "renderDT")
        | ("" | "plotly", "renderPlotly")
        | ("" | "leaflet", "renderLeaflet") => Block(&["expr"], UnitKind::Shiny),
        // ggplot2 layer constructors vary in argument order. Only named
        // callbacks qualify. Model and facet formulas describe the plot.
        ("" | "ggplot2", f) if f.starts_with("geom_") || f.starts_with("stat_") => {
            NamedFormulas(&["data"])
        }
        ("ggplot2", "layer") => NamedFormulas(&["data"]),
        ("" | "ggplot2", f) if f.starts_with("scale_") => {
            NamedFormulas(&["labels", "breaks", "minor_breaks", "limits"])
        }
        ("" | "dplyr", "across" | "if_any" | "if_all") => Formula(&[".cols", ".fns"]),
        ("" | "dplyr", "rename_with") => Formula(&[".data", ".fn"]),
        ("" | "tidyselect" | "dplyr", "where") => Formula(&["fn"]),
        ("" | "dplyr", "group_map" | "group_modify" | "group_walk") => Formula(&[".data", ".f"]),
        ("" | "rlang", "as_function") => Formula(&["x"]),
        ("" | "stringr", "str_replace" | "str_replace_all") => {
            Formula(&["string", "pattern", "replacement"])
        }
        ("" | "purrr", "as_mapper" | "safely" | "possibly" | "quietly") => Formula(&[".f"]),
        (
            "" | "purrr",
            "map" | "map_lgl" | "map_int" | "map_dbl" | "map_chr" | "map_vec" | "map_dfr"
            | "map_dfc" | "map_df" | "walk" | "imap" | "imap_lgl" | "imap_int" | "imap_dbl"
            | "imap_chr" | "imap_vec" | "imap_dfr" | "imap_dfc" | "iwalk" | "modify" | "imodify"
            | "reduce" | "accumulate" | "detect" | "detect_index",
        ) => Formula(&[".x", ".f"]),
        ("" | "purrr", "map_depth" | "modify_depth") => Formula(&[".x", ".depth", ".f"]),
        ("" | "purrr", "map_if" | "modify_if") => Formula(&[".x", ".p", ".f"]),
        ("" | "purrr", "map_at" | "modify_at") => Formula(&[".x", ".at", ".f"]),
        ("" | "purrr", "modify_in") => Formula(&[".x", ".where", ".f"]),
        (
            "" | "purrr",
            "keep" | "discard" | "some" | "every" | "none" | "head_while" | "tail_while",
        ) => Formula(&[".x", ".p"]),
        (
            "" | "purrr",
            "map2" | "map2_lgl" | "map2_int" | "map2_dbl" | "map2_chr" | "map2_vec" | "walk2"
            | "map2_df" | "map2_dfr" | "map2_dfc" | "modify2" | "reduce2" | "accumulate2",
        ) => Formula(&[".x", ".y", ".f"]),
        (
            "" | "purrr",
            "pmap" | "pmap_lgl" | "pmap_int" | "pmap_dbl" | "pmap_chr" | "pmap_vec" | "pwalk"
            | "pmap_df" | "pmap_dfr" | "pmap_dfc",
        ) => Formula(&[".l", ".f"]),
        _ => return None,
    })
}

// Restrict labels to simple assignments. An index computed at run time
// doesn't tell us which output this is.
fn output_target(call: &RCall) -> Option<String> {
    // bindCache() and bindEvent() decorate the same Shiny renderer.
    let mut node = call.syntax().clone();
    let assignment = loop {
        let parent = crate::score::binding_parent(&node)?;
        let wrapper = if let Some(binary) = RBinaryExpression::cast(parent.clone()) {
            if !matches!(binary.operator().ok()?.text_trimmed(), "|>" | "%>%") {
                break binary;
            }
            let Expr::RCall(wrapper) = binary.right().ok()? else {
                return None;
            };
            node = binary.into_syntax();
            wrapper
        } else {
            let arg = air_r_syntax::RArgument::cast(parent)?;
            let wrapper = arg.syntax().ancestors().find_map(RCall::cast)?;
            let args = arguments(&wrapper, None).ok()?;
            if args[parameter(&args, &["x"], 0)?].source.as_ref() != Some(&arg) {
                return None;
            }
            node = wrapper.syntax().clone();
            wrapper
        };
        let (package, name) = callee(&wrapper.function().ok()?).ok()??;
        if !matches!(package.as_str(), "" | "shiny")
            || !matches!(name.as_str(), "bindCache" | "bindEvent")
        {
            return None;
        }
    };
    let target = match assignment.operator().ok()?.text_trimmed() {
        "<-" | "<<-" | "=" => assignment.left().ok()?,
        "->" | "->>" => assignment.right().ok()?,
        _ => return None,
    };
    match &target {
        Expr::RExtractExpression(x) if x.left().ok()?.as_r_identifier().is_some() => {}
        Expr::RSubset2(x) if x.function().ok()?.as_r_identifier().is_some() => {
            let args = x.arguments().ok()?;
            let mut items = args.items().iter();
            items
                .next()?
                .ok()?
                .value()?
                .as_any_r_value()?
                .as_r_string_value()?;
            if items.next().is_some() {
                return None;
            }
        }
        _ => return None,
    }
    Some(methods::compact(&target))
}

fn block_name(call: &RCall, name: &str, formals: Formals, args: &[Argument]) -> Option<String> {
    if formals.last() == Some(&"code")
        && let Some(i) = parameter(args, formals, 0)
        && let Some(Expr::AnyRValue(value)) = &args[i].value
        && let Some(desc) = value.as_r_string_value()
    {
        // Only a literal is a stable description. Never evaluate generated names.
        let text = desc
            .syntax()
            .text_trimmed()
            .to_string()
            .replace(char::is_control, " ");
        return Some(format!("{name}({text})"));
    }
    // Generated test cases often build a description in a loop. A braced
    // body distinguishes them from calls such as describe(data, stats).
    if matches!(name, "describe" | "it")
        && !parameter(args, formals, 1)
            .is_some_and(|i| matches!(args[i].value, Some(Expr::RBracedStatements(_))))
    {
        return None;
    }
    if name.starts_with("render")
        && let Some(target) = output_target(call)
    {
        return Some(format!("{target} <{name}>"));
    }
    Some(format!("<{name}>"))
}

fn literal_flag(args: &[Argument], flag: &str) -> bool {
    args.iter().any(|a| {
        a.name.as_deref() == Some(flag)
            && a.value
                .as_ref()
                .is_some_and(|v| matches!(v, Expr::RTrueExpression(_)))
    })
}

impl Walker<'_> {
    // Follow only the decorated object, never a cache key, trigger or option.
    fn event_target(&self, mut value: Expr, ctx: Context) -> Option<crate::Position> {
        loop {
            let call = match super::unparenthesized(value).ok()? {
                Expr::RCall(call) => call,
                Expr::RBinaryExpression(pipe)
                    if matches!(pipe.operator().ok()?.text_trimmed(), "|>" | "%>%") =>
                {
                    pipe.right().ok()?.as_r_call()?.clone()
                }
                _ => return None,
            };
            let (pkg, name) = callee(&call.function().ok()?).ok()??;
            if pkg.is_empty() && self.lookup(ctx, &name) != crate::score::bindings::Origin::Unknown
            {
                return None;
            }
            if matches!(pkg.as_str(), "" | "shiny") && name == "bindCache" {
                let args = arguments(&call, super::pipe_input(&call)).ok()?;
                value = args[parameter(&args, &["x"], 0)?].value.clone()?;
                continue;
            }
            if !matches!(
                mapping(&pkg, &name),
                Some(Callback::Block(_, UnitKind::Shiny))
            ) || super::block_body(&call).is_none()
            {
                return None;
            }
            return Some(
                self.lines
                    .position(call.syntax().text_trimmed_range().start().into()),
            );
        }
    }

    pub(super) fn bind_event(&mut self, ctx: Context, args: Vec<Argument>) {
        let object = parameter(&args, &["x"], 0);
        let target = object.and_then(|i| self.event_target(args[i].value.clone()?, ctx));
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            let mut child = ctx;
            if Some(i) == object {
                child.bound_event = target;
            } else if target.is_some()
                && !matches!(
                    arg.name.as_deref(),
                    Some("ignoreNULL" | "ignoreInit" | "once" | "label")
                )
            {
                child.event = target;
            }
            self.push(value, child);
        }
    }

    pub(super) fn callback(
        &mut self,
        call: RCall,
        incoming: Context,
        mut args: Vec<Argument>,
        name: &str,
        callback: Callback,
    ) -> SyntaxResult<()> {
        let ctx = incoming.child();
        if matches!(name, "if_any" | "if_all") {
            self.column_mask(incoming, name, &args)?;
        }
        let (formals, named): (Formals, Formals) = match callback {
            Callback::Formula(f) => (f, &[]),
            Callback::NamedFormulas(names) => (&[], names),
            Callback::Block(formals, unit) => {
                let is_event = matches!(name, "observeEvent" | "eventReactive");
                let mut trigger = None;
                if let Some(i) = parameter(&args, formals, formals.len() - 1)
                    && let Some(label) = block_name(&call, name, formals, &args)
                    && let Some(body) = args[i].value.take()
                {
                    let child = self.begin_region(call.syntax(), label, unit, ctx);
                    let start = self
                        .lines
                        .position(body.syntax().text_trimmed_range().start().into());
                    let region = &mut self.regions[child.region];
                    if start < region.at {
                        region.span_start = Some(start);
                        region.lines += region.at.line - start.line;
                    }
                    let flag = match name {
                        "observeEvent" => "handler.quoted",
                        "eventReactive" => "value.quoted",
                        _ => "quoted",
                    };
                    let evaluated = unit == UnitKind::Shiny && literal_flag(&args, flag);
                    if is_event {
                        trigger = Some(region.at);
                    }
                    let isolated = is_event || ctx.bound_event == Some(region.at);
                    self.push(
                        body,
                        Context {
                            evaluated,
                            isolated,
                            ..child
                        },
                    );
                }
                let event = trigger.and_then(|_| parameter(&args, formals, 0));
                let quoted = literal_flag(&args, "event.quoted");
                for (i, arg) in args.into_iter().enumerate() {
                    if let Some(value) = arg.value {
                        self.push(
                            value,
                            Context {
                                evaluated: Some(i) == event && quoted,
                                event: if Some(i) == event { trigger } else { ctx.event },
                                ..ctx
                            },
                        );
                    }
                }
                return Ok(());
            }
        };
        let slot = formals
            .len()
            .checked_sub(1)
            .and_then(|last| parameter(&args, formals, last));
        // The predicate, transformation and named fallback can each be functions.
        let conditional = matches!(formals, [".x", ".p", ".f"]);
        let predicate = conditional.then(|| parameter(&args, formals, 1)).flatten();
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else {
                continue;
            };
            let fallback = conditional && arg.name.as_deref() == Some(".else");
            let named_callback = arg.name.as_deref().is_some_and(|n| named.contains(&n));
            if Some(i) != slot && Some(i) != predicate && !fallback && !named_callback {
                self.push(value, ctx);
            } else if formals.last() == Some(&".fns")
                && let Expr::RCall(list) = super::unparenthesized(value.clone())?
                && callee(&list.function()?)?
                    .is_some_and(|(pkg, f)| matches!(pkg.as_str(), "" | "base") && f == "list")
            {
                for item in list.arguments()?.items().iter() {
                    if let Some(item) = item?.value() {
                        self.formula(item, ctx)?;
                    }
                }
            } else {
                self.formula(value, ctx)?;
            }
        }
        Ok(())
    }

    fn formula(&mut self, value: Expr, ctx: Context) -> SyntaxResult<()> {
        let value = super::unparenthesized(value)?;
        if let Expr::RUnaryExpression(formula) = &value
            && formula.operator()?.text_trimmed() == "~"
        {
            let (label, _) = crate::score::binding(formula.syntax());
            let child = self.begin_region(formula.syntax(), label, UnitKind::Callback, ctx);
            self.push(formula.argument()?, child);
        } else if matches!(value, Expr::RFunctionDefinition(_)) {
            self.push(
                value,
                Context {
                    callback_slot: true,
                    ..ctx
                },
            );
        } else {
            self.push(value, ctx);
        }
        Ok(())
    }
}
