//! All point-bearing rules. A fixed price for an else branch still
//! leaves the branch as an enclosing level for decisions in its body.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
