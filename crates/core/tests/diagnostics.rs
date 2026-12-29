use dc_lang_core::{Diagnostic, compile, compile_detailed};

fn check(source: &str, code: &str, token: &str) -> Diagnostic {
    let error = compile_detailed(source).unwrap_err();
    assert_eq!(error.code, code, "{error}");
    assert_eq!(&source[error.start.byte..error.end.byte], token, "{error}");
    assert_eq!(compile(source).unwrap_err().0, error.to_string());
    error
}

#[test]
fn utf16_after_astral_and_crlf() {
    let d = check(
        "message Hi {\r\n text(\"🦀я\") text(bad)\r\n}",
        "DC003",
        "bad",
    );
    assert_eq!(
        (d.start.line, d.start.column, d.start.character),
        (1, 17, 18)
    );
    assert_eq!(d.end.character, 21);
    assert_eq!(serde_json::to_value(d).unwrap()["start"]["character"], 18);
}

#[test]
fn original_multiline_interpolation() {
    let d = check(
        "message Hi { text(\"\"\"\r\n  \\$x\r\n  🦀 ${bad.x}\r\n\"\"\") }",
        "DC003",
        "${bad.x}",
    );
    assert_eq!((d.start.line, d.start.character), (2, 5));
}

#[test]
fn lexical_syntax_and_semantic_ranges() {
    check("message Hi { text(\"\\n🦀\\q\") }", "DC001", "\\q");
    check("message Hi { 🦀 }", "DC001", "🦀");
    check("message Hi { text(\"ok\" }", "DC002", "}");
    check("message Hi { text(12) }", "DC003", "12");
    check("message Hi(a:Missing = true) {}", "DC003", "Missing");
    check("struct Hi { age: List<Unknown> }", "DC003", "Unknown");
    check("message Hi { label() }", "DC003", "label");
    check(
        "message Hi { text(content=\"a\", content=\"b\") }",
        "DC003",
        "content",
    );
    let source = "message Hi {\r\n";
    let d = check(source, "DC002", "");
    assert_eq!(d.start, d.end);
    assert_eq!(
        (d.end.byte, d.end.line, d.end.character),
        (source.len(), 1, 0)
    );
}
