//! Conservative package-local matching for pass-through calls.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use air_r_syntax::{AnyRExpression as Expr, RCall, RFunctionDefinition, RRoot, RStatementList};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList};
use serde::Serialize;

use crate::{AnalysisError, Lines, Position, Region, parse, score_file};

#[derive(Clone, Debug, Serialize)]
pub struct Site {
    pub name: String,
    pub path: PathBuf,
    pub at: Position,
}

#[derive(Debug, Serialize)]
pub struct Forwarding {
    pub rule: &'static str,
    pub arguments: usize,
    pub chain: Vec<Site>,
}

#[derive(PartialEq)]
struct Formal {
    name: String,
    default: Option<String>,
}

struct Definition {
    site: Site,
    formals: Vec<Formal>,
    forwards_to: Option<String>,
}

#[derive(Default)]
pub struct PackageIndex {
    exports_unknown: bool,
    public: BTreeSet<String>,
    // None represents a duplicate or otherwise unsuitable binding.
    definitions: BTreeMap<String, Option<Definition>>,
}

impl PackageIndex {
    /// Read literal NAMESPACE directives as syntax, including conditional exports.
    pub fn new(namespace: &str) -> Result<Self, AnalysisError> {
        let (tree, lines) = parse(namespace)?;
        let mut public = BTreeSet::new();
        for call in tree.syntax().descendants().filter_map(RCall::cast) {
            let unsupported = || AnalysisError {
                at: Some(lines.position(call.syntax().text_trimmed_range().start().into())),
                message: "forwarding analysis requires explicit, literal NAMESPACE exports".into(),
            };
            let name = call
                .function()
                .map_err(|_| unsupported())?
                .syntax()
                .text_trimmed()
                .to_string();
            match name.as_str() {
                "export" | "exportMethods" | "S3method" => {
                    let args = call.arguments().map_err(|_| unsupported())?;
                    for (i, arg) in args.items().iter().enumerate() {
                        // S3method(generic, class, optional_implementation).
                        // Conventional generic.class names are excluded below.
                        if name == "S3method" && i < 2 {
                            continue;
                        }
                        let value = arg.ok().and_then(|a| a.value()).ok_or_else(unsupported)?;
                        let text = value.syntax().text_trimmed().to_string();
                        if !(matches!(value, Expr::RIdentifier(_)) || text.starts_with(['"', '\'']))
                            || text.contains('\\')
                        {
                            return Err(unsupported());
                        }
                        public.insert(text.trim_matches(['"', '\'', '`']).into());
                    }
                }
                // A wildcard might export any wrapper. Keep scoring this
                // package, but do not assume any function is private.
                "exportPattern" => {
                    return Ok(Self {
                        exports_unknown: true,
                        ..Self::default()
                    });
                }
                _ => {}
            }
        }
        Ok(Self {
            public,
            ..Self::default()
        })
    }

    /// Score and index the same parsed file. Only direct top-level definitions
    /// participate. A second assignment makes a name ambiguous across the package.
    pub fn analyze_file(
        &mut self,
        path: &Path,
        source: &str,
    ) -> Result<Vec<Region>, AnalysisError> {
        let (tree, lines) = parse(source)?;
        let regions = score_file(&tree, &lines)?;
        self.add_definitions(path, tree, lines);
        Ok(regions)
    }

    /// Index unchanged files in a Git comparison without recomputing scores.
    pub fn index_file(&mut self, path: &Path, source: &str) -> Result<(), AnalysisError> {
        let (tree, lines) = parse(source)?;
        self.add_definitions(path, tree, lines);
        Ok(())
    }

    fn add_definitions(&mut self, path: &Path, tree: RRoot, lines: Lines<'_>) {
        if self.exports_unknown {
            return;
        }
        for statement in tree.statements().iter() {
            let Some(Expr::RBinaryExpression(binary)) = statement
                .as_r_expression_statement()
                .and_then(|s| s.expression().ok())
            else {
                continue;
            };
            let Ok(op) = binary.operator() else { continue };
            let (left, right) = match op.text_trimmed() {
                "<-" | "=" => (binary.left(), binary.right()),
                "->" => (binary.right(), binary.left()),
                _ => continue,
            };
            let Ok(Expr::RIdentifier(id)) = left else {
                continue;
            };
            let name = id.syntax().text_trimmed().to_string();
            let definition = right.ok().and_then(|value| {
                definition(&name, path, value.as_r_function_definition()?, &lines)
            });
            self.definitions
                .entry(name)
                .and_modify(|d| *d = None)
                .or_insert(definition);
        }
    }

    /// Return one finding per chain head, skipping ambiguous or cyclic paths.
    pub fn findings(&self) -> Vec<Forwarding> {
        let mut edges = BTreeMap::new();
        let mut targets = BTreeSet::new();
        for (name, def) in &self.definitions {
            let Some(def) = def else { continue };
            let Some(target) = &def.forwards_to else {
                continue;
            };
            let Some(Some(next)) = self.definitions.get(target) else {
                continue;
            };
            if self.public.contains(name) || def.formals != next.formals {
                continue;
            }
            edges.insert(name, next);
            targets.insert(target);
        }
        let mut results = Vec::new();
        for &head in edges.keys() {
            if targets.contains(head) {
                continue;
            }
            let Some(mut current) = self.definitions[head].as_ref() else {
                continue;
            };
            let mut chain = Vec::new();
            let mut seen = BTreeSet::new();
            while seen.insert(&current.site.name) {
                chain.push(current.site.clone());
                let Some(next) = edges.get(&current.site.name) else {
                    results.push(Forwarding {
                        rule: if chain.len() == 2 {
                            "redundant-forwarder"
                        } else {
                            "forwarding-chain"
                        },
                        arguments: current.formals.len(),
                        chain,
                    });
                    break;
                };
                current = next;
            }
        }
        results
    }
}

fn definition(
    name: &str,
    path: &Path,
    function: &RFunctionDefinition,
    lines: &Lines<'_>,
) -> Option<Definition> {
    // Skip possible S3 methods and non-standard bindings.
    if name.trim_start_matches('.').contains('.') || name.starts_with('`') {
        return None;
    }
    let mut formals = Vec::new();
    for parameter in function.parameters().ok()?.items().iter() {
        let parameter = parameter.ok()?;
        let name = parameter.name().ok()?.syntax().text_trimmed().to_string();
        if name.starts_with("..") || name.starts_with('`') {
            return None;
        }
        let default = match parameter.default() {
            Some(d) => Some(d.value().ok()?.syntax().text_trimmed().to_string()),
            None => None,
        };
        formals.push(Formal { name, default });
    }
    if formals.is_empty() {
        return None;
    }
    let at = lines.position(function.syntax().text_trimmed_range().start().into());
    let site = Site {
        name: name.into(),
        path: path.into(),
        at,
    };
    let forwards_to = forwarded_call(function.body().ok()?, &formals);
    Some(Definition {
        site,
        formals,
        forwards_to,
    })
}

fn only_statement(statements: RStatementList) -> Option<Expr> {
    if statements.len() != 1 {
        return None;
    }
    statements
        .first()?
        .as_r_expression_statement()?
        .expression()
        .ok()
}

fn forwarded_call(mut body: Expr, formals: &[Formal]) -> Option<String> {
    if let Expr::RBracedStatements(block) = body {
        body = only_statement(block.statements())?;
    }
    let Expr::RCall(mut call) = body else {
        return None;
    };
    if call.function().ok()?.syntax().text_trimmed() == "return" {
        let args = call.arguments().ok()?.items();
        if args.len() != 1 {
            return None;
        }
        let Expr::RCall(inner) = args.first()?.ok()?.value()? else {
            return None;
        };
        call = inner;
    }
    let Expr::RIdentifier(target) = call.function().ok()? else {
        return None;
    };
    let target = target.syntax().text_trimmed().to_string();
    let args = call.arguments().ok()?.items();
    if args.len() != formals.len() || formals.iter().any(|f| f.name == target) {
        return None;
    }
    for (arg, formal) in args.iter().zip(formals) {
        let arg = arg.ok()?;
        if let Some(label) = arg.name_clause()
            && label.name().ok()?.syntax().text_trimmed() != formal.name.as_str()
        {
            return None;
        }
        let Expr::RIdentifier(value) = arg.value()? else {
            return None;
        };
        if value.syntax().text_trimmed() != formal.name.as_str() {
            return None;
        }
    }
    Some(target)
}
