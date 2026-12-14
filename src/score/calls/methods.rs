//! Method identities come from the registration syntax. No class lookup.
use air_r_syntax::{RArgument, RCall};
use biome_rowan::{AstNode, Direction};

use super::{Expr, argument_name, arguments, callee, parameter};

// Preserve literals and drop formatting trivia in multi-line S7 dispatch lists
// and S4 signatures. Whitespace edits must not change the method's identity.
pub(super) fn compact(expr: &Expr) -> String {
    let mut label = String::new();
    for token in expr.syntax().descendants_tokens(Direction::Next) {
        match token.text_trimmed() {
            "," => label.push_str(", "),
            "=" => label.push_str(" = "),
            other => label.push_str(other),
        }
    }
    label.replace(['\n', '\r'], " ")
}

pub(in crate::score) fn binding_name(target: &Expr) -> String {
    if let Expr::RCall(call) = target
        && let Ok(fun) = call.function()
        && let Ok(Some((pkg, name))) = callee(&fun)
        && name == "method"
        && matches!(pkg.as_str(), "" | "S7")
    {
        return compact(target);
    }
    target.syntax().text_trimmed().to_string()
}

pub(in crate::score) fn registered_method(arg: &RArgument) -> Option<String> {
    let call = arg.syntax().ancestors().find_map(RCall::cast)?;
    let (pkg, name) = callee(&call.function().ok()?).ok()??;
    if name == "new_property" && matches!(pkg.as_str(), "" | "S7") {
        let role = argument_name(arg).ok()??;
        if matches!(role.as_str(), "getter" | "setter" | "validator" | "default") {
            let property = call.syntax().parent().and_then(RArgument::cast)?;
            let label = argument_name(&property).ok()??;
            return Some(format!("{label} {role}"));
        }
    }
    let formals: &[&str] = match (pkg.as_str(), name.as_str()) {
        ("" | "base", "registerS3method") => &["genname", "class", "method"],
        ("" | "methods", "setMethod" | "setReplaceMethod") => &["f", "signature", "definition"],
        ("" | "methods", "setGeneric") => &["name", "def"],
        ("" | "methods", "setValidity") => &["Class", "method"],
        ("" | "S7", "new_generic") => &["name", "dispatch_args", "fun"],
        ("" | "S7", "new_class") => &[
            "name",
            "parent",
            "package",
            "properties",
            "abstract",
            "constructor",
            "validator",
        ],
        _ => return None,
    };
    let args = arguments(&call, None).ok()?;
    let value = |i| args.get(parameter(&args, formals, i)?)?.value.as_ref();
    let method = arg.value()?;
    let is_body = |i| value(i).is_some_and(|x| x.syntax() == method.syntax());
    let generic = compact(value(0)?);
    if name == "new_class" {
        return (5..=6)
            .find(|&i| is_body(i))
            .map(|i| format!("{generic} {}", formals[i]));
    }
    if !is_body(formals.len() - 1) {
        return None;
    }
    let mut label = format!("{name}({generic}");
    if formals.len() == 3
        && let Some(signature) = value(1)
    {
        label.push_str(", ");
        label.push_str(&compact(signature));
    }
    label.push(')');
    Some(label)
}
