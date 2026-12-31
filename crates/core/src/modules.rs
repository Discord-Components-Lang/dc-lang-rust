//! Module linking keeps every dependency's lexical bindings intact.
use super::*;
use std::{ops::Range, path::Path};

/// Resolve a portable relative module path without accessing a filesystem.
pub fn resolve_module(entry: &str, path: &str) -> Result<String> {
    require(
        path.ends_with(".dc")
            && !path.starts_with('/')
            && !path.contains(['\\', ':', '\0', '\r', '\n', '$', '"']),
        "expected relative .dc path",
    )?;
    let mut parts: Vec<_> = entry.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." => (),
            ".." => require(parts.pop().is_some(), "outside project root")?,
            "" => return fail("empty path segment"),
            _ => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

/// A header directive with source byte ranges.
#[derive(Debug)]
pub struct Import {
    /// Explicit names in source order.
    pub names: Vec<(String, Range<usize>)>,
    /// Literal module path.
    pub path: String,
    /// Quoted path range.
    pub span: Range<usize>,
}
/// Read just the header so editor tooling works with incomplete bodies.
pub fn imports(source: &str) -> std::result::Result<Vec<Import>, Diagnostic> {
    let mut tokens = token_ranges(source).peekable();
    let mut result = vec![];
    while tokens
        .peek()
        .is_some_and(|r| &source[r.clone()] == "import")
    {
        tokens.next();
        let mut take = |expected: &str| {
            let r = tokens.next().unwrap_or(source.len()..source.len());
            let s = &source[r.clone()];
            if match expected {
                "name" => s.starts_with(|c: char| c.is_ascii_uppercase()),
                "path" => s.len() > 2 && s.starts_with('"') && s.ends_with('"'),
                _ => s == expected,
            } {
                Ok((s, r))
            } else {
                Err(Diagnostic::new(
                    source,
                    r,
                    "DC002",
                    format!("expected {expected} in import"),
                ))
            }
        };
        take("{")?;
        let mut names = vec![];
        loop {
            let (s, r) = take("name")?;
            names.push((s.to_owned(), r));
            if let Err(e) = take(",") {
                if &source[e.start.byte..e.end.byte] == "}" {
                    break;
                }
                return Err(e);
            }
        }
        take("from")?;
        let (s, span) = take("path")?;
        result.push(Import {
            names,
            path: s[1..s.len() - 1].into(),
            span,
        });
    }
    Ok(result)
}

/// Compile a virtual project. Only reachable files are requested.
pub fn compile_project(
    entry: &str,
    files: &HashMap<String, String>,
) -> std::result::Result<Program, Diagnostic> {
    compile_with(entry, |path| {
        files
            .get(path)
            .cloned()
            .ok_or_else(|| Error(format!("missing module {path}")))
    })
}

/// Read a project-relative source, rejecting escapes through symlinks.
pub fn read_module(root: &Path, path: &str) -> Result<String> {
    require(resolve_module("", path)? == path, "invalid module key")?;
    let root = root.canonicalize()?;
    let file = root.join(path).canonicalize()?;
    require(
        file.starts_with(root) && file.is_file(),
        "file outside template directory",
    )?;
    Ok(std::fs::read_to_string(file)?)
}
/// Compile an entry relative to a filesystem root.
pub fn compile_file(root: &Path, entry: &str) -> std::result::Result<Program, Diagnostic> {
    compile_with(entry, |path| read_module(root, path))
}

/// Resolve a module graph through a caller-supplied source.
pub fn compile_with(
    entry: &str,
    mut read: impl FnMut(&str) -> Result<String>,
) -> std::result::Result<Program, Diagnostic> {
    let entry = resolve_module("", entry).map_err(|e| Diagnostic::new("", 0..0, "DC004", e.0))?;
    let mut cache = HashMap::new();
    visit(&entry, &mut read, &mut vec![], &mut cache).map_err(|mut d| {
        d.file = Some(entry.clone());
        d.message = format!("{entry}: {}", d.message);
        d
    })?;
    Ok(cache.remove(&entry).unwrap())
}
type Checked<T> = std::result::Result<T, Diagnostic>;
fn visit(
    file: &str,
    read: &mut dyn FnMut(&str) -> Result<String>,
    stack: &mut Vec<String>,
    cache: &mut HashMap<String, Program>,
) -> Checked<()> {
    let source =
        read(file).map_err(|e| Diagnostic::new("", 0..0, "DC004", format!("{file}: {e}")))?;
    stack.push(file.into());
    let header = imports(&source)?;
    let start = header.last().map_or(0, |i| i.span.end);
    let error = |span, msg| Diagnostic::new(&source, span, "DC004", msg);
    let mut visible = HashMap::new();
    let mut deps = vec![];
    for import in header {
        let span = import.span;
        let path = resolve_module(file, &import.path).map_err(|e| error(span.clone(), e.0))?;
        if stack.contains(&path)
            || stack.len() >= 32
            || (!cache.contains_key(&path) && cache.len() + stack.len() >= 256)
        {
            return Err(error(span, format!("import cycle or module limit: {path}")));
        }
        if !cache.contains_key(&path) {
            visit(&path, read, stack, cache).map_err(|mut d| {
                let mut outer = error(span.clone(), format!("{path}:{d}"));
                d.file = Some(path.clone());
                outer.cause = Some(Box::new(d));
                outer
            })?;
        }
        let dep = &cache[&path];
        for (name, r) in import.names {
            if dep.templates.contains_key(&name) {
                return Err(error(r, format!("cannot import message or modal {name}")));
            }
            if dep.origins.get(&name) != Some(&format!("{}#{name}", path)) {
                return Err(error(
                    r,
                    format!("unknown or re-exported symbol {name} in {path}"),
                ));
            }
            if visible.insert(name.clone(), path.clone()).is_some() {
                return Err(error(r, format!("duplicate import {name}")));
            }
        }
        if !deps.contains(&path) {
            deps.push(path)
        }
    }
    // A one-letter name may be both PascalCase and an uppercase constant.
    let mut tokens = token_ranges(&source)
        .filter(|r| r.start >= start)
        .peekable();
    while let Some(r) = tokens.next() {
        if matches!(
            &source[r],
            "component" | "struct" | "message" | "modal" | "const"
        ) && let Some(n) = tokens.peek()
        {
            let name = &source[n.clone()];
            if visible.contains_key(name) {
                return Err(error(n.clone(), format!("import conflicts with {name}")));
            }
        }
    }
    let mut seed = Program::default();
    for path in deps {
        seed.link(&cache[&path], &visible);
        seed.dependencies
            .extend(cache[&path].dependencies.iter().cloned());
        seed.dependencies.insert(path);
    }
    let mut program = compile_seed(&source, start, seed)?;
    for name in program
        .types
        .keys()
        .chain(program.fragments.keys())
        .chain(program.constants.keys())
    {
        if !program.origins.contains_key(name) {
            if program.types.contains_key(name)
                && (program.constants.contains_key(name) || program.templates.contains_key(name))
                || program.constants.contains_key(name) && program.templates.contains_key(name)
            {
                return Err(error(start..start, format!("ambiguous declaration {name}")));
            }
            program
                .origins
                .insert(name.clone(), format!("{file}#{name}"));
        }
    }
    cache.insert(file.into(), program);
    stack.pop();
    Ok(())
}

// Rebind references in already checked ASTs, never in source text or literals.
// The same declaration reached through two edges gets the same internal key.
struct Names(HashMap<String, String>);
impl Names {
    fn name(&self, s: &mut String) {
        if let Some(new) = self.0.get(s) {
            s.clone_from(new)
        }
    }
    fn ty(&self, s: &mut String) {
        let t = runtime::inner(s);
        if let Some(new) = self.0.get(t) {
            let offset = (s.len() - t.len()) / "List<>".len() * "List<".len();
            s.replace_range(offset..offset + t.len(), new)
        }
    }
    fn path(&self, s: &mut String) {
        let root = s.split('.').next().unwrap();
        if let Some(new) = self.0.get(root) {
            s.replace_range(..root.len(), new)
        }
    }
    fn expr(&self, x: &mut Expr) {
        match x {
            Expr::Path(p) => self.path(p),
            Expr::String(parts) => {
                for part in parts {
                    if let Part::Var(p) = part {
                        self.path(p)
                    }
                }
            }
            Expr::List(xs) | Expr::Call(_, xs) => {
                for x in xs {
                    self.expr(x)
                }
            }
            Expr::Lit(_) => (),
        }
    }
    fn nodes(&self, nodes: &mut [Node]) {
        for n in nodes {
            match n {
                Node::If(_, x, test, a, b) => {
                    self.expr(x);
                    if let Some((_, v)) = test {
                        self.expr(v)
                    }
                    self.nodes(a);
                    self.nodes(b)
                }
                Node::For(_, _, x, a, b) => {
                    self.expr(x);
                    self.nodes(a);
                    self.nodes(b)
                }
                Node::Invoke(_, name, args) => {
                    self.name(name);
                    for (_, x) in args {
                        self.expr(x)
                    }
                }
                Node::Component(_, args, body) => {
                    for (_, x) in args {
                        self.expr(x)
                    }
                    self.nodes(body)
                }
            }
        }
    }
}
impl Program {
    /// Whether this program directly or indirectly imports a project-relative file.
    pub fn depends_on(&self, path: &str) -> bool {
        self.dependencies.contains(path)
    }

    fn link(&mut self, dep: &Program, visible: &HashMap<String, String>) {
        let names = Names(
            dep.origins
                .iter()
                .map(|(old, id)| {
                    let (file, name) = id.rsplit_once('#').unwrap();
                    let key = if visible.get(name).is_some_and(|v| v == file) {
                        name.into()
                    } else {
                        format!("#{}", id.replace('%', "%25").replace('.', "%2E"))
                    };
                    (old.clone(), key)
                })
                .collect(),
        );
        for (old, key) in &names.0 {
            if self.origins.contains_key(key) {
                continue;
            }
            self.origins.insert(key.clone(), dep.origins[old].clone());
            if let Some(fields) = dep.types.get(old) {
                let mut fields = fields.clone();
                for (_, ty) in &mut fields {
                    names.ty(ty)
                }
                self.types.insert(key.clone(), fields);
            }
            if let Some(value) = dep.constants.get(old) {
                let mut ty = dep.globals[old].clone();
                names.ty(&mut ty);
                self.globals.insert(key.clone(), ty);
                self.constants.insert(key.clone(), value.clone());
            }
            if let Some(t) = dep.fragments.get(old) {
                let mut t = t.clone();
                for p in &mut t.params {
                    names.ty(&mut p.ty);
                    if let Some(x) = &mut p.default {
                        names.expr(x)
                    }
                }
                names.nodes(&mut t.body);
                self.fragments.insert(key.clone(), t);
            }
        }
    }
}

/// Immutable inputs of a successful filesystem compilation.
#[derive(Default, Debug)]
pub struct Sources(HashMap<String, String>);
impl Sources {
    /// Compare all reachable inputs, including symlink targets, by content.
    pub fn unchanged(&self, root: &Path) -> bool {
        !self.0.is_empty()
            && self
                .0
                .iter()
                .all(|(path, text)| read_module(root, path).as_ref().ok() == Some(text))
    }
    /// Compile and capture the exact inputs used by the parser.
    pub fn load(root: &Path, entry: &str) -> Checked<(Self, Program)> {
        let mut files = Self::default();
        let program = compile_with(entry, |path| {
            let text = read_module(root, path)?;
            files.0.insert(path.into(), text.clone());
            Ok(text)
        })?;
        Ok((files, program))
    }
}
