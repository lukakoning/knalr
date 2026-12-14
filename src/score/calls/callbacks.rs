//! Only special-case known argument positions. A model formula is data.
use air_r_syntax::RCall;
use biome_rowan::{AstNode, SyntaxResult};

use super::{Argument, Context, Expr, Pipe, Walker, arguments, parameter};

pub(super) struct Callback {
    formals: &'static [&'static str],
    formula: bool,
}

pub(super) fn mapping(package: &str, name: &str) -> Option<Callback> {
    if matches!(package, "" | "testthat") && name == "test_that" {
        return Some(Callback {
            formals: &["desc", "code"],
            formula: false,
        });
    }
    if matches!(package, "" | "shiny") {
        let formals: &'static [&str] = match name {
            "observe" | "reactive" => &["x"],
            "observeEvent" => &["eventExpr", "handlerExpr"],
            "eventReactive" => &["eventExpr", "valueExpr"],
            "renderUI" | "renderText" | "renderPrint" | "renderTable" | "renderDataTable"
            | "renderPlot" | "renderCachedPlot" | "renderImage" => &["expr"],
            _ => &[],
        };
        if !formals.is_empty() {
            return Some(Callback {
                formals,
                formula: false,
            });
        }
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

fn block_name(name: &str, args: &[Argument]) -> String {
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
        let label = (!callback.formula).then(|| block_name(name, &args));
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
