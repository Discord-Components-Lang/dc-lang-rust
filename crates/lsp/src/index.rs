//! Tolerant index over original compiler spans. Keep string fragments separate
//! so that interpolation paths have the same lookup rules as expressions.
use dc_lang_core::Program;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Struct,
    Template,
    Const,
    Field,
    Param,
    Local,
}
use Kind::*;
pub struct Symbol<'a> {
    pub id: usize,
    pub kind: Kind,
    pub ty: String,
    pub owner: &'a str,
    pub scope: Range<usize>,
}
pub struct Token<'a> {
    pub s: &'a str,
    pub span: Range<usize>,
    pub literal: bool,
    pub path: bool,
    pub parent: usize,
    pub end: usize,
    pub binding: Option<usize>,
}
pub struct Index<'a> {
    pub targets: Vec<(Range<usize>, String, serde_json::Value)>,
    pub members: Vec<(&'a str, &'a str, String)>,
    pub tokens: Vec<Token<'a>>,
    pub symbols: Vec<Symbol<'a>>,
    pub strings: Vec<Range<usize>>,
    pub comments: Vec<Range<usize>>,
}
pub fn word(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
}
fn split_string(s: &str, base: usize, mut push: impl FnMut(Range<usize>, bool)) {
    let b = s.as_bytes();
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] != b'$' {
            i += 1;
            continue;
        }
        i += 1;
        let braced = b.get(i) == Some(&b'{');
        if braced {
            i += 1
        }
        if i >= b.len() || !(b[i].is_ascii_alphabetic() || b[i] == b'_') {
            continue;
        }
        push(base + start..base + i, true);
        loop {
            start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1
            }
            if start < i {
                push(base + start..base + i, false)
            }
            if !braced || b.get(i) != Some(&b'.') {
                break;
            }
            push(base + i..base + i + 1, false);
            i += 1;
        }
        start = i;
    }
    if start < s.len() {
        push(base + start..base + s.len(), true)
    }
}
impl<'a> Index<'a> {
    pub fn new(text: &'a str, program: Option<&Program>) -> Self {
        let mut tokens = Vec::new();
        let mut strings = vec![];
        let mut comments = vec![];
        let mut last = 0;
        for span in dc_lang_core::token_ranges(text).chain(std::iter::once(text.len()..text.len()))
        {
            let mut gap = last;
            for line in text[last..span.start].split_inclusive('\n') {
                if let Some(i) = line.find("//") {
                    comments.push(gap + i..gap + line.trim_end_matches(['\r', '\n']).len())
                }
                gap += line.len();
            }
            last = span.end;
            if span.is_empty() {
                break;
            }
            let s = &text[span.clone()];
            if s.starts_with("//") {
                comments.push(span);
                continue;
            }
            let string = s.starts_with('"');
            let mut push = |r: Range<usize>, literal| {
                tokens.push(Token {
                    s: &text[r.clone()],
                    span: r,
                    literal,
                    path: string && !literal,
                    parent: usize::MAX,
                    end: 0,
                    binding: None,
                })
            };
            if string {
                split_string(s, span.start, &mut push);
                strings.push(span);
            } else {
                push(span, false)
            }
        }
        let mut stack = Vec::<usize>::new();
        let n = tokens.len();
        for i in 0..n {
            tokens[i].end = n;
            if tokens[i].literal {
                tokens[i].parent = stack.last().copied().unwrap_or(n);
                continue;
            }
            match tokens[i].s {
                ")" | "]" | "}" => {
                    if let Some(open) = stack.pop() {
                        tokens[open].end = i
                    }
                }
                _ => {}
            }
            tokens[i].parent = stack.last().copied().unwrap_or(n);
            if matches!(tokens[i].s, "(" | "[" | "{") {
                stack.push(i)
            }
        }
        let mut index = Self {
            targets: vec![],
            members: vec![],
            tokens,
            symbols: vec![],
            strings,
            comments,
        };
        index.declarations(program);
        index
    }
    pub fn exports(&self) -> impl Iterator<Item = (&'a str, u8, &Symbol<'a>)> {
        self.symbols.iter().filter_map(|d| {
            let kind = match d.kind {
                Const => 21,
                Struct => 22,
                Template if d.ty == "component" => 3,
                _ => return None,
            };
            Some((self.s(d.id), kind, d))
        })
    }

    pub fn link(&mut self, doc: &'a super::Document) {
        let Ok(header) = dc_lang_core::imports(&doc.text) else {
            return;
        };
        for import in header {
            let Ok(path) = dc_lang_core::resolve_module(&doc.entry, &import.path) else {
                continue;
            };
            let Some(text) = doc.files.get(&path) else {
                continue;
            };
            let target = super::Document::new(text.clone(), 0);
            let idx = Index::new(text, None);
            self.targets
                .push((import.span, path.clone(), target.range(0..0)));
            for (name, span) in import.names {
                let Some((_, _, d)) = idx.exports().find(|(s, _, _)| *s == name) else {
                    continue;
                };
                let Some(id) = self.at(span.start) else {
                    continue;
                };
                let range = target.range(idx.tokens[d.id].span.clone());
                self.targets.push((span, path.clone(), range));
                self.add(
                    id,
                    d.kind,
                    d.ty.clone(),
                    "",
                    if d.kind == Const {
                        0..self.tokens.len()
                    } else {
                        0..0
                    },
                );
                for m in &idx.symbols {
                    if m.owner == name && matches!(m.kind, Field | Param) {
                        self.members.push((m.owner, idx.s(m.id), m.ty.clone()));
                    }
                }
            }
        }
        for i in 0..self.tokens.len() {
            if self.tokens[i].binding.is_none() && !self.tokens[i].literal && word(self.s(i)) {
                self.tokens[i].binding = self.resolve(i);
            }
        }
    }
    pub fn s(&self, i: usize) -> &'a str {
        self.tokens.get(i).map_or("", |t| t.s)
    }
    pub fn prev(&self, i: usize) -> &'a str {
        self.s(i.wrapping_sub(1))
    }
    pub fn at(&self, pos: usize) -> Option<usize> {
        let i = self.tokens.partition_point(|t| t.span.end < pos);
        (i..(i + 2).min(self.tokens.len())).find(|&j| {
            let t = &self.tokens[j];
            t.span.start <= pos && !t.literal && word(t.s)
        })
    }
    fn add(&mut self, id: usize, kind: Kind, ty: String, owner: &'a str, scope: Range<usize>) {
        if !word(self.s(id)) || self.tokens[id].binding.is_some() {
            return;
        }
        self.tokens[id].binding = Some(self.symbols.len());
        self.symbols.push(Symbol {
            id,
            kind,
            ty,
            owner,
            scope,
        });
    }
    fn ty(&self, i: usize) -> String {
        if self.s(i + 1) != ":" {
            return String::new();
        }
        let mut j = i + 2;
        while self.s(j) == "List" && self.s(j + 1) == "<" {
            j += 2
        }
        if !word(self.s(j)) {
            return String::new();
        }
        format!(
            "{}{}{}",
            "List<".repeat((j - i - 2) / 2),
            self.s(j),
            ">".repeat((j - i - 2) / 2)
        )
    }
    fn declarations(&mut self, program: Option<&Program>) {
        let n = self.tokens.len();
        for i in 0..n {
            if self.tokens[i].parent != n || self.tokens[i].literal {
                continue;
            }
            let name = self.s(i + 1);
            let open = i + 2;
            match self.s(i) {
                "const" => self.add(i + 1, Const, self.ty(i + 1), "", i + 2..n),
                "struct" if self.s(open) == "{" => {
                    let end = self.tokens[open].end;
                    self.add(i + 1, Struct, "struct".into(), "", 0..n);
                    for j in open + 1..end {
                        if self.s(j + 1) == ":" {
                            self.add(j, Field, self.ty(j), name, open..end)
                        }
                    }
                }
                "message" | "modal" | "component" => {
                    let parens = self.s(open) == "(";
                    let body = if parens {
                        self.tokens[open].end + 1
                    } else {
                        open
                    };
                    let end = self.tokens.get(body).map_or(n, |t| t.end);
                    self.add(i + 1, Template, self.s(i).into(), "", i..end);
                    if !parens {
                        continue;
                    }
                    let sig = program.and_then(|p| {
                        if self.s(i) == "component" {
                            p.component_parameters(name)
                        } else {
                            p.signature(name).map(|s| s.1)
                        }
                    });
                    for j in open + 1..self.tokens[open].end {
                        if self.tokens[j].parent != open || !matches!(self.prev(j), "(" | ",") {
                            continue;
                        }
                        let key = self.s(j);
                        if self.s(i) == "modal"
                            && matches!(key, "title" | "custom_id")
                            && self.s(j + 1) == "="
                        {
                            continue;
                        }
                        let ty = sig
                            .as_ref()
                            .and_then(|ps| ps.iter().find(|p| p.name == key))
                            .map_or_else(|| self.ty(j), |p| p.ty.into());
                        let start = (j + 1..self.tokens[open].end)
                            .find(|&k| self.s(k) == "," && self.tokens[k].parent == open)
                            .unwrap_or(self.tokens[open].end);
                        self.add(j, Param, ty, name, start..end);
                    }
                }
                _ => {}
            }
        }
        for i in 0..n {
            if self.tokens[i].literal {
                continue;
            }
            if self.s(i) == "for" && !self.tokens[i].path {
                let pair = self.s(i + 2) == ",";
                let item = if pair { i + 3 } else { i + 1 };
                if self.s(item + 1) == "in"
                    && let Some(open) = (item + 2..n).find(|&j| matches!(self.s(j), "{" | "}"))
                    && self.s(open) == "{"
                {
                    let scope = open + 1..self.tokens[open].end;
                    let mut j = item + 2;
                    let mut lists = 0;
                    while self.s(j) == "[" {
                        lists += 1;
                        j += 1
                    }
                    let mut ty = self
                        .resolve(j)
                        .map_or(String::new(), |k| self.symbols[k].ty.clone());
                    while self.s(j + 1) == "." {
                        j += 2;
                        ty = self
                            .field(&ty, self.s(j))
                            .map_or(String::new(), |k| self.symbols[k].ty.clone());
                    }
                    if lists == 0 {
                        ty = ty
                            .strip_prefix("List<")
                            .and_then(|t| t.strip_suffix('>'))
                            .unwrap_or("")
                            .into()
                    } else {
                        for _ in 1..lists.min(32) {
                            ty = format!("List<{ty}>")
                        }
                    }
                    if pair {
                        self.add(i + 1, Local, "Int".into(), "", scope.clone())
                    }
                    self.add(item, Local, ty, "", scope);
                }
            }
            if self.tokens[i].binding.is_none() && word(self.s(i)) {
                self.tokens[i].binding = self.resolve(i);
            }
        }
    }
    fn field(&self, ty: &str, key: &str) -> Option<usize> {
        self.symbols
            .iter()
            .position(|d| d.kind == Field && d.owner == ty && self.s(d.id) == key)
    }
    pub fn visible(&self, i: usize) -> impl Iterator<Item = (usize, &Symbol<'a>)> {
        self.symbols.iter().enumerate().rev().filter(move |(_, d)| {
            matches!(d.kind, Param | Local | Const) && d.scope.start <= i && i <= d.scope.end
        })
    }
    fn resolve(&self, i: usize) -> Option<usize> {
        let name = self.s(i);
        if self.prev(i) == "." && i >= 2 {
            return self.field(self.type_of(i - 2), name);
        }
        if (self.prev(i) == ":" || (i >= 2 && self.prev(i) == "<" && self.s(i - 2) == "List"))
            && name.starts_with(|c: char| c.is_ascii_uppercase())
        {
            return self
                .symbols
                .iter()
                .position(|d| d.kind == Struct && self.s(d.id) == name);
        }
        if self.s(i + 1) == "(" {
            return self
                .symbols
                .iter()
                .position(|d| d.kind == Template && d.ty == "component" && self.s(d.id) == name);
        }
        if self.s(i + 1) == "=" {
            let open = self.tokens.get(i)?.parent;
            if self.s(open) == "(" && self.type_of(open.wrapping_sub(1)) == "component" {
                return self.symbols.iter().position(|d| {
                    d.kind == Param && d.owner == self.prev(open) && self.s(d.id) == name
                });
            }
            return None;
        }
        self.visible(i)
            .find(|(_, d)| self.s(d.id) == name)
            .map(|(k, _)| k)
    }
    pub fn type_of(&self, i: usize) -> &str {
        self.tokens
            .get(i)
            .and_then(|t| t.binding)
            .map_or("", |k| &self.symbols[k].ty)
    }
    pub fn context(&self, i: usize) -> (&'a str, bool) {
        let mut parent = "";
        let mut modal = false;
        for j in (0..i.min(self.tokens.len())).rev() {
            if self.s(j) != "{" || self.tokens[j].end < i {
                continue;
            }
            let mut k = j;
            if self.prev(k) == ")" {
                while k > 0 && self.tokens[k - 1].end != j - 1 {
                    k -= 1
                }
                k = k.saturating_sub(1);
            }
            let head = self.prev(k);
            let decl = self.prev(k.wrapping_sub(1));
            if matches!(decl, "message" | "modal" | "component" | "struct") {
                modal = decl == "modal";
                if parent.is_empty() {
                    parent = decl
                }
                break;
            }
            if parent.is_empty() && crate::features::component(head) {
                parent = head
            }
        }
        (parent, modal)
    }
}
