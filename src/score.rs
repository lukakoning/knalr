mod bindings;
mod calls;
mod dependencies;
mod nesting;
mod rules;
mod shiny;
pub(crate) use calls::{block_body, event_input, site_inputs};
pub use rules::Weights;

use air_r_syntax::{
    AnyRExpression as Expr, RArgument, RBinaryExpression, RExpressionStatement, RIfStatement,
    RParameter, RParameterDefault, RSyntaxNode as Node, RSyntaxToken as Token,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

use crate::{Contribution, Lines, Position, Region, UnitKind};
use rules::{Cost, Rule};

#[derive(Clone, Copy, Default)]
struct Context {
    region: usize,
    explicit_function: bool,
    // Recognised callback slots include functions inside a .fns list.
    callback_slot: bool,
    // Callbacks have a separate score but retain enclosing bindings.
    scope: Option<usize>,
    // Only the immediate argument of a known evaluator can unwrap a capture.
    evaluated: bool,
    // Stay on the model terms of a two-sided formula, stopping at calls.
    model_term: bool,
    depth: usize,
    parent: Option<&'static str>,
    parent_at: Option<Position>,
    // Group index and whether the operators are vectorized.
    logic: Option<(usize, bool)>,
    // Index into the possible writes visible to this if condition.
    test: Option<usize>,
    isolated: bool,
    event: Option<Position>,
    // The particular deferred block wrapped by bindEvent(), through bindCache().
    bound_event: Option<Position>,
}

impl Context {
    fn child(self) -> Self {
        Self {
            logic: None,
            callback_slot: false,
            evaluated: false,
            model_term: false,
            ..self
        }
    }

    fn nested(self, kind: &'static str, at: Position) -> Self {
        Self {
            depth: self.depth + 1,
            parent: Some(kind),
            parent_at: Some(at),
            ..self
        }
    }
}

struct LogicalOp {
    token: Token,
    kind: &'static str,
}

struct Walker<'a> {
    lines: &'a Lines<'a>,
    weights: &'a Weights,
    disabled_script_charge: bool,
    work: Vec<(Node, Context)>,
    regions: Vec<Region>,
    bindings: Vec<bindings::Local>,
    // Air's binary tree follows R precedence. Runs follow source order.
    logical_groups: Vec<(Context, Vec<LogicalOp>)>,
    tests: Vec<dependencies::Test>,
    reactive_owners: std::collections::BTreeMap<Position, usize>,
    nesting: Vec<nesting::Level>,
    transformations: calls::Transformations,
    // Injection sites already visited while building a quoted expression.
    unquoted: std::collections::HashSet<biome_rowan::TextRange>,
}

pub(super) fn regions(
    root: Node,
    lines: &Lines<'_>,
    inventory: bool,
    weights: &Weights,
) -> SyntaxResult<Vec<Region>> {
    let mut walker = Walker {
        lines,
        weights,
        disabled_script_charge: false,
        work: vec![(root.clone(), Context::default())],
        bindings: Vec::new(),
        regions: vec![Region {
            unit: UnitKind::Script,
            name: "<script>".into(),
            at: lines.position(0),
            enclosing: None,
            enclosing_name: None,
            callback: None,
            span_start: None,
            lines: lines.source.lines().count(),
            max_depth: 0,
            transformation_branches: 0,
            transformation_depth: 0,
            score: 0,
            base_points: 0,
            observations: Vec::new(),
            shared_state: Vec::new(),
            advisories: Vec::new(),
            children: None,
            largest_nesting_group: None,
            contribution_count: 0,
            contributions: Vec::new(),
            suggestion: None,
            suggestion_at: None,
        }],
        logical_groups: Vec::new(),
        tests: Vec::new(),
        reactive_owners: Default::default(),
        nesting: Vec::new(),
        transformations: calls::Transformations::new(lines.source),
        unquoted: Default::default(),
    };
    // Use a work list so long chains of pipes don't consume the Rust call stack.
    while let Some((node, context)) = walker.work.pop() {
        walker.visit(node, context)?;
    }
    walker.finish_logic();
    nesting::aggregate(walker.nesting, &mut walker.regions);
    walker
        .transformations
        .finish(&root, &mut walker.regions, lines);
    shiny::link_shared_state(&mut walker.regions, walker.reactive_owners);
    if walker.regions[0].contributions.is_empty()
        && walker.regions[0].transformation_branches == 0
        && (!inventory
            || (!walker.disabled_script_charge
                && walker.regions[0].observations.is_empty()
                && walker.regions[0].shared_state.is_empty()))
    {
        walker.regions.remove(0);
    }
    for region in &mut walker.regions {
        region.observations.sort_by_key(|item| item.at);
        region.contributions.sort_by_key(|point| point.at);
        // Count a direct recursion cycle once at the first recursive call.
        let mut recursive = false;
        region
            .contributions
            .retain(|p| p.kind != "recursion" || !std::mem::replace(&mut recursive, true));
        region.contribution_count = region.contributions.len();
        region.base_points = region
            .contributions
            .iter()
            .map(|point| point.base_points)
            .sum();
        region.score = region.contributions.iter().map(|point| point.points).sum();
    }
    let mut parents = std::collections::BTreeMap::new();
    for index in 0..walker.regions.len() {
        let (previous, rest) = walker.regions.split_at_mut(index);
        let child = &rest[0];
        if let Some(parent) = child.enclosing.and_then(|at| parents.get(&at).copied()) {
            let outer: &mut Region = &mut previous[parent];
            let summary = outer.children.get_or_insert(crate::ChildSummary {
                count: 0,
                highest_score: child.score,
                highest_at: child.at,
            });
            summary.count += 1;
            if child.score > summary.highest_score
                || (child.score == summary.highest_score && child.at < summary.highest_at)
            {
                summary.highest_score = child.score;
                summary.highest_at = child.at;
            }
        }
        if !child.is_script() {
            parents.insert(child.at, index);
        }
    }
    Ok(walker.regions)
}

impl Walker<'_> {
    fn observe(
        &mut self,
        ctx: Context,
        kind: &'static str,
        at: Position,
        name: Option<String>,
        related_at: Option<Position>,
    ) -> &mut crate::Observation {
        let observations = &mut self.regions[ctx.region].observations;
        observations.push(crate::Observation {
            kind,
            at,
            name,
            related_at,
            covered_condition: None,
        });
        observations.last_mut().unwrap()
    }

    fn begin_region(&mut self, node: &Node, name: String, unit: UnitKind, ctx: Context) -> Context {
        let span = node.text_trimmed_range();
        let at = self.lines.position(span.start().into());
        let enclosing = (ctx.region != 0).then(|| self.regions[ctx.region].at);
        let child = Context {
            region: self.regions.len(),
            scope: ctx.scope,
            ..Default::default()
        };
        let callback = (unit == UnitKind::Callback && name == "<anonymous>")
            .then(|| callback_name(node))
            .flatten();
        self.regions.push(Region {
            unit,
            callback,
            enclosing_name: enclosing.map(|_| self.regions[ctx.region].name.clone()),
            name,
            at,
            enclosing,
            span_start: None,
            lines: self.lines.position(span.end().into()).line - at.line + 1,
            max_depth: 0,
            transformation_branches: 0,
            transformation_depth: 0,
            score: 0,
            base_points: 0,
            observations: Vec::new(),
            shared_state: Vec::new(),
            advisories: Vec::new(),
            children: None,
            largest_nesting_group: None,
            contribution_count: 0,
            contributions: Vec::new(),
            suggestion: None,
            suggestion_at: None,
        });
        child
    }

    fn add(&mut self, ctx: Context, token: Token, rule: Rule) -> Position {
        let (kind, cost) = rule.spec();
        let (base_points, nesting) = self.weights.rates(rule);
        let points = base_points + nesting * ctx.depth;
        let at = self
            .lines
            .position(token.text_trimmed_range().start().into());
        let region = &mut self.regions[ctx.region];
        if cost != Cost::Fixed {
            region.max_depth = region.max_depth.max(ctx.depth + 1);
            self.nesting
                .push(nesting::Level::new(ctx, kind, at, nesting));
        }
        if points == 0 {
            self.disabled_script_charge |= ctx.region == 0;
            return at;
        }
        let (excerpt, indent, marker) = self.lines.excerpt(at);
        region.contributions.push(Contribution {
            at,
            kind,
            points,
            base_points,
            previous_points: None,
            depth: ctx.depth,
            parent: ctx.parent,
            parent_at: ctx.parent_at,
            sum_candidate: kind == "for" && sums_items(&token),
            guard_candidate: kind == "if"
                && match ctx.parent {
                    Some("if") => terminal_guard(&token, false),
                    Some("for" | "while" | "repeat") => terminal_guard(&token, true),
                    _ => false,
                },
            excerpt,
            indent,
            marker,
            width: unicode_width::UnicodeWidthStr::width(token.text_trimmed()).clamp(1, 24),
        });
        at
    }

    fn push(&mut self, expr: Expr, ctx: Context) {
        self.work.push((expr.into_syntax(), ctx));
    }

    fn visit(&mut self, node: Node, incoming: Context) -> SyntaxResult<()> {
        // Parentheses connect runs within one operator family.
        let ctx = incoming.child();
        let expr = Expr::cast(node.clone());
        if let Some(test) = ctx.test
            && let Some(expr) = &expr
        {
            self.test_read(ctx, test, expr)?;
        }
        match expr {
            Some(Expr::RFunctionDefinition(function)) => {
                let (name, unit) = binding(&node);
                let unit = if incoming.callback_slot {
                    UnitKind::Callback
                } else if unit == UnitKind::Callback && self.returned_value(&node, ctx) {
                    UnitKind::Function
                } else {
                    unit
                };
                let mut child = self.begin_region(&node, name, unit, ctx);
                child.explicit_function = true;
                // Top-level functions can run long after the script is loaded.
                // The preceding definitions may be the package's own API (e.g.
                // Shiny's observe), not local replacements in the function.
                if ctx.region == 0 {
                    child.scope = None;
                }
                if binding_parent(&node).is_some_and(|p| RBinaryExpression::can_cast(p.kind())) {
                    let name = self.regions[child.region]
                        .name
                        .trim_matches(['`', '\'', '"'])
                        .to_owned();
                    let origin = bindings::Origin::Function(child.region);
                    self.bind(&mut child, name, origin);
                }
                let parameters = function.parameters()?;
                for param in parameters.items().iter() {
                    let name = param?.name()?.syntax().text_trimmed().to_string();
                    self.bind(
                        &mut child,
                        name.trim_matches('`').into(),
                        bindings::Origin::Parameter(node.text_trimmed_range().start().into()),
                    );
                }
                self.work.push((parameters.into_syntax(), child));
                self.push(function.body()?, child);
            }
            Some(Expr::RIdentifier(id)) if self.transformations.track_names() => {
                let name = id.syntax().text_trimmed().to_string();
                let bound = match self.lookup(ctx, name.trim_matches('\x60')) {
                    bindings::Origin::Parameter(start) => start,
                    _ => 0,
                };
                self.transformations.mention(id.syntax(), bound);
            }
            Some(value @ (Expr::RExtractExpression(_) | Expr::RSubset2(_))) => {
                self.shiny_field(ctx, &value)?;
                self.work.extend(node.children().map(|child| (child, ctx)));
            }
            Some(Expr::RBreakExpression(_) | Expr::RNextExpression(_)) => {
                let at = self
                    .lines
                    .position(node.text_trimmed_range().start().into());
                let kind = if node.text_trimmed() == "next" {
                    "next"
                } else {
                    "break"
                };
                self.observe(ctx, kind, at, None, None);
            }
            Some(Expr::RIfStatement(branch)) => self.branches(branch, ctx)?,
            Some(Expr::RWhileStatement(loop_)) => {
                let at = self.add(ctx, loop_.while_token()?, Rule::While);
                self.push(loop_.condition()?, ctx);
                self.push(loop_.body()?, ctx.nested("while", at));
            }
            Some(Expr::RForStatement(loop_)) => {
                let at = self.add(ctx, loop_.for_token()?, Rule::For);
                self.push(loop_.sequence()?, ctx);
                self.push(loop_.body()?, ctx.nested("for", at));
            }
            Some(Expr::RRepeatStatement(loop_)) => {
                let at = self.add(ctx, loop_.repeat_token()?, Rule::Repeat);
                self.push(loop_.body()?, ctx.nested("repeat", at));
            }
            Some(Expr::RCall(call)) => self.call(call, incoming, None)?,
            Some(Expr::RSubset(subset)) => {
                self.table_context(&subset, ctx)?;
                self.work.extend(node.children().map(|child| (child, ctx)));
            }
            Some(Expr::RParenthesizedExpression(group)) => self.push(group.body()?, incoming),
            Some(Expr::RUnaryExpression(_))
                if self.unquoted.contains(&node.text_trimmed_range()) => {}
            // Negating part of a mask still requires following its grouping.
            // Leave potential tidy injection (!! or !!!) as a separate expression.
            Some(Expr::RUnaryExpression(unary))
                if matches!(incoming.logic, Some((_, true)))
                    && unary.operator()?.text_trimmed() == "!" =>
            {
                let arg = unary.argument()?;
                let injection = matches!(&arg, Expr::RUnaryExpression(inner)
                    if inner.operator()?.text_trimmed() == "!");
                self.push(arg, if injection { ctx } else { incoming });
            }
            Some(Expr::RBinaryExpression(binary)) => {
                let token = binary.operator()?;
                if let marker @ ("|>" | "%>%") = token.text_trimmed()
                    && let Expr::RCall(call) = binary.right()?
                {
                    let placeholder = if marker == "|>" { "_" } else { "." };
                    return self.call(call, incoming, Some((binary.left()?, placeholder)));
                }
                let mut child = ctx;
                let op = token.text_trimmed();
                if op == "~" {
                    // Formula callbacks and case table rows are handled at their call site.
                    self.push(binary.left()?, ctx);
                    self.push(
                        binary.right()?,
                        Context {
                            model_term: true,
                            ..ctx
                        },
                    );
                    return Ok(());
                }
                child.model_term =
                    incoming.model_term && matches!(op, "+" | "-" | "*" | ":" | "/" | "^");
                let kind = match op {
                    // In a model term (slope || group) specifies independent
                    // random effects. A logical test inside I(), if(), etc.
                    // has its own context and keeps the normal operator cost.
                    "||" if incoming.model_term
                        && node.parent().is_some_and(|p| {
                            air_r_syntax::RParenthesizedExpression::can_cast(p.kind())
                        }) =>
                    {
                        None
                    }
                    "&&" => Some("&&"),
                    "||" => Some("||"),
                    "&" => Some("&"),
                    "|" => Some("|"),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let vector = matches!(kind, "&" | "|");
                    let group = self.logic_group(incoming, vector);
                    self.logical_groups[group].1.push(LogicalOp { token, kind });
                    child.logic = Some((group, vector));
                }
                self.push(binary.left()?, child);
                self.push(binary.right()?, child);
            }
            None if air_r_syntax::RStatementList::can_cast(node.kind()) => {
                self.statements(node, ctx)?
            }
            _ => self.work.extend(node.children().map(|child| (child, ctx))),
        }
        Ok(())
    }

    fn branches(&mut self, mut branch: RIfStatement, ctx: Context) -> SyntaxResult<()> {
        let mut rule = Rule::If;
        loop {
            let at = self.add(ctx, branch.if_token()?, rule);
            let mut test = ctx;
            if rule == Rule::If {
                test.test = self.previous_writes(&branch, at)?.or(ctx.test);
            }
            self.push(branch.condition()?, test);
            self.push(branch.consequence()?, ctx.nested(rule.label(), at));
            let Some(clause) = branch.else_clause() else {
                break;
            };
            let alternative = clause.alternative()?;
            if let Some(Expr::RIfStatement(next)) = single_expression(alternative.clone())? {
                branch = next;
                rule = Rule::ElseIf;
            } else {
                let at = self.add(ctx, clause.else_token()?, Rule::Else);
                self.push(alternative, ctx.nested("else", at));
                break;
            }
        }
        Ok(())
    }

    fn logic_group(&mut self, incoming: Context, vector: bool) -> usize {
        if let Some((group, family)) = incoming.logic
            && family == vector
        {
            return group;
        }
        self.logical_groups.push((incoming.child(), Vec::new()));
        self.logical_groups.len() - 1
    }

    fn finish_logic(&mut self) {
        for (ctx, mut tokens) in std::mem::take(&mut self.logical_groups) {
            // A plain filter like x > 0 & !is.na(x) is a single vector mask.
            // Charge runs only when a mask mixes intersection and union.
            if let Some(first) = tokens.first()
                && matches!(first.kind, "&" | "|")
                && tokens.iter().all(|t| t.kind == first.kind)
            {
                continue;
            }
            tokens.sort_by_key(|op| op.token.text_trimmed_range().start());
            let mut last = "";
            for LogicalOp { token, kind } in tokens {
                if kind != last {
                    let rule = match (token.text_trimmed(), kind) {
                        ("," | "|>" | "%>%", "&") => Rule::ImplicitAnd,
                        ("," | "|>" | "%>%", "|") => Rule::ImplicitOr,
                        (_, "&") => Rule::VectorAnd,
                        (_, "|") => Rule::VectorOr,
                        (_, "&&") => Rule::ShortCircuitAnd,
                        (_, "||") => Rule::ShortCircuitOr,
                        _ => unreachable!("unknown logical operator"),
                    };
                    self.add(ctx, token, rule);
                    last = kind;
                }
            }
        }
    }
}

// Braces that only wrap the next alternative do not introduce another
// decision. Any work before or after it makes this a real nested block.
fn single_expression(mut expr: Expr) -> SyntaxResult<Option<Expr>> {
    loop {
        expr = match expr {
            Expr::RParenthesizedExpression(group) => group.body()?,
            Expr::RBracedStatements(group) => {
                let list = group.statements();
                let mut statements = list.syntax().children();
                let Some(stmt) = statements.next().and_then(RExpressionStatement::cast) else {
                    return Ok(None);
                };
                if statements.next().is_some() {
                    return Ok(None);
                }
                stmt.expression()?
            }
            other => return Ok(Some(other)),
        };
    }
}

// Deliberately narrow. Writes to elements, calls and loops with other work
// do not justify suggesting a numeric reduction.
fn sums_items(token: &Token) -> bool {
    let Some(loop_) = token.parent().and_then(air_r_syntax::RForStatement::cast) else {
        return false;
    };
    let Some(Expr::RBinaryExpression(assign)) = loop_
        .body()
        .ok()
        .and_then(|b| single_expression(b).ok().flatten())
    else {
        return false;
    };
    let (Ok(Expr::RIdentifier(total)), Ok(Expr::RBinaryExpression(add)), Ok(var)) =
        (assign.left(), assign.right(), loop_.variable())
    else {
        return false;
    };
    let (Ok(Expr::RIdentifier(left)), Ok(Expr::RIdentifier(right))) = (add.left(), add.right())
    else {
        return false;
    };
    matches!(
        assign.operator().ok().as_ref().map(|t| t.text_trimmed()),
        Some("<-" | "=")
    ) && add.operator().is_ok_and(|op| op.text_trimmed() == "+")
        && total.syntax().text_trimmed() != var.syntax().text_trimmed()
        && total.syntax().text_trimmed() == left.syntax().text_trimmed()
        && var.syntax().text_trimmed() == right.syntax().text_trimmed()
}

// Parentheses around a function or formula do not change its binding or
// callback role. Keep the inner node for source positions.
pub(crate) fn binding_parent(node: &Node) -> Option<Node> {
    node.ancestors()
        .skip(1)
        .find(|p| !air_r_syntax::RParenthesizedExpression::can_cast(p.kind()))
}

fn binding(node: &Node) -> (String, UnitKind) {
    named_binding(node).unwrap_or_else(|| ("<anonymous>".into(), UnitKind::Function))
}

fn named_binding(node: &Node) -> Option<(String, UnitKind)> {
    let parent = binding_parent(node)?;
    if let Some(binary) = RBinaryExpression::cast(parent.clone()) {
        let target = match binary.operator().ok()?.text_trimmed() {
            "<-" | "<<-" | "=" | ":=" => binary.left().ok()?,
            "->" | "->>" => binary.right().ok()?,
            _ => return None,
        };
        if let Some(method) = calls::method_assignment(&target) {
            return Some((method, UnitKind::Method));
        }
        return Some((
            target.syntax().text_trimmed().to_string(),
            UnitKind::Function,
        ));
    }
    if let Some(argument) = RArgument::cast(parent.clone()) {
        if let Some(method) = calls::registered_method(&argument) {
            return Some((method, UnitKind::Method));
        }
        let name = argument
            .name_clause()
            .and_then(|clause| clause.name().ok())
            .map_or_else(
                || "<anonymous>".into(),
                |name| name.syntax().text_trimmed().to_string(),
            );
        return Some(calls::argument_binding(&argument, name));
    }
    if RParameterDefault::can_cast(parent.kind()) {
        let name = RParameter::cast(parent.parent()?)?.name().ok()?;
        return Some((name.syntax().text_trimmed().to_string(), UnitKind::Function));
    }
    None
}

// An early return or next can bypass other work. Require a statement at
// the end of the corresponding function or loop, never a value expression.
fn terminal_guard(token: &Token, in_loop: bool) -> bool {
    use air_r_syntax::{
        RBracedStatements, RExpressionStatement, RFunctionDefinition, RIfStatement, RStatementList,
    };
    let Some(mut node) = token.parent() else {
        return false;
    };
    if in_loop && !can_flatten_loop_body(&node) {
        return false;
    }
    while let Some(parent) = node.parent() {
        if let Some(function) = RFunctionDefinition::cast(parent.clone()) {
            return !in_loop && function.body().is_ok_and(|body| body.syntax() == &node);
        }
        if in_loop {
            let body = match Expr::cast(parent.clone()) {
                Some(Expr::RForStatement(x)) => Some(x.body()),
                Some(Expr::RWhileStatement(x)) => Some(x.body()),
                Some(Expr::RRepeatStatement(x)) => Some(x.body()),
                _ => None,
            };
            if let Some(body) = body {
                return body.is_ok_and(|body| body.syntax() == &node);
            }
        }
        if let Some(branch) = RIfStatement::cast(parent.clone()) {
            if branch.else_clause().is_some()
                || !branch
                    .consequence()
                    .is_ok_and(|body| body.syntax() == &node)
            {
                return false;
            }
        } else if RExpressionStatement::can_cast(parent.kind()) {
            if parent.next_sibling().is_some() {
                return false;
            }
        } else if !RBracedStatements::can_cast(parent.kind())
            && !RStatementList::can_cast(parent.kind())
        {
            return false;
        }
        node = parent;
    }
    false
}

fn can_flatten_loop_body(node: &Node) -> bool {
    let Some(branch) = RIfStatement::cast(node.clone()) else {
        return false;
    };
    let Ok(Expr::RBracedStatements(body)) = branch.consequence() else {
        return false;
    };
    branch.else_clause().is_none()
        && body.statements().syntax().children().nth(1).is_some()
        && !body
            .syntax()
            .descendants_tokens(biome_rowan::Direction::Next)
            .any(|token| matches!(token.text_trimmed(), "next" | "break" | "return" | "stop"))
}

fn callback_name(node: &Node) -> Option<String> {
    use air_r_syntax::RCall;
    let arg = binding_parent(node).and_then(RArgument::cast)?;
    let call = arg.syntax().ancestors().find_map(RCall::cast)?;
    let callee = calls::unparenthesized(call.function().ok()?).ok()?;
    match callee {
        Expr::RIdentifier(_) | Expr::RNamespaceExpression(_) | Expr::RExtractExpression(_) => Some(
            callee
                .syntax()
                .text_trimmed()
                .to_string()
                .replace(['\n', '\r'], " "),
        ),
        _ => None,
    }
}
