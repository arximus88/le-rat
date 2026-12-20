//! Hook rules: a hook (a function whose name starts with `use_`) is called
//! the same number of times, in the same order, on every render. A call
//! inside a condition, a loop or a closure, or after a `return` that only
//! some renders take, breaks that order, so the state of one hook would be
//! read by another.
//!
//! Owns: the four rules, reading Rust source as tokens (the formatter's
//! tokenizer) and writing findings in the `path:line:column:` form that
//! editors and terminals link to. Never absorbs: type information or macro
//! expansion; a hook is known by its name, and `markup!`'s own `if`, `for`
//! and `match` count as the conditions and loops they are. Tested in
//! `tests/lint.rs`, with one reported example per rule and clean examples
//! that must stay silent.

use crate::format::{tokenize, Kind, Token};

/// Why a call breaks the hook order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Inside `if`, `else`, `match` or `let ... else`.
    InCondition,
    /// Inside `for`, `while` or `loop`.
    InLoop,
    /// Inside a closure or an `async` block, which runs later or not at all.
    InClosure,
    /// After a `return` inside a condition or loop of the same function.
    AfterEarlyReturn,
}

impl Rule {
    /// The rule's name in a report, as `warning[NAME]`.
    pub fn name(self) -> &'static str {
        match self {
            Rule::InCondition => "hook-in-condition",
            Rule::InLoop => "hook-in-loop",
            Rule::InClosure => "hook-in-closure",
            Rule::AfterEarlyReturn => "hook-after-early-return",
        }
    }
}

/// One call that breaks the hook order. Lines and columns count from 1;
/// a column counts characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: Rule,
    pub hook: String,
    pub line: usize,
    pub column: usize,
    /// For `AfterEarlyReturn`, the line of the `return`.
    pub return_line: Option<usize>,
}

impl Finding {
    pub fn message(&self) -> String {
        let hook = &self.hook;
        match self.rule {
            Rule::InCondition => format!("`{hook}` is called inside a condition, so some renders skip it"),
            Rule::InLoop => format!("`{hook}` is called inside a loop, so renders call it a different number of times"),
            Rule::InClosure => format!("`{hook}` is called inside a closure, which runs later or not at all"),
            Rule::AfterEarlyReturn => format!("`{hook}` is called after an early return, so renders that return skip it"),
        }
    }

    pub fn fix(&self) -> String {
        let hook = &self.hook;
        match self.rule {
            Rule::InCondition => format!("call `{hook}` unconditionally at the top of the function and use its value inside the condition"),
            Rule::InLoop => format!("call `{hook}` once before the loop, or make each item a component that calls it"),
            Rule::InClosure => format!("call `{hook}` in the function body and move its value into the closure"),
            Rule::AfterEarlyReturn => match self.return_line {
                Some(line) => format!("call `{hook}` before the return on line {line}"),
                None => format!("call `{hook}` before the early return"),
            },
        }
    }
}

/// Every call in `source` that breaks the hook order, in source order.
pub fn check(source: &str) -> Vec<Finding> {
    let tokens: Vec<Token> = tokenize(source).into_iter().filter(|t| t.kind != Kind::Comment).collect();
    Checker { source, tokens: &tokens, frames: vec![Frame::new(Scope::Function, Some(0))], findings: Vec::new() }.run()
}

/// The findings as an editor reads them, one per line:
/// `path:line:column: warning[rule]: message; fix: ...`.
pub fn report(path: &str, source: &str) -> String {
    check(source)
        .iter()
        .map(|f| format!("{path}:{}:{}: warning[{}]: {}; fix: {}\n", f.line, f.column, f.rule.name(), f.message(), f.fix()))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Plain,
    Function,
    Condition,
    Loop,
    Closure,
    /// An `impl`, `trait` or `mod` body: a `for` before it is not a loop.
    Item,
}

struct Frame {
    scope: Scope,
    /// The bracket depth the frame opened at; `None` for a closure whose
    /// body is an expression, which ends at a `,` or `;` at its depth or at
    /// the bracket that closes around it.
    bracket: Option<usize>,
    depth: usize,
    /// In a function: the line of a `return` inside one of its conditions or loops.
    returned: Option<usize>,
    /// The scope the next `{` directly in this frame opens, after `if`,
    /// `for`, `fn` ... Kept per frame, so a bracket inside a condition (a
    /// call, a closure, a parameter list) cannot change what it opens.
    pending: Option<Scope>,
}

impl Frame {
    fn new(scope: Scope, bracket: Option<usize>) -> Frame {
        Frame { scope, bracket, depth: bracket.unwrap_or(0), returned: None, pending: None }
    }
}

struct Checker<'a> {
    source: &'a str,
    tokens: &'a [Token],
    frames: Vec<Frame>,
    findings: Vec<Finding>,
}

impl<'a> Checker<'a> {
    fn text(&self, i: usize) -> &'a str {
        self.tokens.get(i).map_or("", |t| t.text(self.source))
    }

    fn depth(&self) -> usize {
        self.frames.iter().filter(|f| f.bracket.is_some()).count() - 1
    }

    fn position(&self, i: usize) -> (usize, usize) {
        let before = &self.source[..self.tokens[i].start];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        (line, column)
    }

    /// The scope a call here is in: the innermost one that is not plain,
    /// looking no further out than the function it belongs to.
    fn scope(&self) -> (Scope, usize) {
        let function = self.frames.iter().rposition(|f| f.scope == Scope::Function).unwrap_or(0);
        for frame in self.frames[function + 1..].iter().rev() {
            if matches!(frame.scope, Scope::Condition | Scope::Loop | Scope::Closure) {
                return (frame.scope, function);
            }
        }
        (Scope::Function, function)
    }

    fn set_pending(&mut self, scope: Scope) {
        let Some(frame) = self.frames.last_mut() else { return };
        match (frame.pending, scope) {
            // `impl X for Y` stays an item; `fn f() -> impl Fn()` stays a function.
            (Some(Scope::Item), Scope::Loop) => {}
            (Some(Scope::Function), other) if other != Scope::Function => {}
            _ => frame.pending = Some(scope),
        }
    }

    /// Ends closures whose body is an expression, at `,`, `;` or a closing bracket.
    fn end_expression_closures(&mut self) {
        let depth = self.depth();
        while self.frames.last().is_some_and(|f| f.bracket.is_none() && f.depth == depth) {
            self.frames.pop();
        }
    }

    fn starts_expression(&self, i: usize) -> bool {
        i == 0 || matches!(self.text(i - 1), "(" | "," | "=" | "{" | ";" | "[" | ":" | "=>" | "move" | "return")
    }

    fn run(mut self) -> Vec<Finding> {
        let mut i = 0;
        while i < self.tokens.len() {
            let text = self.text(i);
            match text {
                "fn" => self.set_pending(Scope::Function),
                "if" | "else" | "match" => self.set_pending(Scope::Condition),
                "while" | "loop" => self.set_pending(Scope::Loop),
                "for" if self.text(i + 1) != "<" => self.set_pending(Scope::Loop),
                "async" => self.set_pending(Scope::Closure),
                "impl" | "trait" | "mod" => self.set_pending(Scope::Item),
                "return" => {
                    let (scope, function) = self.scope();
                    let in_closure = self.frames[function + 1..].iter().any(|f| f.scope == Scope::Closure);
                    if matches!(scope, Scope::Condition | Scope::Loop) && !in_closure && self.frames[function].returned.is_none() {
                        self.frames[function].returned = Some(self.position(i).0);
                    }
                }
                ";" | "," | "=>" => {
                    self.end_expression_closures();
                    if text != "," {
                        if let Some(frame) = self.frames.last_mut() {
                            frame.pending = None;
                        }
                    }
                }
                "{" | "(" | "[" => {
                    let depth = self.depth();
                    let scope = match self.frames.last_mut() {
                        Some(frame) if text == "{" => frame.pending.take().unwrap_or(Scope::Plain),
                        _ => Scope::Plain,
                    };
                    self.frames.push(Frame::new(scope, Some(depth + 1)));
                }
                "}" | ")" | "]" => {
                    while self.frames.last().is_some_and(|f| f.bracket.is_none()) {
                        self.frames.pop();
                    }
                    if self.frames.len() > 1 {
                        self.frames.pop();
                    }
                    self.end_expression_closures();
                }
                "|" if self.starts_expression(i) => {
                    i = self.closure(i);
                    continue;
                }
                _ if self.tokens[i].kind == Kind::Ident && text.starts_with("use_") && self.is_call(i) => self.hook(i),
                _ => {}
            }
            i += 1;
        }
        self.findings
    }

    /// Reads a closure's parameters from the `|` at `i` and opens its body.
    /// Returns the index of the first token of the body.
    fn closure(&mut self, i: usize) -> usize {
        let mut end = i + 1;
        if self.text(end) != "|" {
            let mut nesting = 0usize;
            while end < self.tokens.len() && !(nesting == 0 && self.text(end) == "|") {
                match self.text(end) {
                    "(" | "[" | "<" => nesting += 1,
                    ")" | "]" | ">" => nesting = nesting.saturating_sub(1),
                    _ => {}
                }
                end += 1;
            }
        }
        let mut body = end + 1;
        if self.text(body) == "-" && self.text(body + 1) == ">" {
            while body < self.tokens.len() && self.text(body) != "{" {
                body += 1;
            }
        }
        if self.text(body) == "{" {
            if let Some(frame) = self.frames.last_mut() {
                frame.pending = Some(Scope::Closure);
            }
        } else {
            let depth = self.depth();
            self.frames.push(Frame { bracket: None, depth, ..Frame::new(Scope::Closure, None) });
        }
        body
    }

    fn is_call(&self, i: usize) -> bool {
        if i > 0 && self.text(i - 1) == "fn" {
            return false;
        }
        let mut next = i + 1;
        if self.text(next) == "::" && self.text(next + 1) == "<" {
            let mut nesting = 0usize;
            next += 1;
            while next < self.tokens.len() {
                match self.text(next) {
                    "<" => nesting += 1,
                    ">" => {
                        nesting -= 1;
                        if nesting == 0 {
                            next += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                next += 1;
            }
        }
        self.text(next) == "("
    }

    fn hook(&mut self, i: usize) {
        let (scope, function) = self.scope();
        let returned = self.frames[function].returned;
        let rule = match scope {
            Scope::Condition => Rule::InCondition,
            Scope::Loop => Rule::InLoop,
            Scope::Closure => Rule::InClosure,
            _ if returned.is_some() => Rule::AfterEarlyReturn,
            _ => return,
        };
        let (line, column) = self.position(i);
        let return_line = if rule == Rule::AfterEarlyReturn { returned } else { None };
        self.findings.push(Finding { rule, hook: self.text(i).to_string(), line, column, return_line });
    }
}
