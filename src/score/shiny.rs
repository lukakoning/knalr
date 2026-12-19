//! Direct Shiny access sites, grouped by the local declaration.
use std::collections::{BTreeMap, BTreeSet};

use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use super::{Context, Expr, Walker, binding_parent, bindings};
use crate::{Position, Region, SharedState};

// Replacing part of v$x extracts the field and then writes it back.
// Only follow the receiver. An index such as v$x in a[v$x] is a read.
fn replaced_part(value: &Expr) -> SyntaxResult<bool> {
    let mut node = value.syntax().clone();
    while let Some(parent) = binding_parent(&node) {
        match Expr::cast(parent.clone()) {
            Some(Expr::RSubset(_) | Expr::RSubset2(_)) => {}
            Some(Expr::RExtractExpression(field)) if field.left()?.syntax() == &node => {}
            _ => break,
        }
        if bindings::assigned(&parent)? {
            return Ok(true);
        }
        node = parent;
    }
    Ok(false)
}

impl Walker<'_> {
    pub(super) fn reactive_access(
        &mut self,
        ctx: Context,
        binding: Position,
        name: String,
        at: Position,
        write: bool,
    ) {
        let kind = if write {
            "reactive write"
        } else if ctx.isolated {
            "isolated reactive read"
        } else if ctx.event.is_some() {
            "reactive trigger"
        } else {
            "reactive read"
        };
        self.observe(ctx, kind, at, Some(name), Some(binding));
    }

    pub(super) fn shiny_field(&mut self, ctx: Context, value: &Expr) -> SyntaxResult<()> {
        let (object, field) = match value {
            Expr::RExtractExpression(x) if x.operator()?.text_trimmed() == "$" => {
                (x.left()?, x.right()?.syntax().text_trimmed().to_string())
            }
            Expr::RSubset2(x) => {
                let args = x.arguments()?.items();
                let mut items = args.iter();
                let Some(item) = items.next() else {
                    return Ok(());
                };
                let Some(Expr::AnyRValue(key)) = item?.value() else {
                    return Ok(());
                };
                let Some(key) = key.as_r_string_value() else {
                    return Ok(());
                };
                if items.next().is_some() {
                    return Ok(());
                }
                (x.function()?, key.syntax().text_trimmed().to_string())
            }
            _ => return Ok(()),
        };
        let Expr::RIdentifier(id) = object else {
            return Ok(());
        };
        let object = id.syntax().text_trimmed().to_string();
        let object = object.trim_matches('`');
        let field = field.trim_matches(['\'', '"', '`']);
        let write = bindings::assigned(value.syntax())?;
        let start = value.syntax().text_trimmed_range().start();
        if let bindings::Origin::Fields(binding) = self.lookup(ctx, object) {
            let name = format!("{object}${field}");
            let at = self.lines.position(start.into());
            if !write && replaced_part(value)? {
                self.reactive_access(ctx, binding, name.clone(), at, true);
            }
            self.reactive_access(ctx, binding, name, at, write);
        } else if object == "input" && !write {
            let kind = if ctx.isolated {
                "isolated input read"
            } else {
                "input read"
            };
            self.observe(
                ctx,
                kind,
                self.lines.position(start.into()),
                Some(field.into()),
                ctx.event,
            );
        }
        Ok(())
    }
}

#[derive(Default)]
struct Access {
    writers: BTreeSet<Position>,
    readers: BTreeSet<Position>,
}

// Keep one record per binding, even with many repeated reads and writes.
pub(super) fn link_shared_state(regions: &mut [Region], owners: BTreeMap<Position, usize>) {
    if owners.is_empty() {
        return;
    }
    let mut groups = BTreeMap::new();
    for region in regions.iter() {
        for item in &region.observations {
            let (Some(declared), Some(name)) = (item.related_at, &item.name) else {
                continue;
            };
            let write = match item.kind {
                "reactive write" => true,
                "reactive read" | "isolated reactive read" | "reactive trigger" => false,
                _ => continue,
            };
            let access = groups
                .entry((declared, name.clone()))
                .or_insert_with(Access::default);
            if write {
                access.writers.insert(region.at);
            } else {
                access.readers.insert(region.at);
            }
        }
    }
    for ((declared_at, name), access) in groups {
        if access.writers.len() >= 2 {
            regions[owners[&declared_at]]
                .shared_state
                .push(SharedState {
                    name,
                    declared_at,
                    writers: access.writers.into_iter().collect(),
                    readers: access.readers.into_iter().collect(),
                });
        }
    }
}
