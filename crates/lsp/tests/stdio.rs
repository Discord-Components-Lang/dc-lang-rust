use serde_json::{Value as V, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
#[path = "../../../tests/shared/compare.rs"]
mod compare;

const URI: &str = "untitled:buffer.dc";
struct Client(Child, BufReader<ChildStdout>);
impl Client {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_dcl-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        Self(child, reader)
    }
    fn new() -> Self {
        let mut c = Self::spawn();
        let info = c.call("initialize", json!({"capabilities":{}}));
        assert_eq!(info["capabilities"]["positionEncoding"], "utf-16");
        c.notify("initialized", json!({}));
        c
    }
    fn send(&mut self, s: &str) {
        write!(
            self.0.stdin.as_mut().unwrap(),
            "Content-Length: {}\r\n\r\n{}",
            s.len(),
            s
        )
        .unwrap();
    }
    fn read(&mut self) -> V {
        let mut header = String::new();
        self.1.read_line(&mut header).unwrap();
        let n = header
            .trim()
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse()
            .unwrap();
        header.clear();
        self.1.read_line(&mut header).unwrap();
        assert_eq!(header, "\r\n");
        let mut bytes = vec![0; n];
        self.1.read_exact(&mut bytes).unwrap();
        let v: V = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["jsonrpc"], "2.0");
        v
    }
    fn notify(&mut self, m: &str, p: V) {
        self.send(&json!({"jsonrpc":"2.0","method":m,"params":p}).to_string());
    }
    fn request(&mut self, m: &str, p: V) -> V {
        self.send(&json!({"jsonrpc":"2.0","method":m,"params":p,"id":"test"}).to_string());
        let v = self.read();
        assert_eq!(v["id"], "test", "{v}");
        v
    }
    fn call(&mut self, m: &str, p: V) -> V {
        let v = self.request(m, p);
        assert!(v.get("result").is_some(), "{m}: {v}");
        v["result"].clone()
    }
    fn open(&mut self, text: &str) -> V {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument":{"uri":URI,"version":1,"languageId":"dc","text":text}}),
        );
        let v = self.read();
        assert_eq!(v["method"], "textDocument/publishDiagnostics");
        v["params"]["diagnostics"].clone()
    }
    fn change(&mut self, v: i32, changes: V) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument":{"uri":URI,"version":v},"contentChanges":changes}),
        );
    }
    fn finish(mut self) {
        assert!(self.call("shutdown", V::Null).is_null());
        assert_eq!(
            self.request("dcl/version", V::Null)["error"]["code"],
            -32600
        );
        self.notify("exit", V::Null);
        assert!(self.0.wait().unwrap().success())
    }
}
fn doc() -> V {
    json!({"textDocument":{"uri":URI}})
}
fn pos(source: &str, needle: &str) -> V {
    let before = source.split_once(needle).unwrap().0;
    json!({"line":before.matches('\n').count(),"character":before.rsplit('\n').next().unwrap().encode_utf16().count()})
}
fn at(source: &str, needle: &str) -> V {
    let mut p = doc();
    p["position"] = pos(source, needle);
    p
}
#[test]
fn lifecycle() {
    let mut c = Client::spawn();
    c.send("{");
    assert_eq!(c.read()["error"]["code"], -32700);
    assert_eq!(c.request("dcl/version", V::Null)["error"]["code"], -32002);
    c.notify("exit", V::Null);
    assert_eq!(c.0.wait().unwrap().code(), Some(1));
    let mut c = Client::new();
    assert_eq!(c.request("initialize", json!({}))["error"]["code"], -32600);
    assert_eq!(c.request("bad", V::Null)["error"]["code"], -32601);
    assert_eq!(
        c.call("dcl/version", V::Null)["spec"],
        dc_lang_core::SPEC_VERSION
    );
    assert_eq!(
        c.request("textDocument/hover", doc())["error"]["code"],
        -32602
    );
    c.finish()
}
#[test]
fn shared_payloads() {
    for name in ["Rewards", "Welcome", "Feedback"] {
        let mut c = Client::new();
        let read = |dir: &str, ext: &str| {
            std::fs::read_to_string(format!(
                "{}/../../tests/shared/{dir}/{name}.{ext}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        assert_eq!(c.open(&read("templates", "dc")), json!([]));
        let mut p = doc();
        p["template"] = json!(name);
        p["args"] = serde_json::from_str(&read("input", "json")).unwrap();
        assert_eq!(c.call("dcl/templates", doc())["templates"][0]["name"], name);
        let params = c.call("dcl/parameters", p.clone());
        if name == "Feedback" {
            assert_eq!(params["parameters"], json!([]))
        }
        if name == "Rewards" {
            assert_eq!(
                params["structures"]["Player"][2],
                json!({"name":"rewards","type":"List<Reward>"})
            );
            assert_eq!(
                params["parameters"][0],
                json!({"name":"player","type":"Player","required":true})
            );
            assert_eq!(params["parameters"][2]["required"], false);
        }
        let payload = c.call("dcl/preview", p.clone())["payload"].clone();
        assert_eq!(payload, c.call("dcl/render", p.clone())["payload"]);
        assert_eq!(
            payload,
            serde_json::from_str::<V>(c.call("dcl/exportJson", p)["json"].as_str().unwrap())
                .unwrap()
        );
        assert_eq!(
            compare::normalized(payload),
            compare::normalized(serde_json::from_str(&read("expected", "json")).unwrap())
        );
        c.finish()
    }
}
#[test]
fn incremental() {
    let mut c = Client::new();
    let s = "message Hello(name: String) {\r\n  text(\"🌟 $bad\")\r\n}";
    let d = c.open(s);
    assert_eq!(d[0]["range"]["start"], pos(s, "$bad"));
    let mut p = doc();
    p["template"] = json!("Hello");
    assert_eq!(
        c.request("dcl/preview", p.clone())["error"]["data"]["diagnostics"],
        d
    );
    c.change(2,json!([{"range":{"start":pos(s,"bad"),"end":pos(s,"\")")},"text":"name"},{"range":{"start":pos(s,"🌟"),"end":pos(s," $")},"text":"Привет"}]));
    let diagnostics = c.read();
    assert_eq!(diagnostics["params"]["version"], 2);
    assert_eq!(diagnostics["params"]["diagnostics"], json!([]));
    c.change(2, json!([{"text":"stale"}]));
    c.change(3,json!([{"text":"🌟"},{"range":{"start":{"line":0,"character":1},"end":{"line":0,"character":2}},"text":""}]));
    assert_eq!(c.request("dcl/preview", p.clone())["error"]["code"], -32011);
    p["args"] = json!({"name":"Ada"});
    let r = c.call("dcl/preview", p.clone());
    assert_eq!(r["version"], 2);
    assert_eq!(r["payload"]["components"][0]["content"], "Привет Ada");
    p["textDocument"]["version"] = json!(1);
    assert_eq!(c.request("dcl/preview", p)["error"]["code"], -32801);
    c.notify("textDocument/didClose", doc());
    assert_eq!(c.read()["params"]["diagnostics"], json!([]));
    assert_eq!(c.request("dcl/templates", doc())["error"]["code"], -32602);
    c.finish()
}
#[test]
fn scopes() {
    let mut c = Client::new();
    let s = r#"struct Row { name: String }
message Hello(rows: List<Row>, name: String, outer: String) {
 for index, row in rows {
   text("🌟 \\$index \$name ${row.name} $outer")
 } else { text("$name") }
}"#;
    assert_eq!(c.open(s), json!([]));
    let mut field = at(s, "name}");
    assert_eq!(
        c.call("textDocument/definition", field.clone())["range"]["start"],
        pos(s, "name:")
    );
    assert!(
        c.call("textDocument/hover", field.clone())["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("String")
    );
    assert!(
        c.call("textDocument/completion", field.clone())
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["label"] == "name")
    );
    field["context"] = json!({"includeDeclaration":true});
    assert_eq!(
        c.call("textDocument/references", field.clone())
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        c.call("textDocument/prepareRename", field.clone())["start"],
        field["position"]
    );
    field["newName"] = json!("title");
    assert_eq!(
        c.call("textDocument/rename", field)["changes"][URI]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let mut rename = at(s, "row in");
    rename["newName"] = json!("outer");
    assert_eq!(
        c.request("textDocument/rename", rename)["error"]["code"],
        -32602
    );
    assert_eq!(
        c.call("textDocument/definition", at(s, "name\")"))["range"]["start"],
        pos(s, "name: String,")
    );
    assert_eq!(
        c.call("textDocument/definition", at(s, "index \\"))["range"]["start"],
        pos(s, "index,")
    );
    let symbols = c.call("textDocument/documentSymbol", doc());
    assert!(symbols.as_array().unwrap().len() >= 8);
    assert!(
        !c.call("textDocument/foldingRange", doc())
            .as_array()
            .unwrap()
            .is_empty()
    );
    let tokens = c.call("textDocument/semanticTokens/full", doc());
    assert!(
        tokens["data"]
            .as_array()
            .unwrap()
            .as_chunks::<5>()
            .0
            .iter()
            .any(|t| t[3] == 6)
    );
    c.finish()
}
#[test]
fn editing() {
    let mut c = Client::new();
    let s = "message Hello {\r\naction_row { primary(\"Hi\", custom_id=\"id\") }\r\n}";
    assert_eq!(c.open(s), json!([]));
    let items = c.call("textDocument/completion", at(s, "primary"));
    assert!(
        items
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["label"] == "link"),
        "{items}"
    );
    let sig = c.call("textDocument/signatureHelp", at(s, "\"id\""));
    assert_eq!(sig["activeParameter"], 1);
    assert_eq!(
        sig["signatures"][0]["label"],
        "primary(title, custom_id, emoji, disabled)"
    );
    let mut p = doc();
    p["options"] = json!({"insertSpaces":true,"tabSize":2});
    assert_eq!(
        c.call("textDocument/formatting", p)[0]["newText"],
        s.replace("action_row", "  action_row")
    );
    for (v, bad, fix) in [
        (2, "message Hello { txet(\"Hi\") }", "text"),
        (3, "message Hello { text(\"Hi\"", ")}"),
    ] {
        c.change(v, json!([{"text":bad}]));
        let errors = c.read()["params"]["diagnostics"].clone();
        let mut p = doc();
        p["range"] = errors[0]["range"].clone();
        p["context"] = json!({"diagnostics":errors});
        let actions = c.call("textDocument/codeAction", p);
        assert_eq!(
            actions[0]["edit"]["changes"][URI][0]["newText"], fix,
            "{errors}"
        );
    }
    c.finish()
}

#[test]
fn nested_shadowing_and_recovery() {
    let mut c = Client::new();
    let source = r#"struct UserRow { id: String }
message Rows(rows: List<UserRow>, row: String) {
 for row in rows {
   for row in rows { text("inner ${row.id}") }
   else { text("empty ${row.id}") }
 } else { text("none $row") }
}"#;
    assert_eq!(c.open(source), json!([]));
    let mut p = at(source, "row: String");
    p["context"] = json!({"includeDeclaration":false});
    let refs = c.call("textDocument/references", p);
    assert_eq!(refs.as_array().unwrap().len(), 1);
    assert_eq!(refs[0]["range"]["start"], pos(source, "row\")"));
    let mut p = at(source, "row in rows");
    p["newName"] = json!("entry");
    let edits = c.call("textDocument/rename", p);
    assert_eq!(edits["changes"][URI].as_array().unwrap().len(), 2);
    assert_eq!(edits["changes"][URI][0]["range"]["start"]["line"], 4);
    let broken = source.split_once("row.id").unwrap().0.to_owned() + "row.";
    c.change(2, json!([{"text":broken}]));
    assert_eq!(c.read()["params"]["diagnostics"][0]["code"], "DC001");
    let mut p = doc();
    p["position"] = pos(&(broken + "|"), "|");
    let items = c.call("textDocument/completion", p.clone());
    assert_eq!(items[0]["label"], "id", "{items}");
    p["newName"] = json!("unsafe");
    assert_eq!(c.request("textDocument/rename", p)["error"]["code"], -32602);
    c.finish()
}

#[test]
fn fixes_and_document_isolation() {
    let mut c = Client::new();
    let s = r#"message Greeting(name: String) { text("Hi $naem") }"#;
    let diagnostics = c.open(s);
    let mut p = doc();
    p["range"] = diagnostics[0]["range"].clone();
    p["context"] = json!({"diagnostics":diagnostics});
    let actions = c.call("textDocument/codeAction", p);
    assert_eq!(
        actions[0]["edit"]["changes"][URI][0]["range"]["start"],
        pos(s, "naem")
    );
    let other = "file:///not-on-disk.dc";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":other,"version":8,"text":"message Other { text(\"ok\") }"}}),
    );
    assert_eq!(c.read()["params"]["diagnostics"], json!([]));
    let mut p = json!({"textDocument":{"uri":other},"template":"Missing"});
    assert_eq!(c.request("dcl/render", p.clone())["error"]["code"], -32602);
    p["template"] = json!("Other");
    assert_eq!(
        c.call("dcl/render", p)["payload"]["components"][0]["content"],
        "ok"
    );
    assert_eq!(c.request("dcl/templates", doc())["error"]["code"], -32010);
    c.finish()
}

#[test]
fn reusable_component() {
    let src =
        "message Welcome { Greeting(who=\"Ada\") }\ncomponent Greeting(who:String) { text(who) }";
    let mut c = Client::new();
    assert_eq!(c.open(src), json!([]));
    assert_eq!(
        c.call("dcl/templates", doc())["templates"],
        json!([{"name":"Welcome","kind":"message"}])
    );
    for (needle, label) in [("Greeting(who=", "Greeting"), ("who=", "who")] {
        let p = at(src, needle);
        let items = c.call("textDocument/completion", p.clone());
        assert!(
            items
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["label"] == label),
            "{items}"
        );
        let d = c.call("textDocument/definition", p);
        assert_eq!(d["range"]["start"]["line"], 1, "{d}");
    }
    let sig = c.call("textDocument/signatureHelp", at(src, "who="));
    assert_eq!(sig["signatures"][0]["label"], "Greeting(who)");
    c.finish();
}

#[test]
fn modules_and_unsaved_dependencies() {
    let root = std::env::temp_dir().join(format!("dc-lsp-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let uri = |s: &str| url::Url::from_file_path(root.join(s)).unwrap().to_string();
    let main = uri("main.dc");
    let lib = uri("lib.dc");
    let source = r#"const BRAND = "one" struct Player { name: String } component Greeting(who: String) { text(who) } message Hidden { text("private") }"#;
    std::fs::write(root.join("lib.dc"), source).unwrap();
    let mut c = Client::spawn();
    c.call("initialize", json!({"rootUri":uri("")}));
    let doc = json!({"uri":main});
    let text = r#"import { BRAND, Player, Greeting } from "./lib.dc"
message Main(p: Player) { Greeting(BRAND) }"#;
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":main,"text":text,"version":1}}),
    );
    assert_eq!(c.read()["params"]["diagnostics"], json!([]));
    let pos = |line: usize, character: usize| json!({"textDocument":doc,"position":{"line":line,"character":character}});
    for col in [17, 28, 37] {
        assert_eq!(c.call("textDocument/definition", pos(1, col))["uri"], lib);
    }
    let preview = json!({"textDocument":doc,"template":"Main","args":{"p":{"name":"Lin"}}});
    assert_eq!(
        c.call("dcl/preview", preview.clone())["payload"]["components"][0]["content"],
        "one"
    );
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":lib,"text":source.replacen("one","two",1),"version":1}}),
    );
    assert_eq!(c.read()["params"]["diagnostics"], json!([]));
    assert_eq!(
        c.call("dcl/preview", preview)["payload"]["components"][0]["content"],
        "two"
    );
    let mut version = 1;
    for (prefix, suffix, labels) in [
        ("import { X } from \"./l", "", vec!["./lib.dc"]),
        (
            "import { ",
            " } from \"lib.dc\"",
            vec!["BRAND", "Player", "Greeting"],
        ),
        ("message Main(p: Pl", "", vec!["Player"]),
        ("message Main { Gre", "", vec!["Greeting"]),
        ("message Main { Greeting(", "", vec!["BRAND", "who"]),
    ] {
        let prefix = if prefix.starts_with("import") {
            prefix.to_string()
        } else {
            format!("{}\n{prefix}", text.lines().next().unwrap())
        };
        version += 1;
        c.notify("textDocument/didChange",json!({"textDocument":{"uri":main,"version":version},"contentChanges":[{"text":format!("{prefix}{suffix}")}]}));
        c.read();
        let items = c.call(
            "textDocument/completion",
            pos(
                prefix.lines().count() - 1,
                prefix.lines().last().unwrap().len(),
            ),
        );
        for label in labels {
            assert!(
                items
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["label"] == label),
                "{label}: {items}"
            )
        }
        assert!(!items.to_string().contains("Hidden"));
    }
    c.finish();
    std::fs::remove_dir_all(root).unwrap();
}
