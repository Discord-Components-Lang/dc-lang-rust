use dcl::compile;
use serde_json::json;

#[test]
fn nested_scopes() {
    let source = r#"
    struct Person { component: String }
    message Welcome(people: List<Person>, who="outer") {
        for person in people { Row(person) Row(person, show=false) }

        text("$who")
    }
    component Row(person: Person, show=true) {
        if show { Greeting(who=person.component) }
    }
    component Greeting(who: String, component=who) { text("$component") }
    "#;
    let p = compile(source).unwrap();
    assert_eq!(p.names().collect::<Vec<_>>(), ["Welcome"]);
    assert!(p.render("Row", json!({})).is_err());
    let args = json!({"people":[{"component":"A"},{"component":"B"}]});
    assert_eq!(
        p.render("Welcome", args).unwrap(),
        compile(r#"message Manual { text("A") text("B") text("outer") }"#)
            .unwrap()
            .render("Manual", ())
            .unwrap()
    );
    assert!(
        compile(r#"component Only { primary("ok","id") }"#)
            .unwrap()
            .names()
            .next()
            .is_none()
    );
}
#[test]
fn invalid_components() {
    for case in [
        "component A { A() }",
        "component A { B() } component B { A() }",
        "component A { Missing() }",
        "component A { text(x) } message M(x:String){ A() }",
        "component A { text(\"x\") } message A { A() }",
        "struct A {} component A { text(\"x\") }",
        "component A { text(\"x\") } modal M { A() }",
        "component A { text(\"x\") } message M { action_row { A() } }",
        "component A { label(\"x\"){short(\"x\")} }",
    ] {
        assert!(compile(case).is_err(), "{case}");
    }
    for call in [
        "A()",
        "A(x=1)",
        "A(1,2)",
        "A(\"s\",x=\"s\")",
        "A(y=\"s\")",
        "A(\"s\") {}",
    ] {
        assert!(
            compile(&format!(
                "component A(x:String) {{text(x)}} message M {{ {call} }}"
            ))
            .is_err(),
            "{call}"
        );
    }
}
#[test]
fn shared_limits() {
    let p = compile(
        r#"component Btn { primary("ok","same") } message M { action_row { Btn() Btn() } }"#,
    )
    .unwrap();
    assert!(p.render("M", ()).unwrap_err().0.contains("duplicate"));
    let p=compile(r#"component Empty { if false { text("x") } } message M(xs:List<Int>) { text("ok") for x in xs { Empty() } }"#).unwrap();
    assert!(p.render("M", json!({"xs":vec![1;257]})).is_err());
}
