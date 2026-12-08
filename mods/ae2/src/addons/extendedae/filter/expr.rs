//! `TagExpParser`: a tag expression compiled to RPN.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

const CACHE_SIZE: usize = 512;

static CACHE: LazyLock<Mutex<HashMap<Arc<str>, TagExpr>>> = LazyLock::new(Default::default);

#[derive(Clone, Copy, PartialEq)]
enum Operator {
    Not,
    And,
    Xor,
    Or,
}

impl Operator {
    fn precedence(self) -> u8 {
        match self {
            Operator::Not => 3,
            Operator::And => 2,
            Operator::Xor => 1,
            Operator::Or => 0,
        }
    }

    fn pops_before(self, next: Operator) -> bool {
        if next == Operator::Not { self.precedence() > next.precedence() } else { self.precedence() >= next.precedence() }
    }
}

enum Term {
    Tag(String),
    Operator(Operator),
}

enum Token {
    Open,
    Close,
    Term(Term),
}

/// A compiled tag expression; a blank or invalid one matches nothing.
#[derive(Clone)]
pub(crate) struct TagExpr {
    text: Arc<str>,
    rpn: Arc<[Term]>,
}

impl TagExpr {
    pub(crate) fn compile(src: &str) -> TagExpr {
        let mut washed: String = src.chars().filter(|c| !c.is_whitespace()).collect();
        washed = washed.replace("&&", "&").replace("||", "|");
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = cache.get(washed.as_str()) {
            return hit.clone();
        }
        let rpn = tokenize(&washed).and_then(to_rpn).filter(|rpn| well_formed(rpn)).unwrap_or_default();
        let expr = TagExpr { text: washed.into(), rpn: rpn.into() };
        if cache.len() >= CACHE_SIZE {
            cache.clear();
        }
        cache.insert(expr.text.clone(), expr.clone());
        expr
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.text.is_empty()
    }

    pub(crate) fn matches(&self, tags: &[String]) -> bool {
        self.evaluate(|pattern| tags.iter().any(|tag| glob(pattern, tag)))
    }

    /// The expression with each tag token answered by `has`.
    pub(super) fn evaluate(&self, mut has: impl FnMut(&str) -> bool) -> bool {
        let mut stack: Vec<bool> = Vec::new();
        for term in self.rpn.iter() {
            let mut pop = || stack.pop().expect("well-formed RPN");
            let value = match term {
                Term::Tag(pattern) => has(pattern),
                Term::Operator(Operator::Not) => !pop(),
                Term::Operator(operator) => {
                    let (right, left) = (pop(), pop());
                    match operator {
                        Operator::And => left && right,
                        Operator::Xor => left != right,
                        _ => left || right,
                    }
                }
            };
            stack.push(value);
        }
        stack.pop().unwrap_or(false)
    }

    /// The washed source: equal texts compile to equal expressions.
    pub(super) fn text(&self) -> &Arc<str> {
        &self.text
    }
}

/// `matchesWildcard`: `*` is any run, every other character is literal.
pub(super) fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let head = parts.next().unwrap_or_default();
    let Some(tail) = parts.next_back() else { return pattern == text };
    let Some(mut rest) = text.strip_prefix(head).and_then(|rest| rest.strip_suffix(tail)) else { return false };
    parts.all(|part| match rest.find(part) {
        Some(at) => {
            rest = &rest[at + part.len()..];
            true
        }
        None => false,
    })
}

fn tokenize(expression: &str) -> Option<Vec<Token>> {
    fn flush(tag: &mut String, tokens: &mut Vec<Token>) {
        if !tag.is_empty() {
            tokens.push(Token::Term(Term::Tag(std::mem::take(tag))));
        }
    }
    let mut tokens = Vec::new();
    let mut tag = String::new();
    // Upstream leaves `operand` set after a tag; only `)` clears it.
    let (mut operand, mut after_tag, mut open) = (true, false, 0_i32);
    for c in expression.chars() {
        let binary = match c {
            '&' => Some(Operator::And),
            '^' => Some(Operator::Xor),
            '|' => Some(Operator::Or),
            _ => None,
        };
        if let Some(operator) = binary {
            // Upstream skips a binary operator that has no left operand.
            if after_tag || !operand {
                flush(&mut tag, &mut tokens);
                tokens.push(Token::Term(Term::Operator(operator)));
                operand = true;
            }
            after_tag = false;
        } else if c == ')' {
            if operand && open <= 0 {
                return None;
            }
            flush(&mut tag, &mut tokens);
            tokens.push(Token::Close);
            (operand, after_tag) = (false, false);
            open -= 1;
        } else if !operand {
            return None;
        } else if c == '(' {
            flush(&mut tag, &mut tokens);
            tokens.push(Token::Open);
            after_tag = false;
            open += 1;
        } else if c == '!' {
            flush(&mut tag, &mut tokens);
            tokens.push(Token::Term(Term::Operator(Operator::Not)));
            after_tag = false;
        } else {
            tag.push(c);
            after_tag = true;
        }
    }
    flush(&mut tag, &mut tokens);
    let dangling = matches!(tokens.last(), None | Some(Token::Open | Token::Term(Term::Operator(_))));
    (open <= 0 && !dangling).then_some(tokens)
}

fn to_rpn(tokens: Vec<Token>) -> Option<Vec<Term>> {
    let mut rpn = Vec::new();
    // `None` is an open parenthesis.
    let mut stack: Vec<Option<Operator>> = Vec::new();
    for token in tokens {
        match token {
            Token::Open => stack.push(None),
            Token::Close => {
                while let Some(operator) = stack.pop()? {
                    rpn.push(Term::Operator(operator));
                }
            }
            Token::Term(Term::Operator(next)) => {
                while let Some(&Some(top)) = stack.last() {
                    if !top.pops_before(next) {
                        break;
                    }
                    stack.pop();
                    rpn.push(Term::Operator(top));
                }
                stack.push(Some(next));
            }
            Token::Term(tag) => rpn.push(tag),
        }
    }
    while let Some(entry) = stack.pop() {
        rpn.push(Term::Operator(entry?));
    }
    Some(rpn)
}

fn well_formed(rpn: &[Term]) -> bool {
    let depth = rpn.iter().try_fold(0_usize, |depth, term| match term {
        Term::Tag(_) => Some(depth + 1),
        Term::Operator(Operator::Not) => (depth >= 1).then_some(depth),
        Term::Operator(_) => (depth >= 2).then(|| depth - 1),
    });
    depth == Some(1)
}
