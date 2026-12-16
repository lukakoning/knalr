//! Match independently parsed snapshots without depending on line numbers.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use air_r_syntax::{
    RArgument, RBinaryExpression, RCall, RFunctionDefinition, RSyntaxNode, RUnaryExpression,
};
use biome_rowan::{AstNode, AstSeparatedList, Direction};
use serde::Serialize;

use crate::{AnalysisError, Contribution, Region, parse, score_file};

#[derive(Default)]
pub struct Snapshot {
    entries: Vec<Entry>,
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
    pub largest_new_contribution: Option<Contribution>,
}

impl Snapshot {
    pub fn add(&mut self, path: &Path, source: &str) -> Result<(), AnalysisError> {
        let mut file = Self::default();
        for unit in crate::source::units(path, source)? {
            file.add_unit(path, unit)?;
        }
        self.entries.extend(file.entries);
        Ok(())
    }

    fn add_unit(
        &mut self,
        path: &Path,
        unit: crate::source::Unit<'_>,
    ) -> Result<(), AnalysisError> {
        let (tree, lines) = parse(&unit)?;
        let regions = score_file(&tree, &lines, unit.chunk.as_deref())?;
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
                scope.push(role(node, &region.name));
                site.extend(call_site(node));
                sites.insert(region.at, site.clone());
                scopes.insert(region.at, scope.clone());
                normalized(node)
            };
            self.entries.push(Entry {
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
            keys.push(normalized(event.syntax()));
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
            && let (Ok(callee), Ok(args)) = (call.function(), call.arguments())
        {
            keys.push(format!("call:{}", normalized(callee.syntax())));
            for arg in args.items().iter().flatten() {
                if let Some(value) = arg.value()
                    && (value.as_r_identifier().is_some() || value.as_any_r_value().is_some())
                {
                    keys.push(normalized(arg.syntax()));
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

/// Pair stable bindings first. Only unmatched definitions can become moves.
/// This protects an unchanged original when another copy is introduced.
pub fn compare(base: Snapshot, head: Snapshot, limit: usize) -> Vec<Change> {
    let mut old: Slots = base.entries.into_iter().map(Some).collect();
    let mut new: Slots = head.entries.into_iter().map(Some).collect();
    let mut changes = Vec::new();
    let mut uncertain_old = BTreeSet::new();
    let mut uncertain_new = BTreeSet::new();
    // Remove exact siblings before retrying the broader role. If only one
    // old and one new callback remain, there is now a unique match.
    for pass in 0..4 {
        let matches = match pass {
            0 => match_unique(&old, &new, |e| (&e.item.path, &e.scope, &e.site)),
            1 => match_unique(&old, &new, |e| (&e.item.path, &e.scope, &e.syntax)),
            2 => match_unique(&old, &new, |e| (&e.item.path, &e.scope)),
            _ => match_unique(&old, &new, |e| (e.item.region.is_script(), &e.syntax)),
        };
        if pass >= 2 {
            uncertain_old.extend(matches.uncertain_old);
            uncertain_new.extend(matches.uncertain_new);
        }
        for (i, j) in matches.pairs {
            let a = old[i].take().unwrap();
            let b = new[j].take().unwrap();
            let kind = match b.item.region.score.cmp(&a.item.region.score) {
                std::cmp::Ordering::Greater => Kind::Increased,
                std::cmp::Ordering::Less => Kind::Decreased,
                _ if a.item.path != b.item.path || a.scope != b.scope => Kind::Moved,
                _ if a.syntax != b.syntax => Kind::Modified,
                _ => Kind::Unchanged,
            };
            changes.push(change(kind, Some(a.item), Some(b.item), limit));
        }
    }
    for (i, entry) in old.into_iter().enumerate() {
        if let Some(entry) = entry {
            let kind = if uncertain_old.contains(&i) {
                Kind::Ambiguous
            } else {
                Kind::Removed
            };
            changes.push(change(kind, Some(entry.item), None, limit));
        }
    }
    for (i, entry) in new.into_iter().enumerate() {
        if let Some(entry) = entry {
            let kind = if uncertain_new.contains(&i) {
                Kind::Ambiguous
            } else {
                Kind::Added
            };
            changes.push(change(kind, None, Some(entry.item), limit));
        }
    }
    changes.sort_by_key(|c| {
        let item = c.after.as_ref().or(c.before.as_ref()).unwrap();
        (item.path.clone(), item.region.at)
    });
    changes
}

fn change(kind: Kind, before: Option<Located>, after: Option<Located>, limit: usize) -> Change {
    let increased = matches!(kind, Kind::Added | Kind::Increased);
    let regression = increased && after.as_ref().is_some_and(|item| item.region.score > limit);
    let largest_new_contribution = if increased {
        largest_extra(before.as_ref(), after.as_ref().unwrap())
    } else {
        None
    };
    Change {
        kind,
        before,
        after,
        regression,
        largest_new_contribution,
    }
}

// Prefer matching unchanged lines before comparing remaining counts. Otherwise
// inserting an equally costly branch at the top points to an old one at the end.
fn largest_extra(before: Option<&Located>, after: &Located) -> Option<Contribution> {
    let mut previous = BTreeMap::<_, usize>::new();
    let mut exact = BTreeMap::<_, usize>::new();
    if let Some(base) = before {
        for p in &base.region.contributions {
            *previous.entry((p.kind, p.points)).or_default() += 1;
            *exact.entry((p.kind, p.points, &p.excerpt)).or_default() += 1;
        }
    }
    let mut remaining = Vec::new();
    for p in &after.region.contributions {
        let count = exact.entry((p.kind, p.points, &p.excerpt)).or_default();
        if *count > 0 {
            *count -= 1;
            *previous.get_mut(&(p.kind, p.points)).unwrap() -= 1;
        } else {
            remaining.push(p);
        }
    }
    remaining
        .into_iter()
        .filter(|p| {
            let count = previous.entry((p.kind, p.points)).or_default();
            if *count == 0 {
                true
            } else {
                *count -= 1;
                false
            }
        })
        .min_by_key(|p| (std::cmp::Reverse(p.points), p.at))
        .cloned()
}
