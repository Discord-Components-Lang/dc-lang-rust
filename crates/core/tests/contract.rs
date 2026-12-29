use dc_lang_core::{SPEC_VERSION, Value, compile};

#[test]
fn schema_version() {
    let schema: Value = serde_json::from_str(include_str!("../schema.json")).unwrap();
    assert_eq!(schema["version"], SPEC_VERSION);
}

#[test]
fn validate_modal_and_channel_constraints() {
    for source in [
        r#"modal X { label("Photo"){ file_upload("photo", min_values=0) } }"#,
        r#"modal X { label("Room"){ channel_select("room", channel_types=[TEXT, TEXT]) } }"#,
        r#"message X { action_row { premium("+123") } }"#,
    ] {
        assert!(
            compile(source).unwrap().validate_defaults().is_err(),
            "{source}"
        );
    }
    for source in [
        r#"modal X { label("Photo"){ file_upload("photo", min_values=0, required=false) } }"#,
        r#"message X { action_row { channel_select("room", min_values=0) } }"#,
    ] {
        compile(source).unwrap().validate_defaults().unwrap();
    }
}

#[test]
fn color_is_a_scalar_constant() {
    assert!(compile("const BAD: List<Color> = [] message X { text(\"x\") }").is_err());
    let p = compile(r#"const RED: Color = rgb(255,0,0) message X(accent=RED) { container(accent) { text("x") } }"#).unwrap();
    assert_eq!(
        p.render("X", ()).unwrap()["components"][0]["accent_color"],
        0xff0000
    );
}
