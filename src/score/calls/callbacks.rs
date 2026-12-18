//! Only special-case known argument positions. A model formula is data.
use air_r_syntax::{RBinaryExpression, RCall};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Pipe, Walker, arguments, callee, methods, parameter};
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
        ("" | "dplyr", "group_map" | "group_modify" | "group_walk") => Formula(&[".data", ".f"]),
        ("" | "rlang", "as_function") => Formula(&["x"]),
        ("" | "purrr", "as_mapper" | "safely" | "possibly" | "quietly") => Formula(&[".f"]),
        (
            "" | "purrr",
            "map" | "map_lgl" | "map_int" | "map_dbl" | "map_chr" | "map_vec" | "map_dfr"
            | "map_dfc" | "walk" | "imap" | "imap_lgl" | "imap_int" | "imap_dbl" | "imap_chr"
            | "imap_vec" | "iwalk" | "modify" | "reduce" | "accumulate" | "detect",
        ) => Formula(&[".x", ".f"]),
        ("" | "purrr", "map_if" | "modify_if") => Formula(&[".x", ".p", ".f"]),
        ("" | "purrr", "map_at" | "modify_at") => Formula(&[".x", ".at", ".f"]),
        ("" | "purrr", "keep" | "discard" | "some" | "every") => Formula(&[".x", ".p"]),
        (
            "" | "purrr",
            "map2" | "map2_lgl" | "map2_int" | "map2_dbl" | "map2_chr" | "map2_vec" | "walk2",
        ) => Formula(&[".x", ".y", ".f"]),
        (
            "" | "purrr",
            "pmap" | "pmap_lgl" | "pmap_int" | "pmap_dbl" | "pmap_chr" | "pmap_vec" | "pwalk",
        ) => Formula(&[".l", ".f"]),
        _ => return None,
    })
}

// Restrict labels to simple assignments. An index computed at run time
// doesn't tell us which output this is.
fn output_target(call: &RCall) -> Option<String> {
    // bindCache() and bindEvent() decorate the same Shiny renderer.
    let mut assignment = call.syntax().parent().and_then(RBinaryExpression::cast)?;
    while matches!(assignment.operator().ok()?.text_trimmed(), "|>" | "%>%") {
        let Expr::RCall(wrapper) = assignment.right().ok()? else {
            return None;
        };
        let (package, name) = callee(&wrapper.function().ok()?).ok()??;
        if !matches!(package.as_str(), "" | "shiny")
            || !matches!(name.as_str(), "bindCache" | "bindEvent")
        {
            return None;
        }
        assignment = assignment
            .syntax()
            .parent()
            .and_then(RBinaryExpression::cast)?;
    }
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

impl Walker<'_> {
    pub(super) fn callback(
        &mut self,
        call: RCall,
        ctx: Context,
        pipe: Option<Pipe>,
        name: &str,
        callback: Callback,
    ) -> SyntaxResult<()> {
        let mut args = arguments(&call, pipe)?;
        let (formals, named): (Formals, Formals) = match callback {
            Callback::Formula(f) => (f, &[]),
            Callback::NamedFormulas(names) => (&[], names),
            Callback::Block(formals, unit) => {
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
                    self.push(body, child);
                }
                for value in args.into_iter().filter_map(|arg| arg.value) {
                    self.push(value, ctx);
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
