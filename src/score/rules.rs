//! All point-bearing rules. A fixed cost for an else branch still
//! leaves the branch as an enclosing level for decisions in its body.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Rule {
    If,
    ElseIf,
    Else,
    For,
    While,
    Repeat,
    Switch,
    Ifelse,
    IfElse,
    Fifelse,
    CaseWhen,
    ReplaceWhen,
    Fcase,
    Handler,
    CallingHandler,
    ShortCircuitAnd,
    ShortCircuitOr,
    VectorAnd,
    VectorOr,
    ImplicitAnd,
    ImplicitOr,
    Recursion,
}

/// Project overrides. An omitted rule costs one base point and, for
/// depth-sensitive rules, one point per enclosing level by default.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Weights {
    #[serde(skip_serializing_if = "Option::is_none")]
    nesting: Option<u16>,
    #[serde(flatten, deserialize_with = "rule_weights")]
    rules: BTreeMap<Rule, Weight>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "an integer from 0 to 65535 or a table with base and nesting in that range"
)]
enum Weight {
    Base(u16),
    Detailed { base: u16, nesting: u16 },
}

fn rule_weights<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<Rule, Weight>, D::Error> {
    let rules = BTreeMap::<Rule, Weight>::deserialize(input)?;
    for (rule, weight) in &rules {
        if matches!(weight, Weight::Detailed { .. }) && rule.spec().1 != Cost::Nested {
            return Err(serde::de::Error::custom(format!(
                "{} has a fixed cost, use an integer weight",
                rule.label()
            )));
        }
    }
    Ok(rules)
}

impl Weights {
    pub fn is_empty(&self) -> bool {
        self.nesting.is_none() && self.rules.is_empty()
    }

    /// Return the base cost and the cost of each level *above* this decision.
    /// Disabling a rule never removes its body from the structural depth.
    pub(super) fn rates(&self, rule: Rule) -> (usize, usize) {
        let weight = self.rules.get(&rule).copied().unwrap_or(Weight::Base(1));
        match weight {
            Weight::Base(0) => (0, 0),
            Weight::Base(base) if rule.spec().1 == Cost::Nested => {
                (base.into(), self.nesting.unwrap_or(1).into())
            }
            Weight::Base(base) => (base.into(), 0),
            Weight::Detailed { base, nesting } => (base.into(), nesting.into()),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cost {
    Nested,
    FixedBranch,
    Fixed,
}

impl Rule {
    pub(super) fn spec(self) -> (&'static str, Cost) {
        use Cost::*;
        match self {
            Self::If => ("if", Nested),
            Self::ElseIf => ("else if", FixedBranch),
            Self::Else => ("else", FixedBranch),
            Self::For => ("for", Nested),
            Self::While => ("while", Nested),
            Self::Repeat => ("repeat", Nested),
            Self::Switch => ("switch", Nested),
            Self::Ifelse => ("ifelse", Nested),
            Self::IfElse => ("if_else", Nested),
            Self::Fifelse => ("fifelse", Nested),
            Self::CaseWhen => ("case_when", Nested),
            Self::ReplaceWhen => ("replace_when", Nested),
            Self::Fcase => ("fcase", Nested),
            Self::Handler => ("handler", Nested),
            Self::CallingHandler => ("calling handler", Nested),
            Self::ShortCircuitAnd => ("&&", Fixed),
            Self::ShortCircuitOr => ("||", Fixed),
            Self::VectorAnd => ("&", Fixed),
            Self::VectorOr => ("|", Fixed),
            Self::ImplicitAnd => ("implicit &", Fixed),
            Self::ImplicitOr => ("implicit |", Fixed),
            Self::Recursion => ("recursion", Fixed),
        }
    }

    pub(super) fn label(self) -> &'static str {
        self.spec().0
    }
}
