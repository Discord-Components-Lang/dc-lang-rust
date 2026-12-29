use dcl::*;
use serde_json::json;
#[test]
fn language() -> Result<()> {
    let p = compile(
        r##"
 const BRAND: Color=hex("#abcdef")
 struct Player { name: String, roles:List<Role> }
 message PlayerInfo(player:Player, items: List<List<Int>>=[[5]], show:Bool=true){
 container(color=BRAND) {
 if !show { text("hidden") } else {
 text("""
    \tПривет ${player.name}
    \$name \uD83D\uDE00
 """)
 for i, entry in player.roles { text("$i: $entry") } else { text("none") }
 for row in items { for x in row { if x >= 5 { text("$x") } } }
 }
 }
 } // EOF"##,
    )?;
    let v = p.render(
        "PlayerInfo",
        json!({"player":{"name":"$other","roles":["18446744073709551615"]}}),
    )?;
    let c = &v["components"][0];
    assert_eq!(c["accent_color"], 0xabcdef);
    assert_eq!(c["components"][0]["content"], "\tПривет $other\n$name 😀");
    assert_eq!(c["components"][1]["content"], "0: <@&18446744073709551615>");
    assert_eq!(c["components"][2]["content"], "5");
    Ok(())
}
#[test]
fn invalid() {
    for src in [
        r#"@debug message X { text("x") }"#,
        r#"message Я { text("x") }"#,
        r#"message X { text("\q") }"#,
        r#"message X { text("unterminated) }"#,
        "message X { text(1e999) }",
        "message X { text(unknown) }",
        "message X { action_row { primary(label=\"a\", custom_id=\"id\") } }",
        "message X { button() }",
        "message X { text(123) }",
        "message X { if false { text(missing) } }",
        "struct Test { a:Test } message X { text(\"a\") }",
        "// comment\nmessage X { text(\"a\") }",
    ] {
        assert!(compile(src).is_err(), "{src}")
    }
}
#[test]
fn runtime_validation() {
    let p = compile("message X(a:Int,name:String){text(name)}").unwrap();
    for args in [
        json!([1, ""]),
        json!([2147483648i64, "foo"]),
        json!(["1", "x"]),
        json!([1, "x".repeat(4001)]),
    ] {
        assert!(p.render("X", args).is_err())
    }
}
#[test]
fn forward_structure() -> Result<()> {
    let p = compile(r#"message X(player:Player){text(player.name)} struct Player {name:String}"#)?;
    assert_eq!(
        p.render("X", json!({"player":{"name":"Ada"}}))?["components"][0]["content"],
        "Ada"
    );
    Ok(())
}
