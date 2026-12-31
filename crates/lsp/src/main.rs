//! Single-threaded stdio server. A request always sees all earlier edits.
mod document;
mod features;
mod index;
mod workspace;
use document::{Document, offset};
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, V>;
fn error(code: i32, message: impl ToString) -> V {
    json!({"code":code,"message":message.to_string()})
}
fn invalid() -> V {
    error(-32602, "Invalid parameters or position")
}
fn string(v: &V) -> Result<&str> {
    v.as_str().ok_or_else(invalid)
}
fn uri(p: &V) -> Result<&str> {
    let uri = string(&p["textDocument"]["uri"])?;
    if !uri
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty())
    {
        return Err(invalid());
    }
    Ok(uri)
}
fn version(p: &V) -> Result<i32> {
    p["textDocument"]["version"]
        .as_i64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(invalid)
}

#[derive(Default)]
struct Server {
    workspace: workspace::Workspace,
    pending: Vec<V>,
    initialized: bool,
    shutdown: bool,
    docs: HashMap<String, Document>,
}
impl Server {
    fn request(&mut self, m: &str, p: &V) -> Result<V> {
        if self.shutdown {
            return Err(error(-32600, "Server shut down"));
        }
        if m == "initialize" {
            if self.initialized {
                return Err(error(-32600, "Already initialized"));
            }
            if !p.is_object() {
                return Err(invalid());
            }
            self.initialized = true;
            self.workspace.roots = workspace::roots(p);
            self.workspace.refresh();
            return Ok(
                json!({"serverInfo":{"name":"dcl-lsp","version":env!("CARGO_PKG_VERSION")},"capabilities":{
                    "positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":2},
                    "completionProvider":{"triggerCharacters":["/","\"",".","$","{","(",",",":","="]},
                    "hoverProvider":true,"signatureHelpProvider":{"triggerCharacters":["(",",","="]},
                    "definitionProvider":true,"referencesProvider":true,"renameProvider":{"prepareProvider":true},
                    "documentFormattingProvider":true,"semanticTokensProvider":{"legend":{"tokenTypes":features::LEGEND,"tokenModifiers":[]},"full":true},
                    "codeActionProvider":true,"foldingRangeProvider":true,"documentSymbolProvider":true,
                    "experimental":{"dcl":1}
                }}),
            );
        }
        if !self.initialized {
            return Err(error(-32002, "Initialize first"));
        }
        match m {
            "shutdown" => {
                self.shutdown = true;
                Ok(V::Null)
            }
            "dcl/version" => Ok(
                json!({"server":env!("CARGO_PKG_VERSION"),"spec":dc_lang_core::SPEC_VERSION,"protocol":1}),
            ),
            "dcl/render"
            | "dcl/exportJson"
            | "dcl/templates"
            | "dcl/parameters"
            | "dcl/preview"
            | "textDocument/completion"
            | "textDocument/hover"
            | "textDocument/signatureHelp"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/prepareRename"
            | "textDocument/rename"
            | "textDocument/formatting"
            | "textDocument/semanticTokens/full"
            | "textDocument/codeAction"
            | "textDocument/foldingRange"
            | "textDocument/documentSymbol" => {
                let uri = uri(p)?;
                let doc = self
                    .docs
                    .get(uri)
                    .ok_or_else(|| error(-32602, "Document is not open"))?;
                if p["textDocument"].get("version").is_some() && version(p)? != doc.version {
                    return Err(error(-32801, "Document version changed"));
                }
                if m.starts_with("dcl/") {
                    doc.extension(m, p)
                } else {
                    let mut result = doc.feature(m, p, uri)?;
                    if m == "textDocument/definition" {
                        self.workspace.definition(uri, &mut result)
                    }
                    Ok(result)
                }
            }
            _ => Err(error(-32601, "Method not found")),
        }
    }
    fn relink(&mut self, changed: &str) {
        let old: HashMap<_, _> = self
            .docs
            .iter()
            .map(|(u, d)| (u.clone(), d.diagnostics()))
            .collect();
        self.workspace.link(&mut self.docs);
        for (u, d) in &self.docs {
            if u != changed && old[u] != d.diagnostics() {
                self.pending.push(json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":u,"version":d.version,"diagnostics":d.diagnostics()}}));
            }
        }
    }
    fn notify(&mut self, m: &str, p: &V) -> Result<Option<V>> {
        if self.initialized && !self.shutdown && m == "workspace/didChangeWatchedFiles" {
            self.workspace.refresh();
            self.relink("");
            return Ok(self.pending.pop());
        }
        if !self.initialized
            || self.shutdown
            || !matches!(
                m,
                "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose"
            )
        {
            return Ok(None);
        }
        let uri = uri(p)?;
        let params = if m == "textDocument/didClose" {
            self.docs.remove(uri);
            self.workspace.refresh();
            self.relink(uri);
            json!({"uri":uri,"diagnostics":[]})
        } else {
            let version = version(p)?;
            let text = if m == "textDocument/didOpen" {
                if self.docs.contains_key(uri) {
                    return Err(invalid());
                }
                string(&p["textDocument"]["text"])?.to_owned()
            } else {
                let old = self.docs.get(uri).ok_or_else(invalid)?;
                if version <= old.version {
                    return Ok(None);
                }
                let mut text = old.text.clone();
                let changes = p["contentChanges"]
                    .as_array()
                    .filter(|a| !a.is_empty())
                    .ok_or_else(invalid)?;
                for change in changes {
                    let replacement = string(&change["text"])?;
                    if let Some(range) = change.get("range") {
                        let start = offset(&text, &range["start"])?;
                        let end = offset(&text, &range["end"])?;
                        if start > end {
                            return Err(invalid());
                        }
                        text.replace_range(start..end, replacement);
                    } else {
                        text = replacement.to_owned()
                    }
                }
                text
            };
            let doc = Document::new(text, version);
            self.docs.insert(uri.into(), doc);
            self.relink(uri);
            json!({"uri":uri,"version":version,"diagnostics":self.docs[uri].diagnostics()})
        };
        Ok(Some(
            json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":params}),
        ))
    }
}
fn read_frame(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((name, n)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = n.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![
        0;
        length
            .filter(|&n| n <= 32 * 1024 * 1024)
            .ok_or(io::ErrorKind::InvalidData)?
    ];
    reader.read_exact(&mut buf)?;
    Ok(Some(buf))
}
fn main() -> io::Result<ExitCode> {
    let mut server = Server::default();
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    while let Some(bytes) = read_frame(&mut input)? {
        let response = match serde_json::from_slice::<V>(&bytes) {
            Err(_) => json!({"jsonrpc":"2.0","id":null,"error":error(-32700,"Parse error")}),
            Ok(v) => {
                let id = &v["id"];
                let m = v["method"].as_str().unwrap_or("");
                if v["jsonrpc"] != "2.0"
                    || m.is_empty()
                    || !(id.is_null() || id.is_string() || id.is_i64())
                {
                    json!({"jsonrpc":"2.0","id":null,"error":error(-32600,"Invalid request")})
                } else if v.get("id").is_none() {
                    if m == "exit" {
                        return Ok(if server.shutdown {
                            ExitCode::SUCCESS
                        } else {
                            ExitCode::FAILURE
                        });
                    }
                    match server.notify(m, &v["params"]) {
                        Ok(Some(n)) => n,
                        Ok(None) => continue,
                        Err(e) => {
                            eprintln!("{m}: {e}");
                            continue;
                        }
                    }
                } else {
                    match server.request(m, &v["params"]) {
                        Ok(r) => json!({"jsonrpc":"2.0","id":id,"result":r}),
                        Err(e) => json!({"jsonrpc":"2.0","id":id,"error":e}),
                    }
                }
            }
        };
        for response in std::iter::once(response).chain(server.pending.drain(..)) {
            let body = response.to_string();
            write!(output, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
        }
        output.flush()?;
    }
    Ok(ExitCode::FAILURE)
}
