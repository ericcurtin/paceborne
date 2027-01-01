// SPDX-License-Identifier: Apache-2.0
//! Walks over the tokens of a page or a sentence, finds its text and writes the calls that look it up.
//! The tool that gathers the words uses this file too, so both always see the same text.

use proc_macro2::{Delimiter, Group, Ident, Literal, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned, ToTokens};
use std::{cell::RefCell, str::FromStr};

thread_local! {
    /// Every text that was found, and where it stands.
    pub static FOUND: RefCell<Vec<(String, Span)>> = const { RefCell::new(Vec::new()) };
}

/// The attributes of an element that people read or hear.
const TEXT: [&str; 7] =
    ["title", "alt", "placeholder", "aria_label", "aria-label", "aria-description", "aria-valuetext"];

/// The properties of a component that are never text.
const PLAIN: [&str; 14] = [
    "class",
    "id",
    "key",
    "style",
    "href",
    "src",
    "d",
    "points",
    "tone",
    "color",
    "width",
    "height",
    "value",
    "transform",
];

/// A text cut at its holes.
struct Text {
    /// The English words with numbered holes: `{1} of {2} days`.
    key: String,
    /// The same with empty holes, for the plain case.
    plain: String,
    /// What stands in each hole, and how it is written.
    holes: Vec<(String, String)>,
}

impl Text {
    fn cut(text: &str) -> Option<Self> {
        let (mut key, mut plain, mut holes) = (String::new(), String::new(), Vec::new());
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            match c {
                '{' | '}' if rest.peek() == Some(&c) => {
                    rest.next();
                    key.extend([c, c]);
                    plain.extend([c, c]);
                }
                '{' => {
                    let (mut inside, mut depth, mut quoted) = (String::new(), 1, false);
                    for c in rest.by_ref() {
                        match c {
                            '"' => quoted = !quoted,
                            '{' if !quoted => depth += 1,
                            '}' if !quoted => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            break;
                        }
                        inside.push(c);
                    }
                    let (what, how) = split(&inside);
                    holes.push((what.trim().to_string(), how.to_string()));
                    key.push_str(&format!("{{{}}}", holes.len()));
                    plain.push_str(&if how.is_empty() { "{}".into() } else { format!("{{:{how}}}") });
                }
                '}' => return None,
                c => {
                    key.push(c);
                    plain.push(c);
                }
            }
        }
        Some(Self { key, plain, holes })
    }

    fn has_words(&self) -> bool {
        let mut inside = false;
        self.key.chars().any(|c| {
            inside = (inside || c == '{') && c != '}';
            !inside && c.is_alphabetic()
        })
    }
}

/// Parts `a::b(c):.1` at the colon in front of the format.
fn split(inside: &str) -> (&str, &str) {
    let bytes = inside.as_bytes();
    let (mut depth, mut quoted, mut i) = (0, false, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b':') => i += 1,
            b':' if depth == 0 => return (&inside[..i], &inside[i + 1..]),
            _ => {}
        }
        i += 1;
    }
    (inside, "")
}

/// The words of a string literal, if it is one.
pub fn string(token: &TokenTree) -> Option<String> {
    let TokenTree::Literal(l) = token else { return None };
    syn::parse2::<syn::LitStr>(TokenStream::from(TokenTree::Literal(l.clone()))).ok().map(|l| l.value())
}

fn note(key: &str, at: Span) {
    FOUND.with_borrow_mut(|f| f.push((key.to_string(), at)));
}

fn at(tokens: TokenStream, span: Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|mut t| {
            if let TokenTree::Group(g) = &t {
                t = TokenTree::Group(Group::new(g.delimiter(), at(g.stream(), span)));
            }
            t.set_span(span);
            t
        })
        .collect()
}

fn wrong(span: Span, why: &str) -> TokenStream {
    quote_spanned! { span => ::core::compile_error!(#why) }
}

/// The call for a text with holes. `given` holds the values behind the text, with their names.
fn call(text: &Text, span: Span, given: &[(Option<String>, TokenStream)]) -> TokenStream {
    let mut values: Vec<TokenStream> = Vec::new();
    let mut next = 0;
    for (what, _) in &text.holes {
        let number = if what.is_empty() {
            next += 1;
            Some(next - 1)
        } else {
            what.parse::<usize>().ok().or_else(|| given.iter().position(|(name, _)| name.as_deref() == Some(what)))
        };
        values.push(match number {
            Some(n) => match given.get(n) {
                Some((_, value)) => value.clone(),
                None => return wrong(span, "a value is missing for this text"),
            },
            None => match TokenStream::from_str(what) {
                Ok(tokens) => at(tokens, span),
                Err(_) => return wrong(span, "this hole cannot be read"),
            },
        });
    }
    let names: Vec<Ident> = (0..values.len()).map(|i| Ident::new(&format!("hole{i}"), Span::mixed_site())).collect();
    let (mut whole, mut single) = (Literal::string(&text.plain), Vec::new());
    whole.set_span(span);
    let mut decimals = 0_u32;
    for (i, ((_, how), name)) in text.holes.iter().zip(&names).enumerate() {
        if how.contains('.') && i < 32 {
            decimals |= 1 << i;
        }
        let mut one = Literal::string(&if how.is_empty() { "{}".into() } else { format!("{{:{how}}}") });
        one.set_span(span);
        single.push(quote! { ::core::format_args!(#one, #name) });
    }
    let key = &text.key;
    quote! {
        match (#(&(#values),)*) {
            (#(#names,)*) => paceborne_words::told(#key, #decimals, ::core::format_args!(#whole, #(#names),*), &[#(#single),*]),
        }
    }
}

/// The call for a literal of a page. Without holes the answer is a `&'static str`.
fn literal(token: &TokenTree) -> Option<(Text, TokenStream)> {
    let value = string(token)?;
    let text = Text::cut(&value)?;
    if text.has_words() {
        note(&text.key, token.span());
    }
    let tokens = if !text.holes.is_empty() {
        call(&text, token.span(), &[])
    } else if text.has_words() && !text.key.contains(['{', '}']) && value.trim() == value {
        quote! { paceborne_words::t(#value) }
    } else if text.has_words() {
        call(&text, token.span(), &[])
    } else {
        token.to_token_stream()
    };
    Some((text, tokens))
}

fn is(token: Option<&TokenTree>, c: char) -> bool {
    matches!(token, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn is_word(token: Option<&TokenTree>, word: &str) -> bool {
    matches!(token, Some(TokenTree::Ident(i)) if i == word)
}

fn brace(token: Option<&TokenTree>) -> Option<&Group> {
    match token {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => Some(g),
        _ => None,
    }
}

fn braced(inside: TokenStream, like: &Group) -> TokenTree {
    let mut g = Group::new(Delimiter::Brace, inside);
    g.set_span(like.span());
    TokenTree::Group(g)
}

/// The inside of `rsx!`.
pub fn page(input: TokenStream) -> TokenStream {
    body(input, true)
}

/// The inside of an element or a component: attributes and children.
fn body(input: TokenStream, component: bool) -> TokenStream {
    let all: Vec<TokenTree> = input.into_iter().collect();
    let mut out = TokenStream::new();
    let mut i = 0;
    while i < all.len() {
        let colon = is(all.get(i + 1), ':') && !is(all.get(i + 2), ':');
        match &all[i] {
            name @ (TokenTree::Ident(_) | TokenTree::Literal(_)) if colon => {
                let end = (i..all.len()).find(|&n| is(all.get(n), ',')).unwrap_or(all.len());
                let word = string(name).unwrap_or_else(|| name.to_string());
                out.extend([all[i].clone(), all[i + 1].clone()]);
                out.extend(attribute(&word, &all[i + 2..end], component));
                i = end;
            }
            TokenTree::Literal(_) => {
                match literal(&all[i]) {
                    Some((text, tokens)) if text.has_words() || !text.holes.is_empty() => {
                        out.extend(quote_spanned! { all[i].span() => { #tokens } });
                    }
                    _ => out.extend([all[i].clone()]),
                }
                i += 1;
            }
            TokenTree::Ident(word) if word == "for" || word == "if" || word == "else" => {
                while i < all.len() {
                    if let Some(g) = brace(all.get(i)) {
                        let pattern =
                            is(all.get(i + 1), '=') || is(all.get(i + 1), '.') || is_word(all.get(i + 1), "in");
                        if !pattern {
                            out.extend([braced(body(g.stream(), true), g)]);
                            i += 1;
                            break;
                        }
                    }
                    out.extend([all[i].clone()]);
                    i += 1;
                }
            }
            TokenTree::Ident(word) if i + 1 == all.len() || is(all.get(i + 1), ',') => {
                out.extend([all[i].clone()]);
                if !component && TEXT.contains(&word.to_string().as_str()) {
                    out.extend(quote! { : paceborne_words::Words::words(#word) });
                }
                i += 1;
            }
            TokenTree::Ident(word) if word == "match" => {
                while i < all.len() {
                    if let Some(g) = brace(all.get(i)) {
                        out.extend([braced(tails(g.stream()), g)]);
                        i += 1;
                        break;
                    }
                    out.extend([all[i].clone()]);
                    i += 1;
                }
            }
            TokenTree::Ident(_) => {
                let (mut name, mut path) = (String::new(), false);
                while i < all.len() && !is(all.get(i), ',') {
                    if let Some(g) = brace(all.get(i)) {
                        let component = path || name.starts_with(char::is_uppercase);
                        out.extend([braced(body(g.stream(), component), g)]);
                        i += 1;
                        break;
                    }
                    match &all[i] {
                        TokenTree::Ident(n) => name = n.to_string(),
                        TokenTree::Punct(p) => path |= p.as_char() == ':',
                        _ => {}
                    }
                    out.extend([all[i].clone()]);
                    i += 1;
                }
            }
            TokenTree::Punct(p) if p.as_char() == '.' => {
                while i < all.len() && !is(all.get(i), ',') {
                    out.extend([all[i].clone()]);
                    i += 1;
                }
            }
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                out.extend([braced(tails(g.stream()), g)]);
                i += 1;
            }
            _ => {
                out.extend([all[i].clone()]);
                i += 1;
            }
        }
    }
    out
}

/// Rust among the children. The plain texts that its branches end in are shown as they are.
fn tails(input: TokenStream) -> TokenStream {
    let all: Vec<TokenTree> = input.into_iter().collect();
    let mut out = TokenStream::new();
    for (i, token) in all.iter().enumerate() {
        if let Some(g) = brace(Some(token)) {
            let other = i > 0 && is(all.get(i - 1), '!');
            out.extend([if other { token.clone() } else { braced(tails(g.stream()), g) }]);
            continue;
        }
        let first = i == 0 || (i > 1 && is(all.get(i - 1), '>') && is(all.get(i - 2), '='));
        let made = is(all.get(i + 1), '.') && ["to_string", "into"].iter().any(|w| is_word(all.get(i + 2), w));
        let last = i + 1 == all.len() || is(all.get(i + 1), ',') || made;
        match literal_unnoted(token) {
            Some(text) if first && last && text.holes.is_empty() && text.has_words() => {
                note(&text.key, token.span());
                out.extend(quote_spanned! { token.span() => paceborne_words::t(#token) });
            }
            _ => out.extend([token.clone()]),
        }
    }
    out
}

/// The value of an attribute or a property. A component gets its plain words in English: it looks them up
/// where it shows them, and can still compare them.
fn attribute(name: &str, value: &[TokenTree], component: bool) -> TokenStream {
    let same = || value.iter().cloned().collect::<TokenStream>();
    let name = name.strip_prefix("r#").unwrap_or(name);
    if if component { PLAIN.contains(&name) } else { !TEXT.contains(&name) } {
        return same();
    }
    if let [one] = value {
        if string(one).is_some() {
            return match literal_unnoted(one) {
                Some(text) if component && !text.has_words() && text.holes.len() < 2 => same(),
                Some(text) if component && text.holes.is_empty() => same(),
                _ => literal(one).map_or_else(same, |(_, tokens)| tokens),
            };
        }
    }
    if is_word(value.first(), "if") {
        let branches: Vec<Text> = value
            .iter()
            .filter_map(|t| brace(Some(t)))
            .filter_map(|g| g.stream().into_iter().next().and_then(|t| literal_unnoted(&t)))
            .collect();
        if component && !branches.iter().any(|t| !t.holes.is_empty() && t.has_words()) {
            return same();
        }
        return value
            .iter()
            .map(|t| match brace(Some(t)) {
                Some(g) => {
                    let inside: Vec<TokenTree> = g.stream().into_iter().collect();
                    match &inside[..] {
                        [one] => match literal(one) {
                            Some((_, tokens)) => braced(quote! { ::std::string::String::from(#tokens) }, g),
                            None => t.clone(),
                        },
                        _ => t.clone(),
                    }
                }
                None => t.clone(),
            })
            .collect();
    }
    if component {
        return same();
    }
    let value = same();
    quote! { paceborne_words::Words::words(#value) }
}

fn literal_unnoted(token: &TokenTree) -> Option<Text> {
    Text::cut(&string(token)?)
}

/// The inside of `say!`: a text and the values for its empty holes.
pub fn sentence(input: TokenStream) -> TokenStream {
    let all: Vec<TokenTree> = input.into_iter().collect();
    let Some(value) = all.first().and_then(string) else {
        return wrong(Span::call_site(), "the text comes first");
    };
    let span = all[0].span();
    let Some(text) = Text::cut(&value) else { return wrong(span, "a brace is open") };
    let given: Vec<(Option<String>, TokenStream)> = all[1..]
        .split(|t| is(Some(t), ','))
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            [TokenTree::Ident(name), eq, value @ ..] if is(Some(eq), '=') && !is(value.first(), '=') => {
                (Some(name.to_string()), value.iter().cloned().collect())
            }
            _ => (None, part.iter().cloned().collect()),
        })
        .collect();
    if text.has_words() {
        note(&text.key, span);
    }
    call(&text, span, &given)
}
