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
fn picker_colors_round_trip() {
    let raw = r#"{"title":"Colors","custom_id":"colors","components":[
        {"type":18,"label":"Accent","component":{"type":28,"custom_id":"accent","default":171}}
    ]}"#;
    let dc = import_json(raw).unwrap();
    assert!(dc.contains(r##"default=hex("#0000AB")"##));
    let payload = compile(&dc).unwrap().render("Imported", ()).unwrap();
    assert_eq!(payload["components"][0]["component"]["default"], 171);
    let error = import_json(&raw.replace("171", "16777216")).unwrap_err();
    assert!(error.0.contains("$.components[0].component.default"));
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
fn editor_static_custom_emoji() {
    let raw = r#"{"flags":32768,"components":[{"type":17,"components":[
        {"type":1,"components":[
            {"type":2,"style":2,"custom_id":"back","emoji":{"name":"arrowleft","id":"1587794935623589929"}},
            {"type":2,"style":3,"custom_id":"give","label":"Подтвердить выдачу","emoji":{"name":"checkw","id":"1587821473416880240"}}
        ]}
    ]}]}"#;
    let source = import_json(raw).unwrap();
    let explicit = raw.replace(r#""name":"#, r#""animated":false,"name":"#);
    assert_eq!(source, import_json(&explicit).unwrap());
    let payload = compile(&source).unwrap().render("Imported", ()).unwrap();
    let buttons = &payload["components"][0]["components"][0]["components"];
    assert_eq!(buttons[0]["emoji"]["animated"], false);
    assert_eq!(buttons[1]["emoji"]["id"], "1587821473416880240");
    assert!(import_json(&explicit.replace("false", "null")).is_err());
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

#[test]
fn editor_select_menu_webhook() {
    let raw = r#"{
 "username":"demo","avatar_url":"https://example.org/avatar.png",
 "components":[{"type":1,"components":[{"type":3,"id":15,"options":[{"label":"A","action_set_id":"77"}]}]},
 {"type":1,"components":[{"type":25,"groups":[{"label":"More","components":[{"type":26,"style":1,"label":"Edit","action_set_id":"88"}]}]}]}],
 "actions":{"77":{"actions":[]},"88":{"actions":[]}}
}"#;
    let source = import_json(raw).unwrap();
    let marked = raw
        .replace('\n', "\\\n&#x20;")
        .replace("https:", "https\\:");
    assert_eq!(source, import_json(&marked).unwrap());
    assert!(source.contains("https://example.org/avatar.png"));
    assert!(source.contains("username=\"demo\""));
    let result = compile(&source).unwrap().render("Imported", ()).unwrap();
    let select = &result["components"][0]["components"][0];
    assert_eq!(select["custom_id"], "select_15");
    assert_eq!(select["options"][0]["value"], "77");
    assert_eq!(
        result["components"][1]["components"][0]["groups"][0]["components"][0]["custom_id"],
        "88"
    );
    assert!(result.get("username").is_none());
    assert!(
        import_json(&raw.replace(r#""label":"A""#, r#""label":"A","value":"x""#))
            .unwrap_err()
            .0
            .contains("conflicts with value")
    );
}

#[test]
fn modal_response_normalization() {
    use serde_json::json;
    let mut data = json!({"title":"Feedback","custom_id":"feedback","components":[
        {"type":18,"label":"Comment","component":{"type":4,"style":2,"custom_id":"comment"}},
        {"type":18,"label":"Who","component":{"type":5,"custom_id":"who"}}
    ]});
    let source = import_json(&data.to_string()).unwrap();
    let wrap = |v: &Value| json!({"type":9,"data":v}).to_string();
    assert_eq!(import_json(&wrap(&data)).unwrap(), source);
    for i in 0..2 {
        data["components"][i]["component"]["disabled"] = json!(i == 0);
    }
    for (raw, path) in [(wrap(&data), "$.data"), (data.to_string(), "$")] {
        assert!(import_json(&raw).is_err());
        let result = import_json_normalized(&raw).unwrap();
        assert_eq!(result.source, source);
        assert_eq!(result.warnings.len(), 2);
        for (i, w) in result.warnings.iter().enumerate() {
            assert_eq!(w.path, format!("{path}.components[{i}].component.disabled"));
            assert!(!w.reason.is_empty());
        }
    }
    for (raw, path) in [
        (json!({"type":8,"data":data}), "$.type"),
        (json!({"type":9}), "$.data"),
        (json!({"type":9,"data":{"components":[]}}), "$.data.title"),
        (json!({"type":9,"data":data,"other":true}), "$.other"),
    ] {
        assert!(
            import_json_normalized(&raw.to_string())
                .unwrap_err()
                .0
                .contains(path)
        );
    }
    for (key, value) in [
        ("disabled", json!(0)),
        ("type", json!(99)),
        ("other", json!(false)),
    ] {
        let mut bad = data.clone();
        bad["components"][0]["component"][key] = value;
        assert!(
            import_json_normalized(&wrap(&bad))
                .unwrap_err()
                .0
                .contains(&format!("$.data.components[0].component.{key}"))
        );
    }
    data["components"][0]["component"]
        .as_object_mut()
        .unwrap()
        .remove("custom_id");
    assert!(
        import_json_normalized(&wrap(&data))
            .unwrap_err()
            .0
            .contains("$.data.components[0].component.custom_id")
    );
}

#[test]
fn normalized_message_preserves_disabled() {
    let raw = r#"{"components":[{"type":1,"components":[{"type":2,"style":2,"label":"Go","custom_id":"go","disabled":true}]}]}"#;
    let result = import_json_normalized(raw).unwrap();
    assert!(result.warnings.is_empty());
    assert_eq!(result.source, import_json(raw).unwrap());
    assert!(result.source.contains("disabled=true"));
}
