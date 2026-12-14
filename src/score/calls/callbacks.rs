//! Only special-case known argument positions. A model formula is data.
use air_r_syntax::{RBinaryExpression, RCall};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Argument, Context, Expr, Pipe, Walker, arguments, methods, parameter};

pub(super) struct Callback {
    formals: &'static [&'static str],
    formula: bool,
}

pub(super) fn mapping(package: &str, name: &str) -> Option<Callback> {
    // Only the expression slot is deferred. Widget options belong to the caller.
    let block: &'static [&str] = match (package, name) {
        ("" | "testthat", "test_that") => &["desc", "code"],
        ("" | "shiny", "observe" | "reactive") => &["x"],
        ("" | "shiny", "observeEvent") => &["eventExpr", "handlerExpr"],
        ("" | "shiny", "eventReactive") => &["eventExpr", "valueExpr"],
        (
            "" | "shiny",
            "renderUI" | "renderText" | "renderPrint" | "renderTable" | "renderPlot"
            | "renderCachedPlot" | "renderImage",
        )
        | ("" | "shiny" | "DT", "renderDataTable")
        | ("" | "DT", "renderDT")
        | ("" | "plotly", "renderPlotly")
        | ("" | "leaflet", "renderLeaflet") => &["expr"],
        _ => &[],
    };
    if !block.is_empty() {
        return Some(Callback {
            formals: block,
            formula: false,
        });
    }
    let formals: &'static [&str] = match (package, name) {
        (
            "" | "purrr",
            "map" | "map_lgl" | "map_int" | "map_dbl" | "map_chr" | "map_vec" | "map_dfr"
            | "map_dfc" | "walk" | "imap" | "imap_lgl" | "imap_int" | "imap_dbl" | "imap_chr"
            | "imap_vec" | "iwalk",
        ) => &[".x", ".f"],
        (
            "" | "purrr",
            "map2" | "map2_lgl" | "map2_int" | "map2_dbl" | "map2_chr" | "map2_vec" | "walk2",
        ) => &[".x", ".y", ".f"],
        (
            "" | "purrr",
            "pmap" | "pmap_lgl" | "pmap_int" | "pmap_dbl" | "pmap_chr" | "pmap_vec" | "pwalk",
        ) => &[".l", ".f"],
        _ => return None,
    };
    Some(Callback {
        formals,
        formula: true,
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
            .replace(['\n', '\r'], " ");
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
        let slot = parameter(&args, callback.formals, callback.formals.len() - 1);
        let label = (!callback.formula).then(|| block_name(&call, name, &args));
        for (i, arg) in args.into_iter().enumerate() {
            let Some(value) = arg.value else { continue };
            if Some(i) != slot {
                self.push(value, ctx);
            } else if let Some(label) = &label {
                // Use the call as the anchor. All event and option expressions
                // stay in the surrounding region, only the deferred body resets.
                let child = self.begin_region(call.syntax(), label.clone(), ctx);
                self.push(value, child);
            } else if let Expr::RUnaryExpression(formula) = &value
                && formula.operator()?.text_trimmed() == "~"
            {
                let child = self.begin_region(formula.syntax(), "<anonymous>".into(), ctx);
                self.push(formula.argument()?, child);
            } else {
                self.push(value, ctx);
            }
        }
        Ok(())
    }
}
