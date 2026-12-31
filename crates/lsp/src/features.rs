use super::*;
use dc_lang_core::{compile_detailed, component_fields};
use index::{Index, Kind, word};
use std::sync::LazyLock;

pub const LEGEND: [&str; 12] = [
    "keyword",
    "type",
    "struct",
    "function",
    "parameter",
    "variable",
    "property",
    "string",
    "number",
    "comment",
    "operator",
    "enumMember",
];
const TYPES: [&str; 12] = [
    "String",
    "Int",
    "Bool",
    "Float",
    "Timestamp",
    "List",
    "User",
    "Role",
    "Mentionable",
    "Category",
    "Channel",
    "ChannelType",
];
const TOP: [&str; 6] = ["import", "component", "const", "struct", "message", "modal"];
static SCHEMA: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(dc_lang_core::SCHEMA_JSON).unwrap());
fn strings(key: &str) -> impl Iterator<Item = &'static str> {
    SCHEMA[key].as_array().unwrap().iter().filter_map(V::as_str)
}
pub fn component(name: &str) -> bool {
    SCHEMA["components"].get(name).is_some()
        || strings("buttons")
            .chain(strings("inputs"))
            .any(|s| s == name)
}
fn children(parent: &str) -> Vec<&'static str> {
    if parent == "component" {
        let mut all: Vec<_> = strings("componentParents").flat_map(children).collect();
        all.sort_unstable();
        all.dedup();
        return all;
    }
    let mut result = vec![];
    if let Some(items) = SCHEMA["components"][parent]["children"].as_array() {
        for item in items {
            match item.as_str().unwrap() {
                "button" => result.extend(strings("buttons")),
                "text_input" => result.extend(strings("inputs")),
                k => result.push(k),
            }
        }
    }
    result
}
impl<'a> Index<'a> {
    fn fields(&self, i: usize) -> Vec<&'a str> {
        let (parent, modal) = self.context(i);
        match self.s(i) {
            "rgb" => vec!["red", "green", "blue"],
            "hex" => vec!["value"],
            _ if self.prev(i) == "modal" => vec!["title", "custom_id"],
            name if self.type_of(i) == "component" => self
                .symbols
                .iter()
                .filter(|d| d.kind == Kind::Param && d.owner == name)
                .map(|d| self.s(d.id))
                .chain(self.members.iter().filter(|m| m.0 == name).map(|m| m.1))
                .collect(),
            name => component_fields(parent, name, modal).unwrap_or_default(),
        }
    }
    fn call(&self, i: usize) -> Option<usize> {
        (1..i)
            .rev()
            .find(|&j| self.s(j) == "(" && self.tokens[j].end >= i)
    }
    fn signature(&self, i: usize) -> V {
        let Some(open) = self.call(i) else {
            return V::Null;
        };
        let fields = self.fields(open - 1);
        if fields.is_empty() {
            return V::Null;
        }
        let mut active = 0;
        for j in open + 1..i {
            if self.tokens[j].parent != open {
                continue;
            }
            if self.s(j) == "," {
                active += 1
            }
            if self.s(j) == "="
                && let Some(k) = fields.iter().position(|&s| s == self.prev(j))
            {
                active = k
            }
        }
        let params: Vec<_> = fields.iter().map(|s| json!({"label":s})).collect();
        json!({"signatures":[{"label":format!("{}({})",self.prev(open),fields.join(", ")),"parameters":params}],"activeSignature":0,"activeParameter":active.min(fields.len()-1)})
    }
    fn completion(&self, text: &str, pos: usize, mut i: usize) -> V {
        if self.comments.iter().any(|r| r.start <= pos && pos <= r.end) {
            return json!([]);
        }
        let mut items = std::collections::BTreeMap::new();
        let mut add = |s: &str, k: u8, detail: &str| {
            items
                .entry(s.to_string())
                .or_insert_with(|| json!({"label":s,"kind":k,"detail":detail}));
        };
        if i > 0
            && self.tokens[i - 1].span.end == pos
            && word(self.prev(i))
            && !self.tokens[i - 1].literal
        {
            i -= 1
        }
        let inside = self
            .strings
            .iter()
            .any(|r| r.start < pos && (pos < r.end || pos == r.end && !text[..pos].ends_with('"')));
        let prefix = &text[..pos];
        let interpolation = prefix.rsplit_once('$').is_some_and(|(before, tail)| {
            before.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 0
                && tail
                    .strip_prefix('{')
                    .unwrap_or(tail)
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
        });
        if inside && !interpolation {
            return json!([]);
        }
        let (parent, modal) = self.context(i);
        let prev = self.prev(i);
        if prev == "." && i >= 2 {
            let ty = self.type_of(i - 2);
            for d in &self.symbols {
                if d.kind == Kind::Field && d.owner == ty {
                    add(self.s(d.id), 5, &d.ty)
                }
            }
            for &(owner, field, ref detail) in &self.members {
                if owner == ty {
                    add(field, 5, detail)
                }
            }
            if matches!(ty, "User" | "Role" | "Mentionable" | "Category" | "Channel") {
                for name in ["id", "mention"] {
                    add(name, 5, "String")
                }
            }
        } else if (prev == ":" || (prev == "<" && i >= 2 && self.s(i - 2) == "List")) && !inside {
            for ty in TYPES {
                add(ty, 7, "type")
            }
            for d in &self.symbols {
                if d.kind == Kind::Struct {
                    add(self.s(d.id), 22, "struct")
                }
            }
            if i >= 3 && self.s(i - 3) == "const" {
                add("Color", 7, "type")
            }
        } else if inside
            || self.call(i).is_some()
            || matches!(
                prev,
                "if" | "in" | "<" | "!" | "=" | "==" | "!=" | ">" | "<=" | ">=" | "["
            )
        {
            for (_, d) in self.visible(i) {
                add(self.s(d.id), 6, &d.ty)
            }
            if !inside {
                for k in ["true", "false", "hex", "rgb"] {
                    add(k, 14, "expression")
                }
                if let Some(open) = self.call(i) {
                    if matches!(prev, "(" | ",") {
                        let mut used = vec![];
                        let fields = self.fields(open - 1);
                        let mut start = open + 1;
                        for j in open + 1..i {
                            if self.s(j) == "," && self.tokens[j].parent == open {
                                if self.s(start + 1) == "=" {
                                    used.push(self.s(start))
                                } else if let Some(&k) = fields.get(used.len()) {
                                    used.push(k)
                                }
                                start = j + 1;
                            }
                        }
                        for key in fields {
                            if !used.contains(&key) {
                                add(key, 5, "argument")
                            }
                        }
                    }
                    if let Some(eq) = (open..i).rev().find(|&k| self.s(k) == "=") {
                        match self.prev(eq) {
                            "size" => {
                                for k in strings("sizes") {
                                    add(k, 20, "size")
                                }
                            }
                            "channel_types" => {
                                for k in SCHEMA["channels"].as_object().unwrap().keys() {
                                    add(k, 20, "channel type")
                                }
                            }
                            "file_types" => {
                                for k in ["IMAGE", "VIDEO", "AUDIO"] {
                                    add(k, 20, "file type")
                                }
                            }
                            "style" => {
                                for k in ["DEFAULT", "DANGER", "LINK"] {
                                    add(k, 20, "style")
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        } else if parent.is_empty() {
            for k in TOP {
                add(k, 14, "declaration")
            }
        } else if parent != "struct" {
            if !modal {
                for d in &self.symbols {
                    if d.kind == Kind::Template && d.ty == "component" && !d.scope.contains(&i) {
                        add(self.s(d.id), 3, "component")
                    }
                }
            }
            for k in children(parent) {
                add(k, 3, "component")
            }
            for k in ["if", "for"] {
                add(k, 14, "control flow")
            }
            if prev == "}" {
                add("else", 14, "control flow")
            }
        }
        V::Array(items.into_values().collect())
    }
    fn semantic(&self, doc: &Document) -> V {
        let mut parts = vec![];
        for (i, t) in self.tokens.iter().enumerate() {
            let kind = if t.literal {
                7
            } else if let Some(k) = t.binding {
                match self.symbols[k].kind {
                    Kind::Struct => 2,
                    Kind::Template => 3,
                    Kind::Param => 4,
                    Kind::Field => 6,
                    _ => 5,
                }
            } else if TOP.contains(&t.s)
                || t.s == "from"
                || matches!(t.s, "if" | "else" | "for" | "in" | "true" | "false")
            {
                0
            } else if TYPES.contains(&t.s) || t.s == "Color" {
                1
            } else if component(t.s) || matches!(t.s, "rgb" | "hex") {
                3
            } else if t.s.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
                8
            } else if self.prev(i) == "." || self.s(i + 1) == "=" {
                6
            } else if word(t.s) {
                if t.path { 5 } else { 11 }
            } else {
                10
            };
            parts.push((t.span.clone(), kind));
        }
        parts.extend(self.comments.iter().cloned().map(|r| (r, 9)));
        parts.sort_by_key(|(r, _)| r.start);
        let mut data = vec![];
        let (mut line, mut col) = (0, 0);
        for (r, kind) in parts {
            let mut start = r.start;
            for row in doc.text[r].split_inclusive('\n') {
                let len = row.trim_end_matches(['\r', '\n']).encode_utf16().count();
                if len > 0 {
                    let (l, c) = doc.pos(start);
                    data.extend([l - line, if l == line { c - col } else { c }, len, kind, 0]);
                    (line, col) = (l, c);
                }
                start += row.len();
            }
        }
        json!({"data":data})
    }
    fn format(&self, doc: &Document, p: &V) -> Result<V> {
        let opts = &p["options"];
        let tab = if opts["insertSpaces"].as_bool().ok_or_else(invalid)? {
            " ".repeat(
                opts["tabSize"]
                    .as_u64()
                    .filter(|n| (1..=32).contains(n))
                    .ok_or_else(invalid)? as usize,
            )
        } else {
            "\t".into()
        };
        let mut out = String::new();
        let mut depth = 0usize;
        let mut start = 0;
        let mut tokens = self.tokens.iter().peekable();
        for row in doc.text.split_inclusive('\n') {
            let trimmed = row.trim_start_matches([' ', '\t']);
            if self
                .strings
                .iter()
                .any(|r| r.start < start && start < r.end)
            {
                out.push_str(row)
            } else {
                let close = usize::from(trimmed.starts_with(['}', ')', ']']));
                if !trimmed.trim().is_empty() {
                    out.push_str(&tab.repeat(depth.saturating_sub(close).min(128)))
                }
                out.push_str(trimmed);
            }
            start += row.len();
            while let Some(t) = tokens.next_if(|t| t.span.start < start) {
                if t.literal {
                    continue;
                }
                match t.s {
                    "{" | "(" | "[" => depth += 1,
                    "}" | ")" | "]" => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
        Ok(if out == doc.text {
            json!([])
        } else {
            json!([{"range":doc.range(0..doc.text.len()),"newText":out}])
        })
    }
    fn rename(&self, doc: &Document, k: usize, new: &str, uri: &str) -> Result<V> {
        if !word(new) || !new.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(invalid());
        }
        let mut updated = doc.text.clone();
        let mut edits = vec![];
        for t in self.tokens.iter().rev().filter(|t| t.binding == Some(k)) {
            updated.replace_range(t.span.clone(), new);
            edits.push(json!({"range":doc.range(t.span.clone()),"newText":new}));
        }
        let program = compile_detailed(&updated).map_err(|d| error(-32602, d))?;
        let check = Index::new(&updated, Some(&program));
        if self
            .tokens
            .iter()
            .map(|t| t.binding)
            .ne(check.tokens.iter().map(|t| t.binding))
        {
            return Err(error(-32602, "Rename would change name resolution"));
        }
        Ok(json!({"changes":{(uri):edits}}))
    }
}
impl Document {
    fn actions(&self, idx: &Index, uri: &str, p: &V) -> Result<V> {
        let start = offset(&self.text, &p["range"]["start"])?;
        let end = offset(&self.text, &p["range"]["end"])?;
        let mut actions = vec![];
        let Err(d) = &self.program else {
            return Ok(json!([]));
        };
        if start > d.end.byte || end < d.start.byte {
            return Ok(json!([]));
        }
        let mut add = |range: std::ops::Range<usize>, replacement: &str| {
            let mut changed = self.text.clone();
            changed.replace_range(range.clone(), replacement);
            if compile_detailed(&changed).is_ok() {
                actions.push(json!({"title":format!("Use {replacement}"),"kind":"quickfix","diagnostics":self.diagnostics(),
                    "edit":{"changes":{(uri):[{"range":self.range(range),"newText":replacement}]}}}));
            }
        };
        if let Some(expected) = d
            .message
            .strip_prefix("expected ")
            .and_then(|s| s.split_once(", got ").map(|x| x.0))
            && matches!(
                expected,
                ")" | "]" | "}" | "," | ":" | "=" | ">" | "{" | "("
            )
        {
            add(d.start.byte..d.start.byte, expected);
        }
        let mut i = idx.tokens.partition_point(|t| t.span.start < d.start.byte);
        if d.message.starts_with("unknown field ") && d.end.byte > d.start.byte {
            while i + 1 < idx.tokens.len()
                && idx.tokens[i + 1].span.start < d.end.byte
                && !idx.tokens[i + 1].literal
            {
                i += 1
            }
        }
        if d.start.byte == self.text.len() {
            let mut tail = String::new();
            for t in idx
                .tokens
                .iter()
                .rev()
                .filter(|t| !t.literal && t.end == idx.tokens.len())
            {
                match t.s {
                    "{" => tail.push('}'),
                    "(" => tail.push(')'),
                    "[" => tail.push(']'),
                    _ => {}
                }
            }
            if !tail.is_empty() && tail.len() <= 96 {
                add(d.start.byte..d.start.byte, &tail)
            }
        }
        let (parent, _) = idx.context(i);
        let mut candidates = if parent.is_empty() {
            TOP.to_vec()
        } else {
            children(parent)
        };
        if let Some(open) = idx.call(i) {
            candidates.extend(idx.fields(open - 1))
        }
        if i >= 2 && idx.prev(i) == "." {
            candidates.extend(
                idx.symbols
                    .iter()
                    .filter(|d| d.kind == Kind::Field && d.owner == idx.type_of(i - 2))
                    .map(|d| idx.s(d.id)),
            );
        }
        candidates.extend(TYPES);
        candidates.extend(idx.visible(i).map(|(_, d)| idx.s(d.id)));
        if let Some(t) = idx.tokens.get(i)
            && word(t.s)
        {
            for name in candidates.into_iter().filter(|s| similar(t.s, s)).take(8) {
                add(t.span.clone(), name)
            }
        }
        actions.dedup();
        Ok(V::Array(actions))
    }
    pub fn feature(&self, m: &str, p: &V, uri: &str) -> Result<V> {
        let mut idx = Index::new(&self.text, self.program.as_ref().ok());
        if !self.entry.is_empty()
            && !matches!(
                m,
                "textDocument/documentSymbol"
                    | "textDocument/rename"
                    | "textDocument/prepareRename"
            )
        {
            idx.link(self);
        }
        let range = |i: usize| self.range(idx.tokens[i].span.clone());
        let location = |i| json!({"uri":uri,"range":range(i)});
        match m {
            "textDocument/formatting" => return idx.format(self, p),
            "textDocument/semanticTokens/full" => return Ok(idx.semantic(self)),
            "textDocument/codeAction" => return self.actions(&idx, uri, p),
            "textDocument/foldingRange" => {
                let mut folds = vec![];
                for t in &idx.tokens {
                    if !t.literal
                        && matches!(t.s, "{" | "(" | "[")
                        && let Some(last) = idx.tokens.get(t.end)
                    {
                        let (a, b) = self.pos(t.span.end);
                        let (c, d) = self.pos(last.span.start);
                        if c > a {
                            folds.push(json!({"startLine":a,"startCharacter":b,"endLine":c,"endCharacter":d}))
                        }
                    }
                }
                return Ok(V::Array(folds));
            }
            "textDocument/documentSymbol" => {
                let mut symbols = Vec::new();
                for d in &idx.symbols {
                    let kind = match d.kind {
                        Kind::Struct => 23,
                        Kind::Template => 12,
                        Kind::Const => 14,
                        Kind::Field => 8,
                        _ => 13,
                    };
                    let mut full = range(d.id);
                    if matches!(d.kind, Kind::Struct | Kind::Template) {
                        let end = if d.kind == Kind::Struct {
                            idx.tokens[d.id + 1].end
                        } else {
                            d.scope.end
                        };
                        let last = idx.tokens.get(end).map_or(self.text.len(), |t| t.span.end);
                        full = self.range(idx.tokens[d.id - 1].span.start..last);
                    }
                    symbols.push(json!({
                        "name":idx.s(d.id), "detail":d.ty, "kind":kind,
                        "range":full, "selectionRange":range(d.id)
                    }));
                }
                return Ok(V::Array(symbols));
            }
            _ => {}
        }
        let pos = offset(&self.text, &p["position"])?;
        let cursor = idx.tokens.partition_point(|t| t.span.end <= pos);
        if m == "textDocument/completion" {
            if let Some(items) = self.import_completion(pos) {
                return Ok(items);
            }
            return Ok(idx.completion(&self.text, pos, cursor));
        }
        if m == "textDocument/signatureHelp" {
            return Ok(idx.signature(cursor));
        }
        let hit = idx.at(pos);
        let binding = hit.and_then(|i| idx.tokens[i].binding);
        if m == "textDocument/definition" {
            let at = binding.map_or(pos, |k| idx.tokens[idx.symbols[k].id].span.start);
            if let Some((_, path, range)) = idx
                .targets
                .iter()
                .find(|(r, _, _)| r.start <= at && at <= r.end)
            {
                return Ok(json!({"uri":path,"range":range}));
            }
        }
        if m == "textDocument/hover"
            && let Some(i) = hit
        {
            let name = idx.s(i);
            let label = if let Some(k) = binding {
                let d = &idx.symbols[k];
                if d.kind == Kind::Template && d.ty == "component" {
                    format!("component {name}({})", idx.fields(i).join(", "))
                } else {
                    format!("{:?} {name}: {}", d.kind, d.ty)
                }
            } else if component(name) || matches!(name, "hex" | "rgb") {
                format!("{name}({})", idx.fields(i).join(", "))
            } else if TYPES.contains(&name) {
                format!("type {name}")
            } else if let Some(open) = idx.call(i)
                && idx.fields(open - 1).contains(&name)
            {
                format!("{}.{}", idx.prev(open), name)
            } else {
                return Ok(V::Null);
            };
            return Ok(json!({"contents":{"kind":"plaintext","value":label},"range":range(i)}));
        }
        let Some(k) = binding else {
            return match m {
                "textDocument/rename" => Err(invalid()),
                "textDocument/references" => Ok(json!([])),
                _ => Ok(V::Null),
            };
        };
        let id = idx.symbols[k].id;
        match m {
            "textDocument/definition" => Ok(location(id)),
            "textDocument/references" => Ok(idx
                .tokens
                .iter()
                .enumerate()
                .filter(|(i, t)| {
                    t.binding == Some(k) && (*i != id || p["context"]["includeDeclaration"] == true)
                })
                .map(|(i, _)| location(i))
                .collect()),
            "textDocument/prepareRename" if self.program.is_ok() => Ok(range(hit.unwrap())),
            "textDocument/rename" if self.program.is_ok() => {
                idx.rename(self, k, string(&p["newName"])?, uri)
            }
            "textDocument/rename" => Err(error(-32602, "Fix compilation errors before renaming")),
            _ => Ok(V::Null),
        }
    }
}
fn similar(a: &str, b: &str) -> bool {
    if a == b || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let prefix = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[prefix..], &b[prefix..]);
    if x.len() != y.len() {
        return &x[1..] == y;
    }
    x[1..] == y[1..]
        || x.len() >= 2
            && x[2..] == y[2..]
            && x.as_bytes()[0] == y.as_bytes()[1]
            && x.as_bytes()[1] == y.as_bytes()[0]
}
