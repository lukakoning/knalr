//! Match independently parsed snapshots without depending on line numbers.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use air_r_syntax::{
    RArgument, RBinaryExpression, RCall, RFunctionDefinition, RSyntaxNode, RUnaryExpression,
};
use biome_rowan::{AstNode, AstSeparatedList, Direction};
use serde::Serialize;

use crate::{AnalysisError, Contribution, Region, UnitKind, Weights, parse, score_file};

#[derive(Default)]
pub struct Snapshot {
    entries: Vec<Entry>,
    advisory: Vec<Entry>,
    inventory: bool,
    pub chunks: crate::Chunks,
}

#[derive(Debug, Serialize)]
pub struct Located {
    pub path: PathBuf,
    #[serde(flatten)]
    pub region: Region,
}

struct Entry {
    item: Located,
    scope: Vec<String>,
    site: Vec<String>,
    syntax: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Added,
    Removed,
    Increased,
    Decreased,
    Moved,
    Modified,
    Unchanged,
    Ambiguous,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub kind: Kind,
    pub before: Option<Located>,
    pub after: Option<Located>,
    pub regression: bool,
    pub newly_over_unit_limit: bool,
    pub largest_new_contribution: Option<Contribution>,
}

impl Snapshot {
    /// Also compare scripts and chunks with only advisory observations.
    pub fn with_inventory() -> Self {
        Self {
            inventory: true,
            ..Self::default()
        }
    }

    /// Successfully parsed regions, without asserting correspondence.
    pub fn into_regions(self) -> impl Iterator<Item = Located> {
        self.entries
            .into_iter()
            .chain(self.advisory)
            .map(|e| e.item)
    }

    pub fn add(&mut self, path: &Path, source: &str) -> Result<(), AnalysisError> {
        self.add_with_weights(path, source, &Weights::default())
    }

    pub fn add_with_weights(
        &mut self,
        path: &Path,
        source: &str,
        weights: &Weights,
    ) -> Result<(), AnalysisError> {
        let mut file = Self {
            inventory: self.inventory,
            ..Self::default()
        };
        for unit in crate::source::units(path, source, &mut self.chunks)? {
            let code = unit.code.as_ref();
            crate::with_parser_stack(code, || file.add_unit(path, &unit, weights))?;
        }
        self.entries.extend(file.entries);
        self.advisory.extend(file.advisory);
        Ok(())
    }

    fn add_unit(
        &mut self,
        path: &Path,
        unit: &crate::source::Unit<'_>,
        weights: &Weights,
    ) -> Result<(), AnalysisError> {
        let (tree, lines) = parse(unit)?;
        let regions = score_file(
            &tree,
            &lines,
            unit.chunk.as_deref(),
            self.inventory,
            weights,
        )?;
        let definitions: BTreeMap<_, _> = tree
            .syntax()
            .descendants()
            .filter(|node| {
                RFunctionDefinition::can_cast(node.kind())
                    || RUnaryExpression::can_cast(node.kind())
                    || RCall::can_cast(node.kind())
            })
            .map(|node| {
                (
                    lines.position(node.text_trimmed_range().start().into()),
                    node,
                )
            })
            .collect();
        let mut scopes = BTreeMap::new();
        let mut sites = BTreeMap::new();
        // Traversal creates a parent before its children, even in a piped callback.
        for region in regions {
            let mut scope: Vec<String> = region
                .enclosing
                .and_then(|at| scopes.get(&at).cloned())
                .unwrap_or_default();
            let mut site: Vec<String> = region
                .enclosing
                .and_then(|at| sites.get(&at).cloned())
                .unwrap_or_default();
            if region.enclosing.is_none()
                && let Some(label) = &unit.chunk
            {
                site.push(label.clone());
            }
            let syntax = if region.is_script() {
                scope.push(region.name.clone());
                normalized(tree.syntax())
            } else {
                let node = &definitions[&region.at];
                // A named Shiny output keeps its identity when a decorator
                // moves between ordinary and piped calls.
                if region.unit == UnitKind::Shiny && !region.name.starts_with('<') {
                    scope.push(region.name.clone());
                } else {
                    scope.push(role(node, &region.name));
                }
                site.extend(call_site(node));
                sites.insert(region.at, site.clone());
                scopes.insert(region.at, scope.clone());
                // A registration's label identifies the site, but the
                // deferred expression identifies a moved or edited body.
                let body =
                    RCall::cast(node.clone()).and_then(|call| crate::score::block_body(&call));
                normalized(body.as_ref().map_or(node, |v| v.syntax()))
            };
            let entries =
                if region.is_script() && region.score == 0 && region.transformation_branches == 0 {
                    &mut self.advisory
                } else {
                    &mut self.entries
                };
            entries.push(Entry {
                item: Located {
                    path: path.into(),
                    region,
                },
                scope,
                site,
                syntax,
            });
        }
        Ok(())
    }
}

fn role(node: &RSyntaxNode, name: &str) -> String {
    if let Some(argument) = crate::score::binding_parent(node).and_then(RArgument::cast)
        && let Some(call) = argument.syntax().ancestors().find_map(RCall::cast)
        && let Ok(callee) = call.function()
    {
        return format!("{}::{name}", normalized(callee.syntax()));
    }
    name.into()
}

// Distinguish callbacks by their surroundings, never by file order. For
// instance, in a <- lapply(xs, function(x) ...), both a and xs are useful
// anchors. Ignore sibling function bodies so editing one doesn't rename another.
fn call_site(node: &RSyntaxNode) -> Vec<String> {
    let mut keys = Vec::new();
    // Do not match the body of an event handler as if it were the trigger.
    if let Some(call) = RCall::cast(node.clone())
        && let Ok(args) = call.arguments()
    {
        if let Some(event) = crate::score::event_input(&call) {
            keys.push(format!("event={}", normalized(event.syntax())));
        }
        for arg in args.items().iter().flatten() {
            if let Some(label) = arg.name_clause()
                && label
                    .name()
                    .is_ok_and(|n| n.syntax().text_trimmed() == "label")
            {
                keys.push(normalized(arg.syntax()));
            }
        }
    }
    for parent in node.ancestors().skip(1) {
        if RFunctionDefinition::can_cast(parent.kind()) {
            break;
        }
        if let Some(binary) = RBinaryExpression::cast(parent.clone())
            && let Ok(op) = binary.operator()
            && matches!(op.text_trimmed(), "<-" | "<<-" | "=")
            && let Ok(lhs) = binary.left()
        {
            keys.push(format!("bind:{}", normalized(lhs.syntax())));
            break;
        }
        if let Some(call) = RCall::cast(parent)
            && let Ok(callee) = call.function()
        {
            keys.push(format!("call:{}", normalized(callee.syntax())));
            for (slot, (name, value)) in crate::score::site_inputs(&call).into_iter().enumerate() {
                if value.as_r_identifier().is_some()
                    || value.as_any_r_value().is_some()
                    || value.as_r_extract_expression().is_some()
                {
                    let slot = name.unwrap_or_else(|| format!("#{slot}"));
                    keys.push(format!("{slot}:{}", normalized(value.syntax())));
                }
            }
        }
    }
    keys
}

// Exact, length-delimited tokens avoid treating comments or indentation as an
// edit while retaining punctuation, literals and the boundaries between tokens.
fn normalized(node: &RSyntaxNode) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for token in node.descendants_tokens(Direction::Next) {
        let text = token.text_trimmed();
        write!(result, "{}:{text}", text.len()).unwrap();
    }
    result
}

fn events(entry: &Entry) -> impl Iterator<Item = &String> {
    entry.site.iter().filter(|s| s.starts_with("event="))
}

type Slots = Vec<Option<Entry>>;

fn groups<'a, K: Ord>(slots: &'a Slots, key: &impl Fn(&'a Entry) -> K) -> BTreeMap<K, Vec<usize>> {
    let mut result = BTreeMap::<K, Vec<usize>>::new();
    for (i, entry) in slots.iter().enumerate() {
        if let Some(entry) = entry {
            result.entry(key(entry)).or_default().push(i);
        }
    }
    result
}

#[derive(Default)]
struct Matches {
    pairs: Vec<(usize, usize)>,
    uncertain_old: BTreeSet<usize>,
    uncertain_new: BTreeSet<usize>,
}

fn match_unique<'a, K: Ord>(
    old: &'a Slots,
    new: &'a Slots,
    key: impl Fn(&'a Entry) -> K,
) -> Matches {
    let mut result = Matches::default();
    let right = groups(new, &key);
    for (key, left) in groups(old, &key) {
        let Some(right) = right.get(&key) else {
            continue;
        };
        if let ([a], [b]) = (left.as_slice(), right.as_slice()) {
            result.pairs.push((*a, *b));
        } else {
            result.uncertain_old.extend(left);
            result.uncertain_new.extend(right);
        }
    }
    result
}

/// Compare all units against a single limit.
pub fn compare(base: Snapshot, head: Snapshot, limit: usize) -> Vec<Change> {
    compare_with_limits(base, head, |_| limit)
}

/// Pair stable bindings first. Only unmatched definitions can become moves.
/// This protects an unchanged original when another copy is introduced.
pub fn compare_with_limits(
    base: Snapshot,
    head: Snapshot,
    limit: impl Fn(UnitKind) -> usize,
) -> Vec<Change> {
    let mut old: Slots = base.entries.into_iter().map(Some).collect();
    let mut new: Slots = head.entries.into_iter().map(Some).collect();
    let mut changes = Vec::new();
    let mut uncertain_old = BTreeSet::new();
    let mut uncertain_new = BTreeSet::new();
    // Remove exact siblings before retrying the broader role. If only one
    // old and one new callback remain, there is now a unique match.
    let scored = (old.len(), new.len());
    let mut advisory = (base.advisory, head.advisory);
    for pass in 0..6 {
        // A zero-point chunk must never compete with a scored sibling.
        // Match remaining inventory by syntax, then by unique local role.
        if pass == 4 {
            if advisory.0.is_empty() && advisory.1.is_empty() {
                break;
            }
            old.extend(advisory.0.drain(..).map(Some));
            new.extend(advisory.1.drain(..).map(Some));
        }
        let matches = match pass {
            0 => match_unique(&old, &new, |e| (&e.item.path, &e.scope, &e.site)),
            1 | 4 => match_unique(&old, &new, |e| (&e.item.path, &e.scope, &e.syntax)),
            2 | 5 => match_unique(&old, &new, |e| (&e.item.path, &e.scope)),
            _ => match_unique(&old, &new, |e| (e.item.region.is_script(), &e.syntax)),
        };
        if matches!(pass, 2 | 3) {
            uncertain_old.extend(matches.uncertain_old);
            uncertain_new.extend(matches.uncertain_new);
        }
        for (i, j) in matches.pairs {
            if pass >= 4
                && ((i < scored.0 && j < scored.1)
                    || uncertain_old.contains(&i)
                    || uncertain_new.contains(&j))
            {
                continue;
            }
            // The broad role fallback must not turn a replacement of
            // both trigger and handler into a confident score decrease.
            let changed_event =
                pass != 0 && events(old[i].as_ref().unwrap()).ne(events(new[j].as_ref().unwrap()));
            if pass == 2 && changed_event {
                uncertain_old.insert(i);
                uncertain_new.insert(j);
                continue;
            }
            let a = old[i].take().unwrap();
            let b = new[j].take().unwrap();
            let kind = match b.item.region.score.cmp(&a.item.region.score) {
                std::cmp::Ordering::Greater => Kind::Increased,
                std::cmp::Ordering::Less => Kind::Decreased,
                _ if a.item.path != b.item.path || a.scope != b.scope => Kind::Moved,
                _ if changed_event || a.syntax != b.syntax => Kind::Modified,
                _ => Kind::Unchanged,
            };
            changes.push(change(kind, Some(a.item), Some(b.item), &limit));
        }
    }
    for (i, entry) in old.into_iter().enumerate() {
        if let Some(entry) = entry {
            let kind = if uncertain_old.contains(&i) {
                Kind::Ambiguous
            } else {
                Kind::Removed
            };
            changes.push(change(kind, Some(entry.item), None, &limit));
        }
    }
    for (i, entry) in new.into_iter().enumerate() {
        if let Some(entry) = entry {
            let kind = if uncertain_new.contains(&i) {
                Kind::Ambiguous
            } else {
                Kind::Added
            };
            changes.push(change(kind, None, Some(entry.item), &limit));
        }
    }
    changes.sort_by_key(|c| {
        let item = c.after.as_ref().or(c.before.as_ref()).unwrap();
        (item.path.clone(), item.region.at)
    });
    changes
}

fn change(
    kind: Kind,
    before: Option<Located>,
    mut after: Option<Located>,
    limit: &impl Fn(UnitKind) -> usize,
) -> Change {
    let increased = matches!(kind, Kind::Added | Kind::Increased);
    let newly_over_unit_limit = before.as_ref().zip(after.as_ref()).is_some_and(|(a, b)| {
        a.region.unit != b.region.unit
            && a.region.score <= limit(a.region.unit)
            && b.region.score > limit(b.region.unit)
    });
    let regression = newly_over_unit_limit
        || increased
            && after
                .as_ref()
                .is_some_and(|item| item.region.score > limit(item.region.unit));
    let largest_new_contribution = if increased {
        largest_extra(before.as_ref(), after.as_mut().unwrap())
    } else {
        None
    };
    Change {
        kind,
        before,
        after,
        regression,
        newly_over_unit_limit,
        largest_new_contribution,
    }
}

// Match a decision across a change in nesting only when its unclipped
// source line and position within that line identify it uniquely on both sides.
fn matched_costs(
    before: &[Contribution],
    after: &[Contribution],
) -> BTreeMap<crate::Position, usize> {
    fn unique(points: &[Contribution]) -> BTreeMap<(&str, &str, usize), Option<&Contribution>> {
        let mut lines = BTreeMap::new();
        for p in points {
            if p.excerpt.starts_with('…') || p.excerpt.ends_with('…') {
                continue;
            }
            lines
                .entry((p.kind, p.excerpt.as_str(), p.marker))
                .and_modify(|slot| *slot = None)
                .or_insert(Some(p));
        }
        lines
    }
    let old = unique(before);
    unique(after)
        .into_iter()
        .filter_map(|(key, item)| Some((item?.at, old.get(&key)?.as_ref()?.points)))
        .collect()
}

fn largest_extra(before: Option<&Located>, after: &mut Located) -> Option<Contribution> {
    let old = before.map_or(&[][..], |base| base.region.contributions.as_slice());
    let points = &mut after.region.contributions;
    let matched = matched_costs(old, points);
    let mut previous = BTreeMap::<_, usize>::new();
    for p in old {
        *previous.entry((p.kind, p.points)).or_default() += 1;
    }
    for p in points.iter_mut() {
        if let Some(&cost) = matched.get(&p.at) {
            *previous.get_mut(&(p.kind, cost)).unwrap() -= 1;
            if p.points != cost {
                p.previous_points = Some(cost);
            }
        }
    }

    // For edited or ambiguous lines, cancel equal charges by kind and cost.
    // Rank matched decisions by the increase, not their full cost.
    points
        .iter()
        .filter_map(|p| {
            let increase = if let Some(&cost) = matched.get(&p.at) {
                p.points.saturating_sub(cost)
            } else {
                let count = previous.entry((p.kind, p.points)).or_default();
                if *count > 0 {
                    *count -= 1;
                    return None;
                }
                p.points
            };
            (increase > 0).then_some((increase, p))
        })
        .min_by_key(|(delta, p)| (std::cmp::Reverse(*delta), p.previous_points.is_some(), p.at))
        .map(|(_, p)| p.clone())
}
