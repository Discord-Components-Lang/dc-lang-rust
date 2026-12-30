use dcl::*;
use serde_json::json;
#[test]
fn all_examples() {
    let mut n = 0;
    for entry in std::fs::read_dir("tests/fixtures").unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|x| x == "dc") {
            continue;
        }
        let program = compile(&std::fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|e| panic!("{path:?}: {e}"));
        for name in program.names() {
            let args = match name {
                "Profile" => json!(["Alice", 10]),
                "PlayerProfile" => {
                    json!({"player":{"name":"Alice","level":25,"is_premium":true,"roles":["Admin","Moderator"]}})
                }
                "Inventory" => json!(["Alice", ["a", "b"]]),
                "Rewards" => {
                    json!({"player":{"name":"Alice","is_premium":true,"rewards":[{"name":"Sword","amount":2}]}})
                }
                _ => json!({}),
            };
            let payload = program
                .render(name, args)
                .unwrap_or_else(|e| panic!("{path:?} {name} {e}"));
            let dc = import_json(&payload.to_string()).unwrap_or_else(|e| panic!("{name} {e}"));
            assert_eq!(
                compile(&dc).unwrap().render("Imported", ()).unwrap(),
                payload
            );
            assert!(payload["components"].is_array());
            assert!(!payload.to_string().contains(":null"), "{path:?} {name}");
            n += 1;
        }
    }
    println!("{n} declarations");
    assert!(n > 20);
}
