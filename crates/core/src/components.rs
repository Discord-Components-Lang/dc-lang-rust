//! Component validation and JSON assembly using the shared language schema.
use super::*;
use crate::schema::{BUTTONS, INPUTS, SIZES};
pub(crate) use crate::schema::{channel, schema};
pub(crate) fn canonical(k: &str) -> &str {
    if BUTTONS.contains(&k) {
        "button"
    } else if INPUTS.contains(&k) {
        "text_input"
    } else {
        k
    }
}
pub(crate) fn fields(parent: &str, k: &str, modal: bool) -> Result<Vec<&'static str>> {
    if parent == "component" {
        return crate::schema::COMPONENT_PARENTS
            .iter()
            .find_map(|p| fields(p, k, false).ok())
            .ok_or_else(|| Error(format!("{k} not allowed in component")));
    }
    let (_, _, kids) = schema(parent).ok_or_else(|| Error("unknown parent".into()))?;
    require(
        !matches!(k, "button" | "text_input") && kids.split_whitespace().any(|c| c == canonical(k)),
        format!("{k} not allowed in {parent}"),
    )?;
    let fields = match k {
        "premium" => "sku_id disabled",
        "link" => "title url emoji disabled",
        _ if BUTTONS.contains(&k) => "title custom_id emoji disabled",
        _ if INPUTS.contains(&k) => "custom_id placeholder value min_length max_length required",
        "option" if parent != "string_select" => "title value description default",
        _ => schema(k).unwrap().1,
    };
    Ok(fields
        .split_whitespace()
        .filter(|x| !k.ends_with("_select") || *x != if modal { "disabled" } else { "required" })
        .collect())
}
pub(crate) fn enumeration(s: &str) -> bool {
    channel(s).is_some()
        || SIZES.contains(&s)
        || matches!(
            s,
            "DEFAULT" | "DANGER" | "LINK" | "IMAGE" | "AUDIO" | "VIDEO"
        )
}
pub(crate) fn check_arg(kind: &str, key: &str, t: &str) -> Result<()> {
    let ok = match key {
        "channel_types" | "file_types" | "default_values" => t.starts_with("List<") || t.is_empty(),
        "min_values" | "max_values" | "min_length" | "max_length" => t == "Int",
        "color" => matches!(t, "Int" | "Color"),
        "default" if kind == "color_picker" => matches!(t, "Int" | "Color"),
        "default" | "required" | "disabled" | "divider" | "spoiler" | "expanded" => t == "Bool",
        _ => t == "String",
    };
    require(ok, format!("invalid {t} for {kind}.{key}"))
}
pub(crate) fn required(k: &str, args: &[(String, Expr)], children: bool) -> Result<()> {
    let has = |key: &str| args.iter().any(|(s, _)| s == key);
    let ok = match k {
        "premium" => has("sku_id"),
        "link" => has("url") && (has("title") || has("emoji")),
        _ if BUTTONS.contains(&k) => has("custom_id") && (has("title") || has("emoji")),
        "text" => has("content"),
        "thumbnail" | "file" | "media" => has("url"),
        "option" => has("value") && has("title"),
        "label" | "item" => has("title"),
        "menu_action_item" => has("title") && (has("url") ^ has("custom_id")),
        _ => !schema(k).unwrap().1.contains("custom_id") || has("custom_id"),
    };
    require(ok, format!("missing required argument for {k}"))?;
    require(
        children != schema(k).unwrap().2.is_empty(),
        format!("unexpected or missing children for {k}"),
    )
}
pub(crate) fn length(o: &Value, k: &str, max: usize) -> Result<()> {
    require(
        o[k].as_str()
            .is_some_and(|s| !s.is_empty() && s.encode_utf16().count() <= max),
        format!("{k} requires 1..={max} characters"),
    )
}
fn emoji_text(s: &str) -> String {
    use std::sync::LazyLock;
    static EMOJI: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let mut m = HashMap::new();
        for row in include_str!("discord-emoji.tsv").lines() {
            let mut cols = row.split('\t');
            let e = cols.next().unwrap();
            for key in cols {
                m.insert(key, e);
            }
        }
        m
    });
    let mut out = String::new();
    let mut tail = s;
    while let Some((head, rest)) = tail.split_once(':') {
        out.push_str(head);
        if !head.ends_with('<')
            && !head.ends_with("<a")
            && let Some((name, after)) = rest.split_once(':')
            && let Some(e) = EMOJI.get(name)
        {
            out.push_str(e);
            tail = after;
        } else {
            out.push(':');
            tail = rest;
        }
    }
    out.push_str(tail);
    out
}
fn number(o: &Value, k: &str, def: u64, low: u64, high: u64) -> Result<u64> {
    match o.get(k) {
        None => Ok(def),
        Some(v) => v
            .as_u64()
            .filter(|n| (low..=high).contains(n))
            .ok_or_else(|| Error(format!("invalid {k}"))),
    }
}
fn choice(o: &mut Value, key: &str, allowed: &[&str], offset: usize) -> Result<()> {
    if let Some(val) = o.get_mut(key) {
        let i = allowed
            .iter()
            .position(|v| val == v)
            .ok_or_else(|| Error(format!("invalid {key}")))?;
        *val = json!(i + offset)
    }
    Ok(())
}
pub(crate) fn assemble(k: &str, o: &mut Value, mut kids: Vec<Value>, modal: bool) -> Result<()> {
    let n = kids.len();
    for key in ["content", "description", "title", "placeholder", "emoji"] {
        if let Some(s) = o[key].as_str()
            && s.contains(':')
        {
            o[key] = json!(emoji_text(s))
        }
    }
    for (field, max) in [
        ("custom_id", 100),
        (
            "description",
            if matches!(k, "media" | "thumbnail") {
                1024
            } else {
                100
            },
        ),
        (
            "placeholder",
            if k.ends_with("_select") { 150 } else { 100 },
        ),
        (
            "title",
            match k {
                "label" => 45,
                "option" | "item" => 100,
                _ => 80,
            },
        ),
    ] {
        if o.get(field).is_some() {
            length(o, field, max)?
        }
    }
    if let Some(s) = o["emoji"].as_str() {
        o["emoji"] = if let Some(tag) = s.strip_prefix('<').and_then(|x| x.strip_suffix('>')) {
            let parts: Vec<_> = tag.split(':').collect();
            require(
                parts.len() == 3 && matches!(parts[0], "" | "a") && parts[2].parse::<u64>().is_ok(),
                "invalid custom emoji",
            )?;
            json!({"name":parts[1],"id":parts[2],"animated":parts[0]=="a"})
        } else {
            require(
                !s.is_empty() && !(s.starts_with(':') && s.ends_with(':')),
                "invalid emoji",
            )?;
            json!({"name":s})
        };
    }
    if o.get("title").is_some() {
        o["label"] = o["title"].take();
        o.as_object_mut().unwrap().remove("title");
    }
    choice(o, "spacing", &["SMALL", "LARGE"], 1)?;
    choice(o, "size", &SIZES, 0)?;
    choice(o, "style", &["DEFAULT", "DANGER", "LINK"], 1)?;
    if let Some(list) = o.get_mut("channel_types").and_then(Value::as_array_mut) {
        let mut seen = HashSet::new();
        for x in list {
            *x = json!(
                x.as_str()
                    .and_then(channel)
                    .ok_or_else(|| Error("invalid channel type".into()))?
            );
            require(seen.insert(x.as_u64()), "duplicate channel type")?;
        }
    }
    if let Some(list) = o.get_mut("file_types").and_then(Value::as_array_mut) {
        require(list.len() <= 10, "too many file types")?;
        for x in list {
            let s = x.as_str().unwrap_or("");
            require(
                matches!(s, "IMAGE" | "VIDEO" | "AUDIO") || s.starts_with('.') && s.len() > 1,
                "invalid file type",
            )?;
            *x = json!(s.to_ascii_lowercase())
        }
    }
    let limit = if k.ends_with("_select") { 25 } else { 10 };
    let min = number(o, "min_values", 1, 0, limit)?;
    let max = number(
        o,
        "max_values",
        if k == "checkbox_group" { n as u64 } else { 1 },
        1,
        limit,
    )?;
    require(
        min <= max && (!modal || min != 0 || o["required"] == false),
        "invalid selection limits",
    )?;
    if let Some(list) = o.get_mut("default_values").and_then(Value::as_array_mut) {
        require(
            (min..=max).contains(&(list.len() as u64)),
            "invalid defaults count",
        )?;
        for x in list {
            require(
                match k {
                    "role_select" => x["type"] == "role",
                    "user_select" => x["type"] == "user",
                    "channel_select" => x["type"] == "channel",
                    _ => x["type"] == "role" || x["type"] == "user",
                },
                "invalid default value type",
            )?;
            *x = json!({"id":x["id"],"type":x["type"]})
        }
    }
    match canonical(k) {
        "container" | "action_row" | "item" | "group" => {
            require(n > 0, "empty block")?;
            if k == "container" && o.get("color").is_some() {
                o["accent_color"] = json!(number(o, "color", 0, 0, 0xffffff)?);
                o.as_object_mut().unwrap().remove("color");
            }
            if k == "action_row" {
                require(
                    n <= 5 && (n == 1 || kids.iter().all(|c| c["type"] == 2 || c["type"] == 25)),
                    "invalid row",
                )?
            }
            o["components"] = Value::Array(kids)
        }
        "section" => {
            let i = kids
                .iter()
                .position(|c| c["type"] != 10)
                .ok_or_else(|| Error("missing accessory".into()))?;
            o["accessory"] = kids.remove(i);
            require(
                (2..=4).contains(&n) && kids.iter().all(|c| c["type"] == 10),
                "invalid section",
            )?;
            o["components"] = Value::Array(kids)
        }
        "label" => {
            require(n == 1, "expected one input")?;
            o["component"] = kids.remove(0)
        }
        "overflow_menu" => {
            require(
                n > 0
                    && kids
                        .iter()
                        .filter_map(|c| c["components"].as_array())
                        .map(Vec::len)
                        .sum::<usize>()
                        <= 8,
                "invalid menu",
            )?;
            o["groups"] = Value::Array(kids)
        }
        "collapsible" | "media_gallery" => {
            require((1..=10).contains(&n), "expected 1..10 items")?;
            o["items"] = Value::Array(kids)
        }
        "option" => length(o, "value", 100)?,
        "color_picker" => {
            number(o, "default", 0, 0, 0xffffff)?;
        }
        "text" => length(o, "content", 4000)?,
        "text_input" => {
            o["style"] = json!(if k == "short" { 1 } else { 2 });
            let max = number(o, "max_length", 4000, 1, 4000)?;
            require(
                number(o, "min_length", 0, 0, 4000)? <= max
                    && o["value"].as_str().unwrap_or("").encode_utf16().count() <= max as usize,
                "invalid input length",
            )?;
        }
        "button" | "menu_action_item" => {
            if let Some(i) = BUTTONS.iter().position(|b| *b == k) {
                o["style"] = json!(i + 1)
            } else if o["style"].is_null() {
                o["style"] = json!(1)
            }
            let link = k == "link" || k == "menu_action_item" && o["style"] == 3;
            if link {
                length(o, "url", 512)?;
                let url = o["url"].as_str().unwrap();
                require(
                    ["http://", "https://", "discord://"]
                        .iter()
                        .any(|p| url.starts_with(p) && url.len() > p.len())
                        && !url.contains(char::is_whitespace)
                        && o["custom_id"].is_null(),
                    "invalid link",
                )?;
            } else if k == "premium" {
                require(
                    o["sku_id"].as_str().is_some_and(|s| {
                        s.len() <= 20
                            && s.bytes().all(|b| b.is_ascii_digit())
                            && s.parse::<u64>().is_ok_and(|v| v > 0)
                    }),
                    "invalid sku_id",
                )?
            } else {
                length(o, "custom_id", 100)?;
                require(o["url"].is_null(), "url requires link")?
            }
        }
        "media" | "file" | "thumbnail" => {
            let url = o.as_object_mut().unwrap().remove("url").unwrap_or_default();
            let s = url.as_str().unwrap_or("");
            require(
                !s.contains(char::is_whitespace)
                    && (s.starts_with("attachment://")
                        || k != "file" && (s.starts_with("https://") || s.starts_with("http://"))),
                "invalid media URL",
            )?;
            o[if k == "file" { "file" } else { "media" }] = json!({"url":url});
        }
        "string_select" | "radio_group" | "checkbox_group" => {
            let mut seen = HashSet::new();
            require(
                n >= if k == "radio_group" { 2 } else { 1 }
                    && n <= limit as usize
                    && max <= n as u64
                    && kids.iter().filter(|v| v["default"] == true).count() <= max as usize
                    && kids.iter().all(|v| seen.insert(v["value"].as_str())),
                "invalid options",
            )?;
            o["options"] = Value::Array(kids)
        }
        _ => {}
    }
    Ok(())
}
