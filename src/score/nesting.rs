use super::{Context, Position, Region};
use crate::NestingGroup;
use std::collections::BTreeMap;

pub(super) struct Level {
    region: usize,
    depth: usize,
    parent: Option<Position>,
    kind: &'static str,
    at: Position,
    rate: usize,
}

impl Level {
    pub(super) fn new(ctx: Context, kind: &'static str, at: Position, rate: usize) -> Self {
        Self {
            region: ctx.region,
            depth: ctx.depth,
            parent: ctx.parent_at,
            kind,
            at,
            rate,
        }
    }
}

// Propagate descendant rates once per level, including through uncharged
// case tables and fixed-cost else branches. A pipe may reverse source order.
pub(super) fn aggregate(mut levels: Vec<Level>, regions: &mut [Region]) {
    levels.sort_unstable_by_key(|l| std::cmp::Reverse(l.depth));
    let mut totals = BTreeMap::new();
    for level in levels {
        let (points, decisions) = totals.remove(&(level.region, level.at)).unwrap_or_default();
        if let Some(parent) = level.parent {
            let total = totals.entry((level.region, parent)).or_insert((0, 0));
            total.0 += points + level.rate;
            total.1 += decisions + usize::from(level.rate > 0);
        }
        let best = &mut regions[level.region].largest_nesting_group;
        if decisions >= 2
            && best
                .as_ref()
                .is_none_or(|b| points > b.points || (points == b.points && level.at < b.at))
        {
            *best = Some(NestingGroup {
                points,
                decisions,
                kind: level.kind,
                at: level.at,
            });
        }
    }
}
