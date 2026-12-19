//! Count extra prepared table inputs independently of control flow. Only
//! calls the normal walker visits can participate, including in callbacks.
use std::collections::{BTreeMap, HashMap};

use air_r_syntax::{RCall, RExpressionStatement, RIdentifier, RSyntaxNode as Node};
use biome_rowan::AstNode;

use super::{Argument, Expr, parameter};
use crate::score::bindings::local_name;
use crate::{Lines, Observation, Position, Region};

pub(super) enum Transform {
    Rows(&'static str),
    Join,
    Bind(&'static str),
}

pub(super) fn classify(package: &str, name: &str) -> Option<Transform> {
    if !matches!(package, "" | "dplyr") {
        return None;
    }
    Some(match name {
        "left_join" | "right_join" | "inner_join" | "full_join" | "semi_join" | "anti_join"
        | "nest_join" | "cross_join" => Transform::Join,
        "bind_rows" => Transform::Bind(".id"),
        "bind_cols" => Transform::Bind(".name_repair"),
        "count" | "add_count" | "ungroup" => Transform::Rows("x"),
        "arrange" | "mutate" | "transmute" | "select" | "distinct" | "group_by" | "rename"
        | "rename_with" | "summarise" | "summarize" | "reframe" | "slice" | "slice_min"
        | "slice_max" | "slice_head" | "slice_tail" | "slice_sample" => Transform::Rows(".data"),
        // filter() and filter_out() register their inputs when scoring masks.
        _ => return None,
    })
}

// group_by(data) with no grouping expressions clears the groups.
pub(super) fn has_groups(args: &[Argument]) -> bool {
    let data = parameter(args, &[".data"], 0);
    args.iter().enumerate().any(|(i, a)| {
        Some(i) != data
            && a.value.is_some()
            && !matches!(a.name.as_deref(), Some(".add" | ".drop" | "add"))
    })
}

enum Inputs {
    Rows(Option<usize>),
    Join(Option<usize>, Option<usize>),
    Bind(Vec<usize>),
}

struct Step {
    region: usize,
    verb: usize,
    inputs: Inputs,
    preserves_groups: bool,
}

// The closing parenthesis identifies a call in both direct and piped forms.
// Every input ends before its consumer, so processing in this order also
// handles long chains without recursion.
#[derive(Default)]
pub(in crate::score) struct Transformations {
    steps: BTreeMap<usize, Step>,
    groups: HashMap<(usize, usize), Position>,
    // End of an evaluated identifier -> start of any shadowing parameter scope.
    mentions: Option<HashMap<usize, usize>>,
}

fn end(node: &Node) -> usize {
    node.text_trimmed_range().end().into()
}

fn input(expr: &Expr) -> Option<usize> {
    let mut value = expr.clone();
    while let Expr::RParenthesizedExpression(group) = value {
        value = group.body().ok()?;
    }
    match value {
        Expr::RCall(_) | Expr::RIdentifier(_) => Some(end(value.syntax())),
        Expr::RBinaryExpression(binary)
            if matches!(binary.operator().ok()?.text_trimmed(), "|>" | "%>%") =>
        {
            // Trimming the whole chain would visit its first token for every step.
            let Expr::RCall(call) = binary.right().ok()? else {
                return None;
            };
            Some(end(call.syntax()))
        }
        _ => None,
    }
}

fn assignment(stmt: RExpressionStatement) -> Option<(String, usize)> {
    let Expr::RBinaryExpression(binary) = stmt.expression().ok()? else {
        return None;
    };
    if !matches!(binary.operator().ok()?.text_trimmed(), "<-" | "=") {
        return None;
    }
    let Expr::RIdentifier(id) = binary.left().ok()? else {
        return None;
    };
    let name = id.syntax().text_trimmed().to_string();
    Some((
        name.trim_matches('`').to_owned(),
        input(&binary.right().ok()?)?,
    ))
}

impl Transformations {
    pub(in crate::score) fn new(source: &str) -> Self {
        let track = source.contains("_join")
            || source.contains("bind_rows")
            || source.contains("bind_cols");
        Self {
            mentions: track.then(HashMap::new),
            ..Default::default()
        }
    }

    pub(in crate::score) fn track_names(&self) -> bool {
        self.mentions.is_some()
    }

    pub(in crate::score) fn mention(&mut self, node: &Node, bound: usize) {
        if let Some(mentions) = &mut self.mentions
            && local_name(node)
        {
            mentions.insert(end(node), bound);
        }
    }

    pub(super) fn group(&mut self, call: &RCall, region: usize, at: Position) {
        self.groups.insert((region, end(call.syntax())), at);
    }

    pub(super) fn record(
        &mut self,
        call: &RCall,
        region: usize,
        kind: Transform,
        args: &[Argument],
    ) {
        let slot = |names: &[&str], i| {
            args[parameter(args, names, i)?]
                .value
                .as_ref()
                .and_then(input)
        };
        let inputs = match kind {
            Transform::Rows(name) => Inputs::Rows(slot(&[name], 0)),
            Transform::Join => {
                let names = ["x", "y"];
                Inputs::Join(slot(&names, 0), slot(&names, 1))
            }
            Transform::Bind(option) => Inputs::Bind(
                args.iter()
                    .filter(|a| a.name.as_deref() != Some(option))
                    .filter_map(|a| input(a.value.as_ref()?))
                    .collect(),
            ),
        };
        let Some(token) = call
            .function()
            .ok()
            .and_then(|f| super::unparenthesized(f).ok())
            .and_then(|f| f.syntax().last_token())
        else {
            return;
        };
        let verb = token.text_trimmed_range().start().into();
        let preserves_groups = matches!(
            token.text_trimmed().trim_matches('`'),
            "filter"
                | "filter_out"
                | "arrange"
                | "select"
                | "mutate"
                | "slice"
                | "slice_head"
                | "slice_tail"
                | "slice_min"
                | "slice_max"
                | "slice_sample"
        );
        self.steps.insert(
            end(call.syntax()),
            Step {
                region,
                verb,
                inputs,
                preserves_groups,
            },
        );
    }

    pub(in crate::score) fn finish(
        mut self,
        root: &Node,
        regions: &mut [Region],
        lines: &Lines<'_>,
    ) {
        // A consumer closes after its inputs. Propagate the original group
        // site through known single-table verbs, never through a join or bind.
        if !self.groups.is_empty() {
            for (&end, step) in &self.steps {
                let region = step.region;
                let link = |source| {
                    if let Some(&group) = self.groups.get(&(region, source)) {
                        regions[region].observations.push(Observation {
                            kind: "grouped input",
                            covered_condition: None,
                            at: lines.position(end - 1),
                            name: None,
                            related_at: Some(group),
                        });
                        if step.preserves_groups {
                            self.groups.insert((region, end), group);
                        }
                    }
                };
                match &step.inputs {
                    Inputs::Rows(x) => x.iter().copied().for_each(link),
                    Inputs::Join(x, y) => x.iter().chain(y).copied().for_each(link),
                    Inputs::Bind(sources) => sources.iter().copied().for_each(link),
                }
            }
        }
        if self
            .steps
            .values()
            .all(|step| matches!(step.inputs, Inputs::Rows(_)))
        {
            return;
        }
        let links = self.adjacent_bindings(root);
        let mut prepared = BTreeMap::new();
        let mut depths = HashMap::<_, (usize, usize)>::new();
        for (
            at,
            Step {
                region,
                verb,
                inputs,
                ..
            },
        ) in self.steps
        {
            let source = |pos| {
                let source = links.get(&pos).copied().unwrap_or(pos);
                depths.get(&(region, source)).copied()
            };
            let depth = |pos| source(pos).map(|(d, _)| d);
            let (branches, peak) = match inputs {
                Inputs::Rows(x) => (0, x.and_then(depth).unwrap_or(0)),
                Inputs::Join(x, y) => {
                    let main = x.and_then(depth).unwrap_or(0);
                    match y.and_then(source) {
                        Some((side, from)) => {
                            prepared.insert((region, lines.position(verb)), lines.position(from));
                            (1, main.max(side + 1))
                        }
                        None => (0, main),
                    }
                }
                Inputs::Bind(inputs) => {
                    // A bind has no preferred input. Continue the deepest
                    // branch so changing argument order cannot change depth.
                    let mut paths: Vec<_> = inputs.into_iter().filter_map(depth).collect();
                    paths.sort_unstable_by(|a, b| b.cmp(a));
                    match paths.as_slice() {
                        [] => (0, 0),
                        [main] => (0, *main),
                        [main, second, ..] => (paths.len() - 1, (*main).max(second + 1)),
                    }
                }
            };
            depths.insert((region, at), (peak, verb));
            let r = &mut regions[region];
            r.transformation_branches += branches;
            r.transformation_depth = r.transformation_depth.max(peak);
        }
        for (i, region) in regions.iter_mut().enumerate() {
            for item in &mut region.observations {
                if item.kind == "join" {
                    item.related_at = prepared.remove(&(i, item.at));
                }
            }
        }
    }

    // Follow only a simple table assignment with a single subsequent mention
    // of its name in the block, in the very next statement. Index mentions
    // once to avoid rescanning the rest of the block for every assignment.
    fn adjacent_bindings(&self, root: &Node) -> HashMap<usize, usize> {
        let Some(visited) = &self.mentions else {
            return HashMap::new();
        };
        let mut mentions = HashMap::<String, Vec<(usize, usize)>>::new();
        let mut candidates = Vec::new();
        for node in root.descendants() {
            if let Some(id) = RIdentifier::cast(node.clone()) {
                let name = id.syntax().text_trimmed().to_string();
                if let Some(uses) = mentions.get_mut(name.trim_matches('`'))
                    && let Some(bound) = visited.get(&end(&node))
                {
                    uses.push((end(&node), *bound));
                }
            } else if let Some((name, source)) =
                RExpressionStatement::cast(node.clone()).and_then(assignment)
                && self.steps.contains_key(&source)
                && let Some(next) = node.next_sibling()
                && let Some(block) = node.parent()
            {
                mentions.entry(name.clone()).or_default();
                candidates.push((name, source, end(&node), end(&next), end(&block)));
            }
        }
        let mut links = HashMap::new();
        for (name, source, start, next, stop) in candidates {
            let uses = &mentions[&name];
            let mut after = uses[uses.partition_point(|&(at, _)| at <= start)..]
                .iter()
                .take_while(|(at, _)| *at <= stop)
                .filter(|(_, bound)| *bound <= start);
            if let Some(&(first, _)) = after.next()
                && first <= next
                && after.next().is_none()
            {
                links.insert(first, source);
            }
        }
        links
    }
}
