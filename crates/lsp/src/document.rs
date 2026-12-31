use super::*;
use dc_lang_core::{Diagnostic, Program, compile_detailed};
use std::ops::Range;

pub fn offset(text: &str, pos: &V) -> Result<usize> {
    let line = pos["line"].as_u64().ok_or_else(invalid)? as usize;
    let mut remaining = pos["character"].as_u64().ok_or_else(invalid)? as usize;
    let start = if line == 0 {
        0
    } else {
        text.match_indices('\n')
            .nth(line - 1)
            .ok_or_else(invalid)?
            .0
            + 1
    };
    let row = text[start..]
        .split('\n')
        .next()
        .unwrap()
        .trim_end_matches('\r');
    for (i, c) in row.char_indices() {
        if remaining == 0 {
            return Ok(start + i);
        }
        remaining = remaining.checked_sub(c.len_utf16()).ok_or_else(invalid)?;
    }
    if remaining != 0 {
        return Err(invalid());
    }
    Ok(start + row.len())
}
pub struct Document {
    pub text: String,
    pub version: i32,
    pub program: std::result::Result<Program, Diagnostic>,
    pub entry: String,
    pub files: Files,
    lines: Vec<usize>,
}
impl Document {
    pub fn new(text: String, version: i32) -> Self {
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            program: compile_detailed(&text),
            text,
            version,
            entry: String::new(),
            files: Default::default(),
            lines,
        }
    }
    pub fn pos(&self, i: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|&n| n <= i) - 1;
        (
            line,
            self.text[self.lines[line]..i]
                .trim_end_matches('\r')
                .encode_utf16()
                .count(),
        )
    }
    pub fn range(&self, r: Range<usize>) -> V {
        let position = |i| {
            let (line, character) = self.pos(i);
            json!({"line":line,"character":character})
        };
        json!({"start":position(r.start),"end":position(r.end)})
    }
    pub fn diagnostics(&self) -> Vec<V> {
        let Err(d) = &self.program else { return vec![] };
        vec![json!({
            "source":"dcl","data":d,"severity":1,"code":d.code,"message":d.message,
            "range":{
                "start":{"line":d.start.line,"character":d.start.character},
                "end":{"line":d.end.line,"character":d.end.character}
            }
        })]
    }
    pub fn extension(&self, m: &str, p: &V) -> Result<V> {
        let program = self.program.as_ref().map_err(|d| {
            json!({"code":-32010,"message":d.to_string(),
                   "data":{"version":self.version,"diagnostics":self.diagnostics()}})
        })?;
        let mut out = json!({"version":self.version});
        if m == "dcl/templates" {
            let mut names: Vec<_> = program.names().collect();
            names.sort_unstable();
            out["templates"] = names
                .into_iter()
                .map(|name| json!({"name":name,"kind":program.signature(name).unwrap().0}))
                .collect();
            return Ok(out);
        }
        let name = string(&p["template"])?;
        let (kind, parameters) = program
            .signature(name)
            .ok_or_else(|| error(-32602, format!("Unknown template {name}")))?;
        out["template"] = json!(name);
        out["kind"] = json!(kind);
        if m == "dcl/parameters" {
            out["parameters"] = json!(parameters);
            out["structures"] = json!({});
            for (name, fields) in program.structures() {
                out["structures"][name] = fields
                    .iter()
                    .map(|(field, ty)| json!({"name":field,"type":ty}))
                    .collect();
            }
        } else {
            let payload = program
                .render(name, &p["args"])
                .map_err(|e| error(-32011, e))?;
            if m == "dcl/exportJson" {
                out["json"] = json!(serde_json::to_string_pretty(&payload).unwrap())
            } else {
                out["payload"] = payload
            }
        }
        Ok(out)
    }
}

pub type Files = std::sync::Arc<std::collections::HashMap<String, String>>;
impl Document {
    pub fn project(&mut self, entry: String, files: Files) {
        self.entry = entry;
        self.files = files;
        if self.text.trim_start().starts_with("import") {
            self.program = dc_lang_core::compile_with(&self.entry, |path| {
                if path == self.entry {
                    Ok(self.text.clone())
                } else {
                    self.files
                        .get(path)
                        .cloned()
                        .ok_or_else(|| dc_lang_core::Error(format!("missing module {path}")))
                }
            });
        }
    }

    fn relative(&self, path: &str) -> String {
        let mut dir: Vec<_> = self.entry.split('/').collect();
        dir.pop();
        let target: Vec<_> = path.split('/').collect();
        let common = dir.iter().zip(&target).take_while(|(a, b)| a == b).count();
        let prefix = if common == dir.len() {
            "./".into()
        } else {
            "../".repeat(dir.len() - common)
        };
        prefix + &target[common..].join("/")
    }

    // Work from the prefix even when the compiler has no closing string token yet.
    pub fn import_completion(&self, pos: usize) -> Option<V> {
        let before = &self.text[..pos];
        let (prefix, tail) = before.rsplit_once("import")?;
        if !prefix.trim_end().is_empty() && !prefix.trim_end().ends_with('"') {
            return None;
        }
        let list = tail.trim_start().strip_prefix('{')?;
        let mut items = std::collections::BTreeMap::new();
        if let Some((_, after)) = list.split_once('}') {
            let typed = after
                .trim_start()
                .strip_prefix("from")?
                .trim_start()
                .strip_prefix('"')?;
            if typed.contains(['"', '\n']) {
                return None;
            }
            let end = self.text[pos..].find(['"', '\n']).map_or(pos, |i| pos + i);
            let range = self.range(pos - typed.len()..end);
            for path in self
                .files
                .keys()
                .filter(|p| **p != self.entry && p.ends_with(".dc"))
            {
                let label = self.relative(path);
                let label = if !typed.is_empty() && !typed.starts_with('.') {
                    label.trim_start_matches("./")
                } else {
                    &label
                };
                if label.starts_with(typed) {
                    let close = if self.text[end..].starts_with('"') {
                        ""
                    } else {
                        "\""
                    };
                    items.insert(label.to_owned(),json!({"label":label,"kind":17,"detail":"module","textEdit":{"range":range,"newText":format!("{label}{close}")}}));
                }
            }
        } else {
            let suffix = &self.text[pos..];
            let selected = suffix
                .split_once('}')
                .and_then(|(_, s)| s.trim_start().strip_prefix("from"))
                .and_then(|s| s.trim_start().strip_prefix('"'))
                .and_then(|s| s.split_once('"'));
            let target = match selected {
                Some((path, _)) => match dc_lang_core::resolve_module(&self.entry, path) {
                    Ok(path) => Some(path),
                    Err(_) => return Some(json!([])),
                },
                None => None,
            };
            for (file, text) in self.files.iter() {
                if *file == self.entry || target.as_ref().is_some_and(|t| t != file) {
                    continue;
                }
                let idx = index::Index::new(text, None);
                for (name, kind, _) in idx.exports() {
                    if list.split(',').any(|s| s.trim() == name) {
                        continue;
                    }
                    items.insert(
                        format!("{name}@{file}"),
                        json!({"label":name,"kind":kind,"detail":file}),
                    );
                }
            }
        }
        Some(V::Array(items.into_values().collect()))
    }
}
