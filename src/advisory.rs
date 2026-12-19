//! Select a small set of structural observations independently of scoring.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{Position, Region};

#[derive(Debug, Serialize)]
pub struct TestLink {
    pub from: Position,
    pub to: Position,
    pub names: BTreeSet<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Advisory {
    DecisionDepth {
        depth: usize,
    },
    DataDepth {
        depth: usize,
    },
    JoinAggregate {
        at: Position,
        related_at: Position,
    },
    DependentTests {
        name: String,
        tests: Vec<Position>,
    },
    DependencyChain {
        links: Vec<TestLink>,
    },
    SharedWriters {
        name: String,
        writers: Vec<Position>,
    },
    CoveredCases {
        count: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<Position>,
        #[serde(skip_serializing_if = "Option::is_none")]
        related_at: Option<Position>,
    },
}

fn dependencies(region: &Region) -> impl Iterator<Item = (Position, Position, &str)> {
    region.observations.iter().filter_map(|item| {
        if item.kind != "dependent test" {
            return None;
        }
        Some((item.related_at?, item.at, item.name.as_deref()?))
    })
}

// Keep the first longest chain for each name.
fn chains(region: &Region) -> BTreeMap<&str, Vec<Position>> {
    let mut active = BTreeMap::new();
    for (from, to, name) in dependencies(region) {
        let mut sites = active.remove(&(name, from)).unwrap_or_else(|| vec![from]);
        sites.push(to);
        active.insert((name, to), sites);
    }
    let mut longest: BTreeMap<&str, Vec<Position>> = BTreeMap::new();
    for ((name, _), sites) in active {
        if sites.len() >= 3 && longest.get(name).is_none_or(|old| old.len() < sites.len()) {
            longest.insert(name, sites);
        }
    }
    longest
}

// A test has at most one preceding statement, but can read several names
// written there. Group those reads before following the next test.
fn mixed_chain(region: &Region) -> Vec<TestLink> {
    let mut paths: BTreeMap<Position, Vec<TestLink>> = BTreeMap::new();
    for (from, to, name) in dependencies(region) {
        // Observations are in source order. A second read at the same
        // test belongs to its existing link.
        let previous = paths.remove(&from);
        let path = paths.entry(to).or_insert_with(|| {
            let mut path = previous.unwrap_or_default();
            path.push(TestLink {
                from,
                to,
                names: BTreeSet::new(),
            });
            path
        });
        path.last_mut().unwrap().names.insert(name.to_owned());
    }
    let mut longest = Vec::new();
    for path in paths.into_values() {
        // A name shared by every link already has a single-name note.
        if path.len() >= 2
            && path.len() > longest.len()
            && !path[0]
                .names
                .iter()
                .any(|n| path.iter().all(|l| l.names.contains(n)))
        {
            longest = path;
        }
    }
    longest
}

fn covered(region: &Region) -> impl Iterator<Item = (&str, &crate::Observation)> {
    region
        .observations
        .iter()
        .filter_map(|o| Some((o.covered_condition.as_deref()?, o)))
}

// Match the condition, independent of its position, result and surrounding
// whitespace. An extra duplicate cannot be distinguished from the old copy.
fn new_coverage<'a>(after: &'a Region, before: Option<&Region>) -> Option<&'a crate::Observation> {
    let mut old = BTreeMap::new();
    for (condition, _) in before.into_iter().flat_map(covered) {
        *old.entry(condition).or_insert(0usize) += 1;
    }
    let mut first_new = None;
    for (condition, row) in covered(after) {
        if let Some(remaining) = old.get_mut(condition) {
            *remaining = remaining.saturating_sub(1);
        } else {
            first_new.get_or_insert(row);
        }
    }
    // A rewritten or removed condition makes the attribution uncertain.
    if old.values().any(|&remaining| remaining > 0) {
        return None;
    }
    first_new
}

impl Region {
    /// In a comparison, ignore mere line shifts and reductions in extent.
    pub fn review_notes(&self, before: Option<&Self>) -> Vec<Advisory> {
        let mut notes = Vec::new();
        if self.max_depth >= 4 && before.is_none_or(|old| self.max_depth > old.max_depth) {
            notes.push(Advisory::DecisionDepth {
                depth: self.max_depth,
            });
        }
        if self.transformation_depth >= 2
            && before.is_none_or(|old| self.transformation_depth > old.transformation_depth)
        {
            notes.push(Advisory::DataDepth {
                depth: self.transformation_depth,
            });
        }
        if self.unit != crate::UnitKind::Test
            && let Some(item) = self
                .observations
                .iter()
                .find(|o| o.kind == "join aggregate")
            && let Some(related_at) = item.related_at
            && before.is_none_or(|old| !old.observations.iter().any(|o| o.kind == "join aggregate"))
        {
            notes.push(Advisory::JoinAggregate {
                at: item.at,
                related_at,
            });
        }
        let links = mixed_chain(self);
        let show_chain =
            !links.is_empty() && before.is_none_or(|old| links.len() > mixed_chain(old).len());
        let old_chains = before.map(chains).unwrap_or_default();
        for (name, tests) in chains(self) {
            // Avoid repeating a prefix or suffix of the mixed chain.
            if show_chain && links.binary_search_by_key(&tests[0], |l| l.from).is_ok() {
                continue;
            }
            if old_chains
                .get(name)
                .is_none_or(|old| tests.len() > old.len())
            {
                notes.push(Advisory::DependentTests {
                    name: name.into(),
                    tests,
                });
            }
        }
        if show_chain {
            notes.push(Advisory::DependencyChain { links });
        }
        for state in &self.shared_state {
            let previous =
                before.and_then(|r| r.shared_state.iter().find(|s| s.name == state.name));
            if previous.is_none_or(|old| state.writers.len() > old.writers.len()) {
                notes.push(Advisory::SharedWriters {
                    name: state.name.clone(),
                    writers: state.writers.clone(),
                });
            }
        }
        let count = covered(self).count();
        let old_count = before.map_or(0, |r| covered(r).count());
        // Tests often deliberately supply incompatible choices to check diagnostics.
        if self.unit != crate::UnitKind::Test && count > old_count {
            let item = new_coverage(self, before);
            notes.push(Advisory::CoveredCases {
                count,
                at: item.map(|o| o.at),
                related_at: item.and_then(|o| o.related_at),
            });
        }
        notes
    }
}
