#[path = "shared/compare.rs"]
mod compare;
use compare::normalized;
use dcl::*;
#[test]
fn shared_payloads() {
    for name in ["Feedback", "Rewards", "Welcome"] {
        let path = format!("tests/shared/expected/{name}.json");
        let raw = std::fs::read_to_string(&path).unwrap();
        let dc = import_json(&raw).unwrap();
        assert_eq!(dc, import_file(path).unwrap());
        assert_eq!(
            dc,
            std::fs::read_to_string(format!("tests/import/{name}.dc")).unwrap()
        );
        let payload = compile(&dc).unwrap().render("Imported", ()).unwrap();
        assert_eq!(dc, import_json(&payload.to_string()).unwrap());
        assert_eq!(
            normalized(payload),
            normalized(serde_json::from_str(&raw).unwrap())
        );
    }
}
#[test]
fn invalid() {
    for (raw, part) in [
        ("{\n ?", "line 2 column"),
        (r#"{"flags":64,"components":[]}"#, "$.flags"),
        (r#"{"components":[{"type":99}]}"#, "$.components[0].type"),
        (
            r#"{"components":[{"type":10,"content":"ok","other":1}]}"#,
            "$.components[0].other",
        ),
        (
            r#"{"components":[{"type":10,"content":false}]}"#,
            "$.components[0].content",
        ),
        (
            r#"{"components":[{"type":1,"components":[{"type":10,"content":"ok"}]}]}"#,
            "$.components[0].components[0]",
        ),
        (r#"{"components":[],"components":[]}"#, "duplicate"),
    ] {
        assert!(import_json(raw).unwrap_err().0.contains(part), "{raw}");
    }
    assert!(import_json(&" ".repeat(1048577)).is_err());
    assert!(
        import_json(&"[".repeat(50))
            .unwrap_err()
            .0
            .contains("depth")
    );
}
#[test]
fn literals_and_ids() {
    let raw = r#"{"components":[{"type":10,"content":"\"\\\n$foo ${x} 🦀"},{"type":1,"components":[{"type":2,"style":2,"custom_id":"$x","emoji":{"name":"cat","id":"123","animated":true}},{"type":2,"style":6,"sku_id":"42"}]}]}"#;
    let dc = import_json(raw).unwrap();
    assert!(dc.contains(r#"\$foo \$"#));
    assert_eq!(
        dc,
        import_json(
            &compile(&dc)
                .unwrap()
                .render("Imported", ())
                .unwrap()
                .to_string()
        )
        .unwrap()
    );
}

#[test]
fn editor_export() {
    let raw = r#"{
 "content":"","tts":false,"variables":"expr","embeds":[],"flags":32768,
 "components":[{"type":17,"components":[
 {"type":9,"components":[{"type":10,"content":"`voice`"}],
 "accessory":{"type":2,"style":2,"label":"","emoji":{"name":"go","id":"123","animated":false},"action_set_id":"42"}}
 ]}],"actions":{"42":{"actions":[]}}
}"#;
    let source = import_json(raw).unwrap();
    let marked = raw.replace('\n', "\\\n&#x20;").replace('`', "\\`");
    assert_eq!(source, import_json(&marked).unwrap());
    let payload = compile(&source).unwrap().render("Imported", ()).unwrap();
    let button = &payload["components"][0]["components"][0]["accessory"];
    assert_eq!(button["custom_id"], "42");
    assert!(button.get("label").is_none());
    assert_eq!(source, import_json(&payload.to_string()).unwrap());
    for (from, to, path) in [
        (
            r#""actions":[]"#,
            r#""actions":[{}]"#,
            "$.actions.42.actions",
        ),
        (r#""42":{"#, r#""43":{"#, "accessory.action_set_id"),
        (
            r#""label":"""#,
            r#""custom_id":"x""#,
            "accessory.action_set_id",
        ),
        (r#""embeds":[]"#, r#""embeds":[{}]"#, "$.embeds"),
        (
            r#""variables":"expr""#,
            r#""variables":"other""#,
            "$.variables",
        ),
    ] {
        assert!(
            import_json(&raw.replace(from, to))
                .unwrap_err()
                .0
                .contains(path),
            "{path}"
        );
    }
}
