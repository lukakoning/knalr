use air_r_syntax::{
    AnyRExpression as Expr, RArgument, RBinaryExpression, RElseClause, RParameter,
    RParameterDefault, RSyntaxNode as Node, RSyntaxToken as Token,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use crate::{Contribution, Lines, Position, Region};

#[derive(Clone, Copy, Default)]
struct Context {
    region: usize,
    depth: usize,
    logic: Option<usize>,
}

impl Context {
    fn nested(self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self
        }
    }
}

struct Walker<'a> {
    lines: &'a Lines<'a>,
    work: Vec<(Node, Context)>,
    regions: Vec<Region>,
    // Air's binary tree follows R precedence. Runs follow source order.
    logical_groups: Vec<(usize, Vec<Token>)>,
}

pub(super) fn regions(root: Node, lines: &Lines<'_>) -> SyntaxResult<Vec<Region>> {
    let mut walker = Walker {
        lines,
        work: vec![(root, Context::default())],
        regions: vec![Region {
            name: "<script>".into(),
            at: Position { line: 1, column: 1 },
            enclosing: None,
            score: 0,
            contributions: Vec::new(),
        }],
        logical_groups: Vec::new(),
    };
    // Use a work list so long chains of pipes don't consume the Rust call stack.
    while let Some((node, context)) = walker.work.pop() {
        walker.visit(node, context)?;
    }
    walker.finish_logic();
    if walker.regions[0].contributions.is_empty() {
        walker.regions.remove(0);
    }
    for region in &mut walker.regions {
        region.contributions.sort_by_key(|point| point.at);
        region.score = region.contributions.iter().map(|point| point.points).sum();
    }
    walker.regions.sort_by_key(|region| region.at);
    Ok(walker.regions)
}

impl Walker<'_> {
    fn add(&mut self, region: usize, token: Token, kind: &'static str, points: usize) {
        let at = self
            .lines
            .position(token.text_trimmed_range().start().into());
        self.regions[region]
            .contributions
            .push(Contribution { at, kind, points });
    }

    fn push(&mut self, expr: Expr, ctx: Context) {
        self.work.push((expr.into_syntax(), ctx));
    }

    fn visit(&mut self, node: Node, incoming: Context) -> SyntaxResult<()> {
        // Only parentheses and other short-circuit operators connect a run.
        let ctx = Context {
            logic: None,
            ..incoming
        };
        let cost = 1 + ctx.depth;
        match Expr::cast(node.clone()) {
            Some(Expr::RFunctionDefinition(function)) => {
                let at = self
                    .lines
                    .position(node.text_trimmed_range().start().into());
                let enclosing = (ctx.region != 0).then(|| self.regions[ctx.region].at);
                let child = Context {
                    region: self.regions.len(),
                    ..Default::default()
                };
                self.regions.push(Region {
                    name: binding(&node).unwrap_or_else(|| "<anonymous>".into()),
                    at,
                    enclosing,
                    score: 0,
                    contributions: Vec::new(),
                });
                self.work
                    .push((function.parameters()?.into_syntax(), child));
                self.push(function.body()?, child);
            }
            Some(Expr::RIfStatement(branch)) => {
                let ladder = node
                    .parent()
                    .is_some_and(|p| RElseClause::can_cast(p.kind()));
                if ladder {
                    self.add(ctx.region, branch.if_token()?, "else if", 1);
                } else {
                    self.add(ctx.region, branch.if_token()?, "if", cost);
                }
                self.push(branch.condition()?, ctx);
                self.push(branch.consequence()?, ctx.nested());
                if let Some(clause) = branch.else_clause() {
                    let alternative = clause.alternative()?;
                    if matches!(alternative, Expr::RIfStatement(_)) {
                        self.push(alternative, ctx);
                    } else {
                        self.add(ctx.region, clause.else_token()?, "else", 1);
                        self.push(alternative, ctx.nested());
                    }
                }
            }
            Some(Expr::RWhileStatement(loop_)) => {
                self.add(ctx.region, loop_.while_token()?, "while", cost);
                self.push(loop_.condition()?, ctx);
                self.push(loop_.body()?, ctx.nested());
            }
            Some(Expr::RForStatement(loop_)) => {
                self.add(ctx.region, loop_.for_token()?, "for", cost);
                self.push(loop_.sequence()?, ctx);
                self.push(loop_.body()?, ctx.nested());
            }
            Some(Expr::RRepeatStatement(loop_)) => {
                self.add(ctx.region, loop_.repeat_token()?, "repeat", cost);
                self.push(loop_.body()?, ctx.nested());
            }
            Some(Expr::RCall(call)) if call.function()?.syntax().text_trimmed() == "switch" => {
                if let Some(token) = node.first_token() {
                    self.add(ctx.region, token, "switch", cost);
                }
                for (i, argument) in call.arguments()?.items().iter().enumerate() {
                    if let Some(value) = argument?.value() {
                        self.push(value, if i == 0 { ctx } else { ctx.nested() });
                    }
                }
            }
            Some(Expr::RParenthesizedExpression(group)) => self.push(group.body()?, incoming),
            Some(Expr::RBinaryExpression(binary)) => {
                let token = binary.operator()?;
                let mut child = ctx;
                if matches!(token.text_trimmed(), "&&" | "||") {
                    let group = incoming.logic.unwrap_or_else(|| {
                        self.logical_groups.push((ctx.region, Vec::new()));
                        self.logical_groups.len() - 1
                    });
                    self.logical_groups[group].1.push(token);
                    child.logic = Some(group);
                }
                self.push(binary.left()?, child);
                self.push(binary.right()?, child);
            }
            _ => self.work.extend(node.children().map(|child| (child, ctx))),
        }
        Ok(())
    }

    fn finish_logic(&mut self) {
        for (region, mut tokens) in std::mem::take(&mut self.logical_groups) {
            tokens.sort_by_key(|token| token.text_trimmed_range().start());
            let mut last = "";
            for token in tokens {
                let kind = if token.text_trimmed() == "&&" {
                    "&&"
                } else {
                    "||"
                };
                if kind != last {
                    self.add(region, token, kind, 1);
                    last = kind;
                }
            }
        }
    }
}

fn binding(node: &Node) -> Option<String> {
    let parent = node.parent()?;
    if let Some(binary) = RBinaryExpression::cast(parent.clone()) {
        let target = match binary.operator().ok()?.text_trimmed() {
            "<-" | "<<-" | "=" | ":=" => binary.left().ok()?,
            "->" | "->>" => binary.right().ok()?,
            _ => return None,
        };
        return Some(target.syntax().text_trimmed().to_string());
    }
    if let Some(argument) = RArgument::cast(parent.clone()) {
        let name = argument.name_clause()?.name().ok()?;
        return Some(name.syntax().text_trimmed().to_string());
    }
    if RParameterDefault::can_cast(parent.kind()) {
        let name = RParameter::cast(parent.parent()?)?.name().ok()?;
        return Some(name.syntax().text_trimmed().to_string());
    }
    None
}
