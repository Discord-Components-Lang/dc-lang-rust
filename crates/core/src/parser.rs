//! Recursive descent parser. Source slices are consumed only during compilation.
use super::*;
use lexer::string_literal::{Escape, read_escape};
use logos::Logos;
use token::Token;

/// Immutable, reusable file with shared constants and declarations.
#[derive(Default, Debug)]
pub struct Program {
    pub(crate) types: HashMap<String, Vec<(String, String)>>,
    pub(crate) constants: Obj,
    pub(crate) globals: HashMap<String, String>,
    pub(crate) dependencies: HashSet<String>,
    pub(crate) origins: HashMap<String, String>,
    pub(crate) fragments: HashMap<String, Template>,
    pub(crate) templates: HashMap<String, Template>,
}
#[derive(Debug, Clone)]
pub(crate) struct Template {
    pub modal: bool,
    pub params: Vec<Param>,
    pub body: Vec<Node>,
}
#[derive(Debug, Clone)]
pub(crate) struct Param {
    pub name: String,
    pub ty: String,
    pub default: Option<Expr>,
    pub header: bool,
}
#[derive(Debug, Clone)]
pub(crate) enum Expr {
    Lit(Value),
    Path(String),
    String(Vec<Part>),
    List(Vec<Expr>),
    Call(String, Vec<Expr>),
}
#[derive(Debug, Clone)]
pub(crate) enum Part {
    Text(String),
    Var(String),
}
#[derive(Debug, Clone)]
pub(crate) enum Node {
    If(bool, Expr, Option<(String, Expr)>, Vec<Node>, Vec<Node>),
    For(Option<String>, String, Expr, Vec<Node>, Vec<Node>),
    Invoke(usize, String, Vec<(String, Expr)>),
    Component(String, Vec<(String, Expr)>, Vec<Node>),
}
struct Parser<'s> {
    tokens: Vec<(&'s str, usize, Token)>,
    at: usize,
    focus: std::ops::Range<usize>,
    eof: usize,
    code: &'static str,
    scope: HashMap<String, String>,
    modal: bool,
    types: HashMap<String, Vec<(String, String)>>,
}
/// Parse and validate every declaration. Errors include one-based line and column.
pub fn compile(source: &str) -> Result<Program> {
    compile_detailed(source).map_err(|d| Error(d.to_string()))
}

/// Compile in memory, retaining the original error range for editor integrations.
pub fn compile_detailed(source: &str) -> std::result::Result<Program, Diagnostic> {
    compile_seed(source, 0, Program::default())
}
pub(crate) fn compile_seed(
    source: &str,
    start: usize,
    seed: Program,
) -> std::result::Result<Program, Diagnostic> {
    let mut tokens = Vec::new();
    for (t, r) in Token::lexer(source).spanned() {
        if r.start < start {
            continue;
        }
        let tok = t.map_err(|e| {
            let span = if e == token::LexerError::InvalidEscape {
                invalid_escape(source, r.clone())
            } else {
                r.clone()
            };
            Diagnostic::new(source, span, "DC001", format!("{e:?}"))
        })?;
        tokens.push((&source[r.clone()], r.start, tok));
    }
    let mut p = Parser {
        tokens,
        at: 0,
        focus: source.len()..source.len(),
        eof: source.len(),
        code: "DC003",
        scope: HashMap::new(),
        modal: false,
        types: seed.types.clone(),
    };
    p.program(seed)
        .map_err(|e| Diagnostic::new(source, p.focus, p.code, e.0))
}
fn invalid_escape(source: &str, literal: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let mut chars = source[literal.clone()].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let start = literal.end - chars.as_str().len() - 1;
            if read_escape(&mut chars).is_err() {
                return start..literal.end - chars.as_str().len();
            }
        }
    }
    literal
}
fn snake(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !s.contains("__")
        && !s.ends_with('_')
}
fn pascal(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase())
        && !s.contains('_')
        && !s
            .as_bytes()
            .windows(2)
            .any(|w| w.iter().all(u8::is_ascii_uppercase))
}
impl Expr {
    fn is_static(&self) -> bool {
        match self {
            Self::Lit(_) => true,
            Self::List(a) | Self::Call(_, a) => a.iter().all(Self::is_static),
            _ => false,
        }
    }
}
impl<'s> Parser<'s> {
    fn mark(&mut self, index: usize) {
        self.code = "DC003";
        self.focus = self
            .tokens
            .get(index)
            .map_or(self.eof..self.eof, |(s, start, _)| *start..*start + s.len());
    }
    fn peek(&self) -> &'s str {
        self.tokens.get(self.at).map_or("", |t| t.0)
    }
    fn take(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.take(s) {
            Ok(())
        } else {
            self.mark(self.at);
            self.code = "DC002";
            fail(format!("expected {s}, got {:?}", self.peek()))
        }
    }
    fn word(&mut self) -> Result<String> {
        self.mark(self.at);
        self.code = "DC002";
        let s = self.peek();
        require(
            s.starts_with(|c: char| c.is_ascii_alphabetic()),
            format!("expected name, got {s:?}"),
        )?;
        self.at += 1;
        self.code = "DC003";
        Ok(s.into())
    }
    fn variable(&mut self) -> Result<String> {
        self.mark(self.at);
        require(
            matches!(
                self.tokens.get(self.at).map(|x| &x.2),
                Some(Token::Ident | Token::Component)
            ),
            format!("reserved name {}", self.peek()),
        )?;
        let s = self.word()?;
        require(
            snake(&s) && !matches!(s.as_str(), "button" | "text_input"),
            format!("expected snake_case: {s}"),
        )?;
        Ok(s)
    }
    fn ty(&mut self, d: usize) -> Result<String> {
        require(d < 32, "type nesting limit")?;
        let mut t = self.word()?;
        if t == "List" {
            self.need("<")?;
            let inner = self.ty(d + 1)?;
            if self.peek() == ">=" {
                let x = &mut self.tokens[self.at];
                x.0 = "=";
                x.1 += 1;
                x.2 = Token::Eq;
            } else {
                self.need(">")?
            }
            t = format!("List<{inner}>");
        }
        Ok(t)
    }
    fn program(&mut self, mut out: Program) -> Result<Program> {
        let mut globals = std::mem::take(&mut out.globals);
        // Register all fields first so declarations may refer to later structs.
        let mut structures = HashMap::new();
        let mut field_types = vec![];
        for start in 0..self.tokens.len() {
            if self.tokens[start].0 != "struct" {
                continue;
            }
            self.at = start + 1;
            let name = self.word()?;
            require(pascal(&name), "expected PascalCase")?;
            require(
                !runtime::builtin(&name) && !out.types.contains_key(&name),
                "invalid structure name",
            )?;
            self.need("{")?;
            let mut fields = vec![];
            while !self.take("}") {
                let field = self.variable()?;
                require(!fields.iter().any(|(k, _)| k == &field), "duplicate field")?;
                self.need(":")?;
                let ty = self.ty(0)?;
                field_types.push((self.focus.clone(), ty.clone()));
                fields.push((field, ty));
                self.take(",");
            }
            self.types.insert(name.clone(), fields.clone());
            out.types.insert(name, fields);

            structures.insert(start, self.at);
        }
        // Report an unknown type at its own field, even through forward references.
        for (span, ty) in &field_types {
            if !self.known(ty) {
                self.focus = span.clone();
                return fail(format!("unknown type {}", runtime::inner(ty)));
            }
        }
        let mut done = HashSet::new();
        for (span, ty) in field_types {
            self.focus = span;
            out.check_type(&ty, &mut Vec::new(), &mut done)?;
        }
        let mut bodies = Vec::new();
        self.at = 0;
        while self.peek() != "" {
            self.scope = globals.clone();
            let kind = self.word()?;
            require(
                matches!(
                    kind.as_str(),
                    "component" | "message" | "modal" | "const" | "struct"
                ),
                format!("unknown declaration {kind}"),
            )?;
            let declaration = self.at;
            let name = self.word()?;
            if kind == "const" {
                require(
                    snake(&name.to_ascii_lowercase())
                        && name == name.to_ascii_uppercase()
                        && !globals.contains_key(&name)
                        && !components::enumeration(&name),
                    "invalid or duplicate constant",
                )?;
                let ty = if self.take(":") {
                    self.ty(0)?
                } else {
                    String::new()
                };
                require(
                    ty.is_empty() || ty == "Color" || self.known(&ty),
                    format!("unknown type {ty}"),
                )?;
                self.need("=")?;
                let expr = self.expr(0)?;
                let val = expr.eval(&out.constants)?;
                let ty = if ty.is_empty() {
                    runtime::infer(&val)?
                } else {
                    ty
                };
                let v = out.convert(&ty, val)?;
                globals.insert(name.clone(), if ty == "Color" { "Int".into() } else { ty });
                out.constants.insert(name, v);
                continue;
            }
            require(pascal(&name), format!("expected PascalCase: {name}"))?;
            if kind == "struct" {
                self.at = *structures
                    .get(&(self.at - 2))
                    .ok_or_else(|| Error("invalid structure".into()))?;
                continue;
            }
            self.modal = kind == "modal";
            let mut params = vec![];
            let mut used = HashSet::new();
            if self.take("(") {
                while !self.take(")") {
                    let key = self.variable()?;
                    require(used.insert(key.clone()), "duplicate parameter")?;
                    let ty = if self.take(":") {
                        self.ty(0)?
                    } else {
                        String::new()
                    };
                    require(
                        ty.is_empty() || self.known(&ty),
                        format!("unknown type {ty}"),
                    )?;
                    let header = self.modal
                        && ty.is_empty()
                        && matches!(key.as_str(), "title" | "custom_id");
                    let default = if self.take("=") {
                        Some(self.expr(0)?)
                    } else {
                        None
                    };
                    require(
                        !ty.is_empty() || default.is_some(),
                        "missing type or default",
                    )?;
                    let inferred = default
                        .as_ref()
                        .map(|x| self.expr_type(x))
                        .unwrap_or_default();
                    let ty = if ty.is_empty() { inferred } else { ty };
                    require(!ty.is_empty(), "empty list needs an explicit type")?;
                    if header {
                        require(ty == "String", "modal title and custom_id require String")?;
                    }
                    if let Some(value) = &default
                        && value.is_static()
                    {
                        out.convert(&ty, value.eval(&out.constants)?)?;
                    }
                    if kind == "component"
                        && let Some(x) = &default
                    {
                        require(self.accepts(&ty, x), format!("expected {ty} for {key}"))?;
                    }
                    if !header {
                        self.scope.insert(key.clone(), ty.clone());
                    }
                    params.push(Param {
                        name: key,
                        ty,
                        default,
                        header,
                    });
                    if !self.take(",") {
                        self.need(")")?;
                        break;
                    }
                }
            }
            self.mark(declaration);
            require(!out.fragments.contains_key(&name), "duplicate component")?;
            let table = if kind == "component" {
                require(
                    !out.templates.contains_key(&name)
                        && !out.types.contains_key(&name)
                        && !runtime::builtin(&name),
                    "invalid or duplicate component",
                )?;
                &mut out.fragments
            } else {
                &mut out.templates
            };
            require(!table.contains_key(&name), "duplicate template")?;
            table.insert(
                name.clone(),
                Template {
                    modal: self.modal,
                    params,
                    body: vec![],
                },
            );
            // Save lexical scope and parse bodies once all signatures are known.
            bodies.push((
                declaration,
                kind,
                name,
                self.at,
                std::mem::take(&mut self.scope),
            ));
            self.need("{")?;
            let mut depth = 1;
            while depth > 0 {
                match self.peek() {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    "" => {
                        self.need("}")?;
                        unreachable!()
                    }
                    _ => {}
                }
                self.at += 1;
            }
        }
        self.mark(self.at);
        require(
            !self.tokens.is_empty() || !out.origins.is_empty(),
            "no templates",
        )?;
        out.globals = globals;
        for (decl, kind, name, start, scope) in bodies {
            self.scope = scope;
            self.at = start;
            self.modal = kind == "modal";
            if kind == "component" {
                self.mark(decl);
                require(
                    !out.constants.contains_key(&name),
                    "component conflicts with constant",
                )?;
            }
            let body = self.block(&kind, 0, &out.fragments)?;
            self.mark(decl);
            require(!body.is_empty(), "empty template")?;
            let table = if kind == "component" {
                &mut out.fragments
            } else {
                &mut out.templates
            };
            table.get_mut(&name).unwrap().body = body;
        }
        if out.fragments.is_empty() {
            return Ok(out);
        }
        let mut cache = HashMap::new();
        for t in out.fragments.values() {
            self.validate(&out, &t.body, "component", 0, &mut cache)?;
        }
        for t in out.templates.values().filter(|t| !t.modal) {
            self.validate(&out, &t.body, "message", 0, &mut cache)?;
        }
        Ok(out)
    }
    // Cache expanded height per parent. None marks a call on the current DFS path.
    fn validate(
        &mut self,
        program: &Program,
        nodes: &[Node],
        parent: &str,
        depth: usize,
        cache: &mut HashMap<(String, String), Option<usize>>,
    ) -> Result<usize> {
        let mut height = 0;
        for node in nodes {
            require(depth < 48, "component expansion depth exceeded")?;
            let below = match node {
                Node::Invoke(at, name, _) => {
                    self.mark(*at);
                    let key = (name.clone(), parent.to_owned());
                    match cache.get(&key) {
                        Some(None) => return fail(format!("recursive component {name}")),
                        Some(Some(h)) => *h,
                        None => {
                            cache.insert(key.clone(), None);
                            let h = self.validate(
                                program,
                                &program.fragments[name].body,
                                parent,
                                depth + 1,
                                cache,
                            )?;
                            cache.insert(key, Some(h));
                            h
                        }
                    }
                }
                Node::Component(name, _, body) => {
                    components::fields(parent, name, false)?;
                    self.validate(program, body, name, depth + 1, cache)?
                }
                Node::If(_, _, _, a, b) | Node::For(_, _, _, a, b) => self
                    .validate(program, a, parent, depth + 1, cache)?
                    .max(self.validate(program, b, parent, depth + 1, cache)?),
            };
            height = height.max(1 + below);
            require(depth + height <= 48, "component expansion depth exceeded")?;
        }
        Ok(height)
    }
    fn accepts(&self, ty: &str, x: &Expr) -> bool {
        if let Expr::List(xs) = x {
            return ty
                .strip_prefix("List<")
                .and_then(|s| s.strip_suffix('>'))
                .is_some_and(|item| xs.iter().all(|v| self.accepts(item, v)));
        }
        let actual = self.expr_type(x);
        ty == actual
            || matches!(
                (ty, actual.as_str()),
                ("Float" | "Timestamp", "Int") | ("ChannelType", "String")
            )
            || runtime::entity(ty) && matches!(actual.as_str(), "String" | "Int")
    }
    fn invoke(
        &mut self,
        at: usize,
        name: String,
        fragments: &HashMap<String, Template>,
    ) -> Result<Node> {
        require(!self.modal, "component calls forbidden in modal")?;
        let t = fragments
            .get(&name)
            .ok_or_else(|| Error(format!("unknown component {name}")))?;
        self.need("(")?;
        let mut named = false;
        let mut args = vec![];
        let mut used = HashSet::new();
        while !self.take(")") {
            self.mark(self.at);
            let param = if self.tokens.get(self.at + 1).is_some_and(|t| t.0 == "=") {
                named = true;
                let key = self.word()?;
                self.need("=")?;
                t.params
                    .iter()
                    .find(|p| p.name == key)
                    .ok_or_else(|| Error(format!("unknown argument {name}.{key}")))?
            } else {
                require(!named, "unexpected positional argument")?;
                t.params
                    .get(args.len())
                    .ok_or_else(|| Error(format!("too many arguments for {name}")))?
            };
            require(
                used.insert(&param.name),
                format!("duplicate argument {name}.{}", param.name),
            )?;
            let start = self.at;
            let x = self.expr(0)?;
            self.mark(start);
            require(
                self.accepts(&param.ty, &x),
                format!("{name}.{} expects {}", param.name, param.ty),
            )?;
            args.push((param.name.clone(), x));
            if !self.take(",") {
                self.need(")")?;
                break;
            }
        }
        self.mark(at);
        for p in &t.params {
            require(
                p.default.is_some() || used.contains(&p.name),
                format!("missing argument {name}.{}", p.name),
            )?;
        }
        Ok(Node::Invoke(at, name, args))
    }
    fn known(&self, t: &str) -> bool {
        let t = runtime::inner(t);
        (runtime::builtin(t) && t != "Color" && t != "List") || self.types.contains_key(t)
    }
    fn path_type(&self, path: &str) -> Result<String> {
        require(!path.starts_with('#'), "invalid name")?;
        let mut parts = path.split('.');
        let root = parts.next().unwrap();
        let mut ty = self
            .scope
            .get(root)
            .ok_or_else(|| Error(format!("unknown variable {root}")))?
            .clone();
        for key in parts {
            if runtime::entity(&ty) && matches!(key, "id" | "mention") {
                ty = "String".into();
                continue;
            }
            ty = self
                .types
                .get(&ty)
                .and_then(|f| f.iter().find(|(k, _)| k == key))
                .map(|(_, t)| t.clone())
                .ok_or_else(|| Error(format!("unknown field {path}")))?;
        }
        Ok(ty)
    }
    fn expr_type(&self, x: &Expr) -> String {
        match x {
            Expr::Path(p) => self.path_type(p).unwrap_or_default(),
            Expr::Lit(v) => runtime::infer(v).unwrap_or_default(),
            Expr::Call(..) => "Int".into(),
            Expr::String(_) => "String".into(),
            Expr::List(xs) => xs
                .first()
                .map(|x| format!("List<{}>", self.expr_type(x)))
                .unwrap_or_default(),
        }
    }
    fn text(&self, raw: &str, focus: &mut std::ops::Range<usize>) -> Result<Expr> {
        // Normalization removes indentation and CRs, but never a dollar.
        let (literal, base, _) = &self.tokens[self.at];
        let mut dollars = literal.match_indices('$');
        let mut chars = raw.chars();
        let mut buf = String::new();
        let mut parts = vec![];
        while let Some(c) = chars.next() {
            if c == '\\' {
                match read_escape(&mut chars).map_err(|_| Error("invalid escape".into()))? {
                    Escape::Char(v) => buf.push(v),
                    Escape::Dollar => {
                        dollars.next();
                        buf.push('$');
                    }
                }
                continue;
            }
            if c != '$' {
                buf.push(c);
                continue;
            }
            let (offset, _) = dollars.next().expect("dollar in original string");
            let start = base + offset;
            *focus = start..start + 1;
            let mut path = String::new();
            if chars.as_str().starts_with('{') {
                chars.next();
                let (p, tail) = chars
                    .as_str()
                    .split_once('}')
                    .ok_or_else(|| Error("unterminated interpolation".into()))?;
                *focus = start..start + literal[offset..].find('}').unwrap() + 1;
                path = p.into();
                chars = tail.chars();
            } else if chars
                .as_str()
                .starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
            {
                while chars
                    .as_str()
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                {
                    path.push(chars.next().unwrap())
                }
                focus.end += path.len();
            } else {
                require(
                    !chars.as_str().starts_with(char::is_alphabetic),
                    "non-ASCII interpolation name",
                )?;
                buf.push('$');
                continue;
            }
            let ty = self.path_type(&path)?;
            require(
                !ty.starts_with("List<") && !self.types.contains_key(&ty),
                "interpolation requires scalar",
            )?;
            if !buf.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut buf)))
            }
            parts.push(Part::Var(path));
        }
        if parts.is_empty() {
            return Ok(Expr::Lit(Value::String(buf)));
        }
        if !buf.is_empty() {
            parts.push(Part::Text(buf))
        }
        Ok(Expr::String(parts))
    }
    fn sequence(&mut self, end: &str, d: usize) -> Result<Vec<Expr>> {
        let mut v = vec![];
        while !self.take(end) {
            v.push(self.expr(d + 1)?);
            if !self.take(",") {
                self.need(end)?;
                break;
            }
        }
        Ok(v)
    }
    fn expr(&mut self, d: usize) -> Result<Expr> {
        self.mark(self.at);
        require(d < 48, "expression nesting limit")?;
        if self.take("[") {
            return Ok(Expr::List(self.sequence("]", d)?));
        }
        let Some((_, _, tok)) = self.tokens.get(self.at) else {
            self.code = "DC002";
            return fail("expected value");
        };
        let val = match tok {
            Token::StringValue(s) => {
                let mut span = self.focus.clone();
                let result = self.text(s, &mut span);
                if result.is_err() {
                    self.focus = span;
                }
                result?
            }
            Token::IntValue(n) => Expr::Lit(serde_json::to_value(n)?),
            Token::FloatValue(n) => Expr::Lit(json!(n)),
            Token::BoolValue(b) => Expr::Lit(json!(b)),
            _ => {
                let function = self.at;
                let mut name = self.word()?;
                if self.take("(") {
                    let args = self.sequence(")", d)?;
                    self.mark(function);
                    require(
                        matches!((name.as_str(), args.len()), ("hex", 1) | ("rgb", 3)),
                        format!("invalid function {name}"),
                    )?;
                    let call = Expr::Call(name, args);
                    if call.is_static() {
                        return Ok(Expr::Lit(call.eval(&Obj::new())?));
                    }
                    return Ok(call);
                }
                if components::enumeration(&name) {
                    return Ok(Expr::Lit(Value::String(name)));
                }
                self.path_type(&name)?;
                while self.take(".") {
                    name.push('.');
                    name.push_str(&self.variable()?);
                    self.path_type(&name)?;
                }
                return Ok(Expr::Path(name));
            }
        };
        self.at += 1;
        Ok(val)
    }
    fn block(
        &mut self,
        parent: &str,
        d: usize,
        fragments: &HashMap<String, Template>,
    ) -> Result<Vec<Node>> {
        require(d < 48, "block nesting limit")?;
        self.need("{")?;
        let mut nodes = vec![];
        while !self.take("}") {
            if self.take("if") {
                let neg = self.take("!");
                let x = self.expr(0)?;
                let cmp = if matches!(self.peek(), "==" | "!=" | ">" | "<" | ">=" | "<=") {
                    let op = self.peek();
                    self.at += 1;
                    let rhs = self.expr(0)?;
                    let a = self.expr_type(&x);
                    let b = self.expr_type(&rhs);
                    let numeric = |s: &str| matches!(s, "Int" | "Float" | "Timestamp" | "Color");
                    require(
                        numeric(&a) && numeric(&b)
                            || a == b
                                && matches!(a.as_str(), "String" | "Bool")
                                && matches!(op, "==" | "!="),
                        "incompatible comparison",
                    )?;
                    Some((op.into(), rhs))
                } else {
                    require(self.expr_type(&x) == "Bool", "if requires Bool")?;
                    None
                };
                let yes = self.block(parent, d + 1, fragments)?;
                let no = if self.take("else") {
                    self.block(parent, d + 1, fragments)?
                } else {
                    vec![]
                };
                nodes.push(Node::If(neg, x, cmp, yes, no));
                continue;
            }
            if self.take("for") {
                let first = self.variable()?;
                let (idx, key) = if self.take(",") {
                    (Some(first), self.variable()?)
                } else {
                    (None, first)
                };
                self.need("in")?;
                let xs = self.expr(0)?;
                let ty = self.expr_type(&xs);
                let elem = ty
                    .strip_prefix("List<")
                    .and_then(|t| t.strip_suffix('>'))
                    .ok_or_else(|| Error("for requires typed list".into()))?;
                let saved = self.scope.clone();
                if let Some(i) = &idx {
                    require(i != &key, "duplicate loop variable")?;
                    self.scope.insert(i.clone(), "Int".into());
                }
                self.scope.insert(key.clone(), elem.into());
                let yes = self.block(parent, d + 1, fragments)?;
                self.scope = saved;
                let no = if self.take("else") {
                    self.block(parent, d + 1, fragments)?
                } else {
                    vec![]
                };
                nodes.push(Node::For(idx, key, xs, yes, no));
                continue;
            }
            let component = self.at;
            let kind = self.word()?;
            if pascal(&kind) {
                nodes.push(self.invoke(component, kind, fragments)?);
                continue;
            }
            let fields = components::fields(parent, &kind, self.modal)?;
            let mut args = vec![];
            let mut named = false;
            let parens = self.take("(");
            if parens {
                while !self.take(")") {
                    self.mark(self.at);
                    let key = if self.tokens.get(self.at + 1).is_some_and(|t| t.0 == "=") {
                        named = true;
                        let k = self.word()?;
                        self.need("=")?;
                        k
                    } else {
                        require(!named && args.len() < 2, "unexpected positional argument")?;
                        fields
                            .get(args.len())
                            .ok_or_else(|| Error("too many arguments".into()))?
                            .to_string()
                    };
                    require(
                        fields.contains(&key.as_str()) && !args.iter().any(|(k, _)| k == &key),
                        format!("invalid or duplicate {kind}.{key}"),
                    )?;
                    let arg = self.at;
                    let val = self.expr(0)?;
                    self.mark(arg);
                    components::check_arg(&kind, &key, &self.expr_type(&val))?;
                    args.push((key, val));
                    if !self.take(",") {
                        self.need(")")?;
                        break;
                    }
                }
            }
            let children = if self.peek() == "{" {
                require(
                    !components::schema(&kind).unwrap().2.is_empty(),
                    format!("{kind} cannot contain a block"),
                )?;
                self.block(&kind, d + 1, fragments)?
            } else {
                require(parens, "expected block or arguments")?;
                vec![]
            };
            self.mark(component);
            components::required(&kind, &args, !children.is_empty())?;
            nodes.push(Node::Component(kind, args, children));
        }
        Ok(nodes)
    }
}
