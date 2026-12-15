//! Only special-case known argument positions. A model formula is data.
use air_r_syntax::{RBinaryExpression, RCall};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Pipe, Walker, arguments, callee, methods, parameter};

type Formals = &'static [&'static str];

pub(super) enum Callback {
    Block(Formals),
    Formula(Formals),
    NamedFormulas(Formals),
}

pub(super) fn mapping(package: &str, name: &str) -> Option<Callback> {
    use Callback::{Block, Formula, NamedFormulas};

    // List formals up to and including the deferred argument.
    Some(match (package, name) {
        ("" | "testthat", "test_that") => Block(&["desc", "code"]),
        ("" | "shiny", "observe" | "reactive") => Block(&["x"]),
        ("" | "shiny", "observeEvent") => Block(&["eventExpr", "handlerExpr"]),
        ("" | "shiny", "eventReactive") => Block(&["eventExpr", "valueExpr"]),
        (
            "" | "shiny",
            "renderUI" | "renderText" | "renderPrint" | "renderTable" | "renderPlot"
            | "renderCachedPlot" | "renderImage",
        )
        | ("" | "shiny" | "DT", "renderDataTable")
        | ("" | "DT", "renderDT")
        | ("" | "plotly", "renderPlotly")
        | ("" | "leaflet", "renderLeaflet") => Block(&["expr"]),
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
    let assignment = call.syntax().parent().and_then(RBinaryExpression::cast)?;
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

fn block_name(call: &RCall, name: &str, args: &[Argument]) -> String {
    if name == "test_that"
        && let Some(i) = parameter(args, &["desc"], 0)
        && let Some(Expr::AnyRValue(value)) = &args[i].value
        && let Some(desc) = value.as_r_string_value()
    {
        // Only a literal is a stable description. Never evaluate generated names.
        let text = desc
            .syntax()
            .text_trimmed()
            .to_string()
            .replace(char::is_control, " ");
        return format!("test_that({text})");
    }
    if name.starts_with("render")
        && let Some(target) = output_target(call)
    {
        return format!("{target} <{name}>");
    }
    format!("<{name}>")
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
        let args = arguments(&call, pipe)?;
        let (formals, label) = match callback {
            Callback::Block(f) => (f, Some(block_name(&call, name, &args))),
            Callback::Formula(f) => (f, None),
            Callback::NamedFormulas(names) => {
                for arg in args {
                    let Some(value) = arg.value else { continue };
                    if arg.name.as_deref().is_some_and(|n| names.contains(&n)) {
                        self.formula(value, ctx)?;
                    } else {
                        self.push(value, ctx);
                    }
                }
                return Ok(());
            }
        };
        let slot = parameter(&args, formals, formals.len() - 1);
        // The predicate, transformation and named fallback can each be functions.
        let conditional = matches!(formals, [".x", ".p", ".f"]);
        let predicate = conditional.then(|| parameter(&args, formals, 1)).flatten();
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else {
                continue;
            };
            let fallback = conditional && arg.name.as_deref() == Some(".else");
            if Some(i) != slot && Some(i) != predicate && !fallback {
                self.push(value, ctx);
            } else if let Some(label) = &label {
                let child = self.begin_region(call.syntax(), label.clone(), ctx);
                self.push(value, child);
            } else if formals.last() == Some(&".fns")
                && let Expr::RCall(list) = &value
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
        if let Expr::RUnaryExpression(formula) = &value
            && formula.operator()?.text_trimmed() == "~"
        {
            let label =
                crate::score::binding(formula.syntax()).unwrap_or_else(|| "<anonymous>".into());
            let child = self.begin_region(formula.syntax(), label, ctx);
            self.push(formula.argument()?, child);
        } else {
            self.push(value, ctx);
        }
        Ok(())
    }
}
