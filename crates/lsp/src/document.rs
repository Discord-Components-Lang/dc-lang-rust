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
            "source":"dcl","severity":1,"code":d.code,"message":d.message,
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
