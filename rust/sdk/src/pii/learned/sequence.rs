//! Shared feature extraction and forward-backward for training and inference.
pub(super) const SIZE: usize = 1 << 22;
pub(super) const MAGIC: &[u8; 8] = b"LIPII001";
pub(super) const SCALE: f32 = 16.;

#[derive(Clone, Copy, Default)]
pub(super) struct Token {
    pub start: usize,
    pub end: usize,
    word: u32,
    shape: u32,
    len: u32,
    prefix: u32,
    suffix: u32,
    pub(super) gap: u32,
}

// Stable feature hashing keeps vocabulary storage independent of corpus size.
// These identifiers are not a privacy transform for training data.
fn mix(a: u32, b: u32) -> u32 {
    (a ^ b).wrapping_mul(0x01000193)
}

fn feature(namespace: u32, value: u32) -> usize {
    let key = mix(value, namespace.wrapping_mul(0x9e3779b9));
    ((key ^ (key >> 16)) as usize) & (SIZE - 1)
}

pub(super) fn tokens(text: &str) -> impl Iterator<Item = Token> + '_ {
    let mut chars = text.char_indices().peekable();
    let mut last = 0;
    std::iter::from_fn(move || {
        let (start, first) = chars.find(|(_, c)| !c.is_whitespace())?;
        let mut token = Token {
            start,
            gap: if last == start {
                0
            } else if text[last..start].contains(['\r', '\n']) {
                2
            } else {
                1
            },
            ..Token::default()
        };
        let mut previous = 0;
        let mut tail = [0; 3];
        let mut current = first;
        loop {
            let lower = current.to_lowercase().next().unwrap() as u32;
            token.word = mix(token.word, lower);
            if token.len < 3 {
                token.prefix = token.word;
            }
            tail.rotate_left(1);
            tail[2] = lower;
            token.len += 1;
            let shape = if current.is_uppercase() {
                1
            } else if current.is_lowercase() {
                2
            } else if current.is_numeric() {
                3
            } else if current.is_alphabetic() {
                4
            } else {
                8 + current as u32
            };
            if shape != previous {
                token.shape = mix(token.shape, shape);
            }
            previous = shape;
            if !first.is_alphanumeric() || !chars.peek().is_some_and(|(_, c)| c.is_alphanumeric()) {
                break;
            }
            current = chars.next().unwrap().1;
        }
        token.end = chars.peek().map_or(text.len(), |p| p.0);
        last = token.end;
        token.suffix = mix(mix(tail[0], tail[1]), tail[2]);
        token.len = token.len.min(16);
        Some(token)
    })
}

// The first features determine a token's sensitivity. The remaining features
// learn when two successive tokens belong to the same protected region.
pub(super) const NODE: usize = 26;
const TERMS: usize = NODE + 7;

pub(super) fn features(tokens: &[Token], i: usize) -> [usize; TERMS] {
    let at = |j| tokens.get(j).copied().unwrap_or_default();
    let t = tokens[i];
    let p = at(i.wrapping_sub(1));
    let a = at(i.wrapping_sub(2));
    let n = at(i + 1);
    let b = at(i + 2);
    let shape = mix(t.shape, t.len);
    let before = mix(p.shape, t.gap);
    let after = mix(n.shape, n.gap);
    let values = [
        1,
        t.word,
        t.shape,
        t.len,
        shape,
        t.prefix,
        t.suffix,
        p.word,
        a.word,
        n.word,
        b.word,
        before,
        after,
        mix(p.word, t.shape),
        mix(t.shape, n.word),
        mix(before, t.shape),
        mix(t.shape, after),
        mix(mix(before, t.shape), after),
        mix(p.word, t.word),
        mix(t.word, n.word),
        mix(p.word, n.word),
        mix(a.word, p.word),
        mix(n.word, b.word),
        mix(a.word, t.shape),
        mix(before, shape),
        mix(shape, after),
        1,
        t.gap,
        p.word,
        t.word,
        before,
        t.shape,
        mix(before, t.shape),
    ];
    std::array::from_fn(|n| feature(n as u32, values[n]))
}

// log((1+exp(x+edge))/(1+exp(x))), evaluated without exponentiating large logits.
fn message(x: f32, edge: f32) -> f32 {
    fn softplus(x: f32) -> f32 {
        x.max(0.) + (-x.abs()).exp().ln_1p()
    }
    softplus(x + edge) - softplus(x)
}

fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

// Node probability and joint probability with the previous node. Only
// training uses the latter, as the gradient of the pair potential.
pub(super) type Marginal = (f32, f32);

pub(super) fn infer(tokens: &[Token], weight: impl Fn(usize) -> f32) -> Vec<Marginal> {
    let mut forward = Vec::with_capacity(tokens.len());
    let mut prev = 0.;
    for i in 0..tokens.len() {
        let ids = features(tokens, i);
        let node = ids[..NODE].iter().map(|&k| weight(k)).sum::<f32>();
        let edge = if i == 0 {
            0.
        } else {
            ids[NODE..].iter().map(|&k| weight(k)).sum::<f32>()
        };
        let next = node + message(prev, edge);
        forward.push((node, edge, next));
        prev = next;
    }
    let mut backward = 0.;
    let mut result = Vec::with_capacity(tokens.len());
    for i in (0..tokens.len()).rev() {
        let (node, edge, logit) = forward[i];
        let sensitive = sigmoid(logit + backward);
        let both = if i == 0 {
            0.
        } else {
            sensitive * sigmoid(forward[i - 1].2 + edge)
        };
        result.push((sensitive, both));
        backward = message(node + backward, edge);
    }
    result.reverse();
    result
}
