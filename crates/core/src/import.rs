//! Strict inverse of components::assemble. The final render checks representability.
use super::*;
use schema::{BUTTONS, INPUTS, SIZES};
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use std::io::Read;

const LIMIT: usize = 1024 * 1024;
/// Read at most one MiB of UTF-8 Discord JSON plus one overflow byte.
pub fn import_reader(reader: impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    reader.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    import_json(std::str::from_utf8(&bytes).map_err(|e| Error(e.to_string()))?)
}
/// Convert a UTF-8 payload file to a standalone Imported template.
pub fn import_file(path: impl AsRef<std::path::Path>) -> Result<String> {
    import_reader(std::fs::File::open(path)?)
}

// Value alone would silently overwrite duplicate keys.
#[derive(Clone, Copy)]
struct Depth(u8);
impl<'de> DeserializeSeed<'de> for Depth {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Value, D::Error> {
        if self.0 > 32 {
            return Err(D::Error::custom("JSON depth exceeds 32"));
        }
        d.deserialize_any(Depth(self.0 + 1))
    }
}
impl<'de> Visitor<'de> for Depth {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut m: M) -> std::result::Result<Value, M::Error> {
        let mut obj = Obj::new();
        while let Some(k) = m.next_key::<String>()? {
            if obj.contains_key(&k) {
                return Err(M::Error::custom(format!("duplicate field {k}")));
            }
            obj.insert(k, m.next_value_seed(self)?);
        }
        Ok(Value::Object(obj))
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut s: S) -> std::result::Result<Value, S::Error> {
        let mut a = vec![];
        while let Some(v) = s.next_element_seed(self)? {
            a.push(v)
        }
        Ok(Value::Array(a))
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
}

fn quote(s: &str) -> String {
    json!(s).to_string().replace('$', "\\$")
}
fn string<'a>(v: &'a Value, path: &str) -> Result<&'a str> {
    v.as_str()
        .ok_or_else(|| Error(format!("{path}: expected string")))
}
fn choice<'a>(v: &Value, names: &[&'a str], offset: u64, path: &str) -> Result<&'a str> {
    v.as_u64()
        .and_then(|n| n.checked_sub(offset))
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|i| names.get(i))
        .copied()
        .ok_or_else(|| Error(format!("{path}: unsupported code {v}")))
}
// Some chat clients escape Markdown line endings, indentation and code spans.
// Only decode that envelope when its opening brace cannot be valid JSON.
fn chat_json(raw: &str) -> std::borrow::Cow<'_, str> {
    let mut lines = raw.trim().lines();
    if lines.next() != Some("{\\") {
        return raw.into();
    }
    let mut text = String::from("{\n");
    for line in lines {
        let line = line.strip_suffix('\\').unwrap_or(line);
        let line = line.strip_prefix("&#x20;").unwrap_or(line);
        text.push_str(&line.replace("\\`", "`").replace("\\://", "://"));
        text.push('\n');
    }
    text.into()
}

// Editor-only metadata is safe to remove only at its neutral values.
// Empty action sets are routing placeholders. DC cannot run editor actions.
fn message_metadata(root: &mut Value) -> Result<Option<Obj>> {
    let obj = root.as_object_mut().unwrap();
    for (key, neutral) in [
        ("content", json!("")),
        ("tts", json!(false)),
        ("embeds", json!([])),
        ("variables", json!("expr")),
    ] {
        if let Some(value) = obj.remove(key) {
            require(
                value == neutral,
                format!("$.{key}: unsupported message metadata"),
            )?;
        }
    }
    let Some(actions) = obj.remove("actions") else {
        return Ok(None);
    };
    let Value::Object(sets) = actions else {
        return fail("$.actions: expected object");
    };
    for (id, set) in &sets {
        require(
            set["actions"].as_array().is_some_and(Vec::is_empty),
            format!("$.actions.{id}.actions: only empty action sets can be imported"),
        )?;
        require(
            set.as_object().is_some_and(|o| o.len() == 1),
            format!("$.actions.{id}: unsupported action metadata"),
        )?;
    }
    Ok(Some(sets))
}

/// A field omitted during opt-in normalization.
#[derive(Debug, Serialize)]
pub struct ImportWarning {
    /// Path in the original payload, including any response envelope.
    pub path: String,
    /// Explanation for the omission.
    pub reason: &'static str,
}

/// A checked template and its normalization diagnostics.
#[derive(Debug, Serialize)]
pub struct Imported {
    /// Standalone DC Lang source.
    pub source: String,
    /// One warning per omitted field in traversal order.
    pub warnings: Vec<ImportWarning>,
}

struct Import {
    warnings: Option<Vec<ImportWarning>>,
    actions: Option<Obj>,
    schema: Value,
    modal: bool,
    ids: HashSet<u64>,
    constants: Vec<String>,
    count: usize,
}
impl Import {
    fn literal(&mut self, kind: &str, key: &str, v: &Value, path: &str) -> Result<String> {
        let invalid = || Error(format!("{path}: invalid {key}"));
        if key == "color" || (kind == "color_picker" && key == "default") {
            let rgb = v.as_u64().filter(|&n| n <= 0xFFFFFF).ok_or_else(invalid)?;
            return Ok(format!(r##"hex("#{rgb:06X}")"##));
        }
        Ok(match key {
            "spacing" => choice(v, &["SMALL", "LARGE"], 1, path)?.into(),
            "size" => choice(v, &SIZES, 0, path)?.into(),
            "style" => choice(v, &["DEFAULT", "DANGER", "LINK"], 1, path)?.into(),
            "emoji" => {
                let name = string(&v["name"], &format!("{path}.name"))?;
                if let Some(id) = v.get("id") {
                    let id = string(id, &format!("{path}.id"))?;
                    let prefix = if v["animated"] == true { "a" } else { "" };
                    quote(&format!("<{prefix}:{name}:{id}>"))
                } else {
                    quote(name)
                }
            }
            "channel_types" | "file_types" | "default_values" => {
                let mut values = vec![];
                for (i, x) in v.as_array().ok_or_else(invalid)?.iter().enumerate() {
                    let p = format!("{path}[{i}]");
                    values.push(match key {
                        "channel_types" => self.schema["channels"]
                            .as_object()
                            .unwrap()
                            .iter()
                            .find(|(_, code)| *code == x)
                            .map(|(name, _)| name.clone())
                            .ok_or_else(|| Error(format!("{p}: unknown channel type")))?,
                        "file_types" => match string(x, &p)? {
                            s @ ("audio" | "image" | "video") => s.to_uppercase(),
                            s => quote(s),
                        },
                        _ => {
                            let id = string(&x["id"], &format!("{p}.id"))?;
                            let ty = string(&x["type"], &format!("{p}.type"))?;
                            if kind == "mentionable_select" {
                                quote(&format!("{ty}:{id}"))
                            } else {
                                quote(id)
                            }
                        }
                    })
                }
                let list = format!("[{}]", values.join(", "));
                if key != "default_values" {
                    list
                } else {
                    let ty = match kind {
                        "user_select" => "User",
                        "role_select" => "Role",
                        "channel_select" => "Channel",
                        _ => "Mentionable",
                    };
                    let name = format!("DEFAULTS_{}", self.constants.len() + 1);
                    self.constants
                        .push(format!("const {name}: List<{ty}> = {list}\n"));
                    name
                }
            }
            "min_values" | "max_values" | "min_length" | "max_length" => {
                v.as_u64().ok_or_else(invalid)?.to_string()
            }
            "default" | "required" | "disabled" | "divider" | "spoiler" | "expanded" => {
                v.as_bool().ok_or_else(invalid)?.to_string()
            }
            _ => quote(string(v, path)?),
        })
    }
    fn node(
        &mut self,
        parent: &str,
        v: &mut Value,
        path: &str,
        depth: usize,
        out: &mut String,
    ) -> Result<()> {
        self.count += 1;
        require(self.count <= 512, format!("{path}: too many nodes"))?;
        let component_id = v["id"].as_u64();
        let mut kind = match parent {
            "string_select" | "radio_group" | "checkbox_group" => "option",
            "media_gallery" => "media",
            "collapsible" => "item",
            "overflow_menu" => "group",
            _ => {
                let code = v["type"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| Error(format!("{path}.type: expected positive integer")))?;
                if let Some(id) = v.as_object_mut().unwrap().remove("id") {
                    require(
                        id.as_u64().is_some_and(|n| n > 0 && self.ids.insert(n)),
                        format!("{path}.id: invalid or duplicate ID"),
                    )?;
                }
                self.schema["components"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .find(|(_, def)| def["type"] == code)
                    .map(|(k, _)| k.as_str())
                    .ok_or_else(|| Error(format!("{path}.type: unsupported type {code}")))?
            }
        }
        .to_owned();
        let style = format!("{path}.style");
        match kind.as_str() {
            "button" => kind = choice(&v["style"], &BUTTONS, 1, &style)?.into(),
            "text_input" => kind = choice(&v["style"], &INPUTS, 1, &style)?.into(),
            "menu_action_item" if v.get("style").is_none() => v["style"] = json!(1),
            _ => {}
        }
        let k = kind.as_str();
        // Embed Generator omits animated for static custom emoji.
        if let Some(emoji) = v.get_mut("emoji").and_then(Value::as_object_mut)
            && emoji.contains_key("id")
        {
            emoji.entry("animated").or_insert(Value::Bool(false));
        }
        if k == "string_select"
            && v.get("custom_id").is_none()
            && v["options"]
                .as_array()
                .is_some_and(|options| options.iter().any(|o| o.get("action_set_id").is_some()))
        {
            let id = component_id.ok_or_else(|| {
                Error(format!("{path}.id: required to generate select custom_id"))
            })?;
            v["custom_id"] = json!(format!("select_{id}"));
        }
        let option = parent == "string_select" && k == "option";
        if BUTTONS.contains(&k) || k == "menu_action_item" || option {
            let obj = v
                .as_object_mut()
                .ok_or_else(|| Error(format!("{path}: expected object")))?;
            if let Some(value) = obj.remove("action_set_id") {
                let key = format!("{path}.action_set_id");
                let id = string(&value, &key)?;
                let target = if option { "value" } else { "custom_id" };
                require(
                    !obj.contains_key(target),
                    format!("{key}: conflicts with {target}"),
                )?;
                require(
                    self.actions
                        .as_mut()
                        .and_then(|sets| sets.remove(id))
                        .is_some(),
                    format!("{key}: missing or repeated action set"),
                )?;
                obj.insert(target.into(), value);
            }
            if BUTTONS.contains(&k)
                && obj.get("label").is_some_and(|v| v == "")
                && obj.contains_key("emoji")
            {
                obj.remove("label");
            }
        }
        let fields =
            component_fields(parent, k, self.modal).map_err(|e| Error(format!("{path}: {e}")))?;
        if self.modal && parent == "label" && fields.contains(&"custom_id") {
            string(&v["custom_id"], &format!("{path}.custom_id"))?;
        }
        // Only a validated Label child can carry this redundant editor flag.
        if self.modal
            && parent == "label"
            && !fields.contains(&"disabled")
            && let Some(warnings) = &mut self.warnings
            && let Some(value) = v.as_object_mut().unwrap().remove("disabled")
        {
            require(
                value.is_boolean(),
                format!("{path}.disabled: expected boolean"),
            )?;
            warnings.push(ImportWarning {
                path: format!("{path}.disabled"),
                reason: "Modal fields do not support disabled",
            });
        }
        let mut args = vec![];
        for field in fields {
            let key = match field {
                "title" => "label",
                "color" => "accent_color",
                "url" if k == "file" => "file",
                "url" if matches!(k, "media" | "thumbnail") => "media",
                _ => field,
            };
            if let Some(x) = v.get(key) {
                let mut p = format!("{path}.{key}");
                let x = if matches!(key, "file" | "media") {
                    p.push_str(".url");
                    &x["url"]
                } else {
                    x
                };
                args.push(format!("{field}={}", self.literal(k, field, x, &p)?));
            }
        }
        let indent = "    ".repeat(depth);
        out.push_str(&format!("{indent}{k}"));
        let block = !schema::schema(k).unwrap().2.is_empty();
        if !args.is_empty() || !block {
            out.push_str(&format!("({})", args.join(", ")))
        }
        if block {
            out.push_str(" {\n");
            self.children(k, v, path, depth + 1, out)?;
            out.push_str(&format!("{indent}}}"));
        }
        out.push('\n');
        Ok(())
    }
    fn children(
        &mut self,
        parent: &str,
        v: &mut Value,
        path: &str,
        depth: usize,
        out: &mut String,
    ) -> Result<()> {
        if parent == "label" {
            return self.node(
                parent,
                &mut v["component"],
                &format!("{path}.component"),
                depth,
                out,
            );
        }
        let key = match parent {
            "string_select" | "radio_group" | "checkbox_group" => "options",
            "media_gallery" | "collapsible" => "items",
            "overflow_menu" => "groups",
            _ => "components",
        };
        let list = v
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| Error(format!("{path}.{key}: expected nonempty array")))?;
        for (i, child) in list.iter_mut().enumerate() {
            self.node(parent, child, &format!("{path}.{key}[{i}]"), depth, out)?
        }
        if parent == "section" {
            self.node(
                parent,
                &mut v["accessory"],
                &format!("{path}.accessory"),
                depth,
                out,
            )?
        }
        Ok(())
    }
}

// Compare every field, including nested metadata, except generated component IDs.
fn compare(a: &Value, b: &Value, path: &str) -> Result<()> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (key, val) in x {
                let p = format!("{path}.{key}");
                compare(
                    val,
                    y.get(key)
                        .ok_or_else(|| Error(format!("{p}: unsupported field")))?,
                    &p,
                )?;
            }
            for key in y.keys() {
                require(
                    x.contains_key(key) || (key == "id" && b["type"].is_number()),
                    format!("{path}.{key}: missing field"),
                )?;
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (a, b)) in x.iter().zip(y).enumerate() {
                compare(a, b, &format!("{path}[{i}]"))?
            }
        }
        _ => require(
            a == b,
            format!("{path}: cannot represent value without changes"),
        )?,
    }
    Ok(())
}

/// Convert a Components V2 message or modal to a checked literal template named Imported.
pub fn import_json(raw: &str) -> Result<String> {
    convert(raw, false).map(|result| result.source)
}

/// Allow redundant modal field flags and report every omission.
pub fn import_json_normalized(raw: &str) -> Result<Imported> {
    convert(raw, true)
}

fn convert(raw: &str, normalize: bool) -> Result<Imported> {
    require(raw.len() <= LIMIT, "$: JSON exceeds 1 MiB")?;
    let text = chat_json(raw);
    let mut parser = serde_json::Deserializer::from_str(&text);
    let mut root = Depth(0).deserialize(&mut parser)?;
    parser.end()?;
    require(root.is_object(), "$: expected payload object")?;
    let path = if root.get("type").is_some() || root.get("data").is_some() {
        require(root["type"] == 9, "$.type: expected modal response type 9")?;
        require(root["data"].is_object(), "$.data: expected modal object")?;
        for key in root.as_object().unwrap().keys() {
            require(
                matches!(key.as_str(), "type" | "data"),
                format!("$.{key}: unsupported field"),
            )?;
        }
        root = root["data"].take();
        "$.data"
    } else {
        "$"
    };
    let modal = path == "$.data" || root.get("title").is_some() || root.get("custom_id").is_some();
    let mut out = if modal {
        format!(
            "modal Imported(title={}, custom_id={}) {{\n",
            quote(string(&root["title"], &format!("{path}.title"))?),
            quote(string(&root["custom_id"], &format!("{path}.custom_id"))?)
        )
    } else {
        if root.get("flags").is_none() {
            root["flags"] = json!(32768)
        }
        require(root["flags"] == 32768, "$.flags: expected 32768")?;
        "message Imported {\n".into()
    };
    // Sender overrides belong to webhook transport, outside the rendered message.
    let mut sender = Vec::new();
    if !modal {
        for field in ["username", "avatar_url"] {
            if let Some(value) = root.as_object_mut().unwrap().remove(field) {
                string(&value, &format!("$.{field}"))?;
                sender.push(format!("{field}={value}"));
            }
        }
        if !sender.is_empty() {
            out.pop();
            out.push_str(&format!(
                " // Webhook only (set separately): {}\n",
                sender.join(", ")
            ));
        }
    }
    let mut state = Import {
        warnings: normalize.then(Vec::new),
        actions: if modal {
            None
        } else {
            message_metadata(&mut root)?
        },
        schema: serde_json::from_str(SCHEMA_JSON)?,
        modal,
        ids: HashSet::new(),
        constants: vec![],
        count: 0,
    };
    state.children(
        if modal { "modal" } else { "message" },
        &mut root,
        path,
        1,
        &mut out,
    )?;
    out.push_str("}\n");
    if let Some((id, _)) = state.actions.as_ref().and_then(|sets| sets.iter().next()) {
        return fail(format!("$.actions.{id}: unreferenced action set"));
    }
    out.insert_str(0, &state.constants.concat());

    let rendered = compile(&out)
        .and_then(|p| p.render("Imported", ()))
        .map_err(|e| Error(format!("{path}.components: {e}")))?;
    compare(&root, &rendered, path)?;
    Ok(Imported {
        source: out,
        warnings: state.warnings.unwrap_or_default(),
    })
}
