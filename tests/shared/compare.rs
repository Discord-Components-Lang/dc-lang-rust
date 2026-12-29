use serde_json::Value;
use std::collections::HashSet;

/// Only numeric component types carry generated IDs. Entity and emoji IDs are data.
pub fn normalized(mut value: Value) -> Value {
    fn visit(value: &mut Value, seen: &mut HashSet<u64>) {
        match value {
            Value::Array(values) => {
                for child in values {
                    visit(child, seen);
                }
            }
            Value::Object(object) => {
                if object.get("type").is_some_and(Value::is_number) {
                    let id = object
                        .remove("id")
                        .and_then(|v| v.as_u64())
                        .expect("missing or invalid component ID");
                    assert!(
                        id > 0 && seen.insert(id),
                        "zero or duplicate component ID {id}"
                    );
                }
                for child in object.values_mut() {
                    visit(child, seen);
                }
            }
            _ => {}
        }
    }
    visit(&mut value, &mut HashSet::new());
    value
}
