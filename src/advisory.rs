//! Select a small set of structural observations independently of scoring.
use std::collections::BTreeMap;

use serde::Serialize;

use crate::{Position, Region};

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Advisory {
    DecisionDepth {
        depth: usize,
    },
    DataDepth {
        depth: usize,
    },
    DependentTests {
        name: String,
        tests: Vec<Position>,
    },
    SharedWriters {
        name: String,
        writers: Vec<Position>,
    },
    CoveredCases {
        count: usize,
        at: Position,
        related_at: Position,
    },
}

// Each link points to the preceding if. Join only consecutive links for
// the same name, retaining the first longest chain for each name.
fn chains(region: &Region) -> BTreeMap<&str, Vec<Position>> {
    let mut active = BTreeMap::new();
    for item in &region.observations {
        if let ("dependent test", Some(name), Some(previous)) =
            (item.kind, item.name.as_deref(), item.related_at)
        {
            let mut sites = active
                .remove(&(name, previous))
                .unwrap_or_else(|| vec![previous]);
            sites.push(item.at);
            active.insert((name, item.at), sites);
        }
    }
    let mut longest: BTreeMap<&str, Vec<Position>> = BTreeMap::new();
    for ((name, _), sites) in active {
        if sites.len() >= 3 && longest.get(name).is_none_or(|old| old.len() < sites.len()) {
            longest.insert(name, sites);
        }
    }
    longest
}

fn covered(region: &Region) -> impl Iterator<Item = &crate::Observation> {
    region
        .observations
        .iter()
        .filter(|o| matches!(o.kind, "covered threshold" | "covered row"))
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
        let old_chains = before.map(chains).unwrap_or_default();
        for (name, tests) in chains(self) {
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
        if self.unit != crate::UnitKind::Test
            && count > old_count
            && let Some(item) = covered(self).next()
            && let Some(related_at) = item.related_at
        {
            notes.push(Advisory::CoveredCases {
                count,
                at: item.at,
                related_at,
            });
        }
        notes
    }
}
