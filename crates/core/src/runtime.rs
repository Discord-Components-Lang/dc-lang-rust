//! Runtime environments belong to a single render, including loop variables.
use super::*;
pub(crate) fn entity(t: &str) -> bool {
    matches!(t, "Role" | "User" | "Mentionable" | "Category" | "Channel")
}
pub(crate) fn builtin(t: &str) -> bool {
    entity(t)
        || matches!(
            t,
            "String" | "List" | "Timestamp" | "Color" | "Int" | "Bool" | "Float" | "ChannelType"
        )
}
pub(crate) fn inner(mut t: &str) -> &str {
    while let Some(i) = t.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
        t = i
    }
    t
}
pub(crate) fn infer(v: &Value) -> Result<String> {
    Ok(match v {
        Value::Bool(_) => "Bool".into(),
        Value::String(_) => "String".into(),
        Value::Number(n) => if n.is_f64() { "Float" } else { "Int" }.into(),
        Value::Array(a) if !a.is_empty() => format!("List<{}>", infer(&a[0])?),
        _ => return fail("explicit type required"),
    })
}
fn lookup<'a>(env: &'a Obj, path: &str) -> Result<&'a Value> {
    let mut it = path.split('.');
    let mut v = env.get(it.next().unwrap());
    for k in it {
        v = v.and_then(|v| v.get(k))
    }
    v.ok_or_else(|| Error(format!("unknown path {path}")))
}
fn display(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(_) | Value::Bool(_) => Ok(v.to_string()),
        _ => v["mention"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error("expected scalar value".into())),
    }
}
impl Expr {
    pub(crate) fn eval(&self, env: &Obj) -> Result<Value> {
        Ok(match self {
            Self::Lit(v) => v.clone(),
            Self::Path(path) => lookup(env, path)?.clone(),
            Self::String(parts) => {
                let mut s = String::new();
                for p in parts {
                    match p {
                        Part::Text(t) => s.push_str(t),
                        Part::Var(path) => s.push_str(&display(lookup(env, path)?)?),
                    }
                    require(s.len() < 1_000_000, "interpolation too long")?
                }
                Value::String(s)
            }
            Self::List(list) => {
                Value::Array(list.iter().map(|x| x.eval(env)).collect::<Result<_>>()?)
            }
            Self::Call(k, a) if k == "rgb" => {
                let mut n = 0;
                for x in a {
                    let b = x
                        .eval(env)?
                        .as_u64()
                        .filter(|v| *v <= 255)
                        .ok_or_else(|| Error("invalid RGB channel".into()))?;
                    n = n * 256 + b;
                }
                json!(n)
            }
            Self::Call(_, a) => {
                let val = a[0].eval(env)?;
                let s = val.as_str().unwrap_or("").trim_start_matches('#');
                require(
                    s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()),
                    "expected #RRGGBB",
                )?;
                json!(u32::from_str_radix(s, 16).map_err(|_| Error("invalid hex".into()))?)
            }
        })
    }
}
fn condition(x: &Expr, cmp: &Option<(String, Expr)>, env: &Obj) -> Result<bool> {
    let a = x.eval(env)?;
    let Some((op, r)) = cmp else {
        return a.as_bool().ok_or_else(|| Error("expected Bool".into()));
    };
    let b = r.eval(env)?;
    if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
        return Ok(match op.as_str() {
            "==" => a == b,
            "!=" => a != b,
            ">" => a > b,
            "<" => a < b,
            ">=" => a >= b,
            _ => a <= b,
        });
    }
    require(
        (a.is_string() && b.is_string() || a.is_boolean() && b.is_boolean())
            && matches!(op.as_str(), "==" | "!="),
        "incompatible comparison",
    )?;
    Ok((a == b) == (op == "=="))
}
impl Program {
    pub(crate) fn check_type(
        &self,
        t: &str,
        path: &mut Vec<String>,
        done: &mut HashSet<String>,
    ) -> Result<()> {
        let t = inner(t);
        if done.contains(t) || builtin(t) && t != "List" && t != "Color" {
            return Ok(());
        }
        require(
            path.len() < 32 && !path.iter().any(|k| k == t),
            "cyclic or deeply nested structure",
        )?;
        path.push(t.into());
        for (_, ty) in self
            .types
            .get(t)
            .ok_or_else(|| Error(format!("unknown type {t}")))?
        {
            self.check_type(ty, path, done)?
        }
        path.pop();
        done.insert(t.into());
        Ok(())
    }
    pub(crate) fn convert(&self, t: &str, mut v: Value) -> Result<Value> {
        if let Some(inner) = t.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
            let list = v
                .as_array_mut()
                .ok_or_else(|| Error(format!("expected {t}")))?;
            for val in list {
                *val = self.convert(inner, val.take())?
            }
            return Ok(v);
        }
        if let Some(fields) = self.types.get(t) {
            let mut obj = Obj::new();
            for (k, ty) in fields {
                let val = v
                    .get_mut(k)
                    .ok_or_else(|| Error(format!("missing {t}.{k}")))?;
                obj.insert(k.clone(), self.convert(ty, val.take())?);
            }
            return Ok(Value::Object(obj));
        }
        if entity(t) {
            let raw = v["id"].as_str().map(str::to_owned).unwrap_or_else(|| {
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            });
            let kind = match t {
                "Mentionable" => v["type"]
                    .as_str()
                    .or_else(|| raw.split_once(':').map(|x| x.0))
                    .unwrap_or("user"),
                "User" => "user",
                "Role" => "role",
                _ => "channel",
            };
            let id = if t == "Mentionable" {
                raw.split_once(':').map_or(raw.as_str(), |x| x.1)
            } else {
                &raw
            };
            require(
                id.bytes().all(|b| b.is_ascii_digit())
                    && id.parse::<u64>().is_ok_and(|n| n > 0)
                    && (t != "Mentionable" || matches!(kind, "role" | "user")),
                format!("invalid {t} ID"),
            )?;
            let tag = match kind {
                "user" => "@",
                "role" => "@&",
                _ => "#",
            };
            return Ok(json!({"id":id,"type":kind,"mention":format!("<{tag}{id}>")}));
        }
        let valid = match t {
            "String" => v.is_string(),
            "Bool" => v.is_boolean(),
            "Float" => v.is_number(),
            "Int" => v.as_i64().is_some_and(|x| i32::try_from(x).is_ok()),
            "Timestamp" => v
                .as_i64()
                .is_some_and(|x| x.unsigned_abs() <= 8640000000000),
            "Color" => v.as_u64().is_some_and(|x| x <= 0xffffff),
            "ChannelType" => v.as_str().and_then(components::channel).is_some(),
            _ => false,
        };
        require(valid, format!("expected {t}"))?;
        Ok(v)
    }
    /// Iterate over names accepted by this program.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.templates.keys().map(String::as_str)
    }
    /// Render without I/O. Arrays bind by position and objects bind by name.
    pub fn render(&self, name: &str, args: impl Serialize) -> Result<Value> {
        self.execute(name, serde_json::to_value(args)?)
            .map_err(|e| Error(format!("{name}: {e}")))
    }
    pub(crate) fn execute(&self, name: &str, args: Value) -> Result<Value> {
        let template = self
            .templates
            .get(name)
            .ok_or_else(|| Error(format!("unknown template {name}")))?;
        let mut root = if template.modal {
            json!({"title":name,"custom_id":name})
        } else {
            json!({"flags":32768})
        };
        let mut env = self.bind(template, args, &mut root)?;
        let mut state = State {
            program: self,
            modal: template.modal,
            count: 0,
            steps: 0,
            length: 0,
            custom: HashSet::new(),
        };
        let mut children = Vec::new();
        state.body(&template.body, &mut env, &mut children)?;
        require(
            !children.is_empty() && (!template.modal || children.len() <= 5),
            "invalid root component count",
        )?;
        if template.modal {
            components::length(&root, "title", 45)?;
            components::length(&root, "custom_id", 100)?;
        }
        root["components"] = Value::Array(children);
        Ok(root)
    }
    fn bind(&self, template: &Template, args: Value, root: &mut Value) -> Result<Obj> {
        let mut env = self.constants.clone();
        let (mut named, mut pos) = match args {
            Value::Object(o) => (o, vec![]),
            Value::Array(a) => (Obj::new(), a),
            Value::Null => (Obj::new(), vec![]),
            v => (Obj::new(), vec![v]),
        };
        pos.reverse();
        for p in &template.params {
            let k = &p.name;
            let supplied = if p.header {
                None
            } else {
                named.remove(k).or_else(|| pos.pop())
            };
            let v = match supplied {
                Some(v) => v,
                None => p
                    .default
                    .as_ref()
                    .ok_or_else(|| Error(format!("missing argument {k}")))?
                    .eval(&env)?,
            };
            if p.header {
                root[k] = v;
                continue;
            }
            let ty = if p.ty.is_empty() {
                infer(&v)?
            } else {
                p.ty.clone()
            };
            let v = self
                .convert(&ty, v)
                .map_err(|e| Error(format!("{k}: {e}")))?;
            env.insert(k.clone(), v);
        }
        require(
            pos.is_empty() && named.is_empty(),
            "unknown or excess arguments",
        )?;
        Ok(env)
    }
}
struct State<'a> {
    program: &'a Program,
    modal: bool,
    count: u32,
    steps: usize,
    length: usize,
    custom: HashSet<String>,
}
impl State<'_> {
    fn body(&mut self, nodes: &[Node], env: &mut Obj, out: &mut Vec<Value>) -> Result<()> {
        for n in nodes {
            match n {
                Node::If(neg, x, cmp, yes, no) => self.body(
                    if condition(x, cmp, env)? ^ neg {
                        yes
                    } else {
                        no
                    },
                    env,
                    out,
                )?,
                Node::For(idx, key, expr, body, empty) => {
                    let Value::Array(items) = expr.eval(env)? else {
                        return fail("expected list");
                    };
                    if items.is_empty() {
                        self.body(empty, env, out)?;
                        continue;
                    }
                    let old = env.remove(key);
                    let old_idx = idx.as_ref().and_then(|k| env.remove(k));
                    for (i, item) in items.into_iter().enumerate() {
                        self.steps += 1;
                        require(self.steps <= 512, "loop limit exceeded")?;
                        if let Some(k) = idx {
                            env.insert(k.clone(), json!(i));
                        }
                        env.insert(key.clone(), item);
                        self.body(body, env, out)?;
                    }
                    env.remove(key);
                    if let Some(v) = old {
                        env.insert(key.clone(), v);
                    }
                    if let Some(k) = idx {
                        env.remove(k);
                        if let Some(v) = old_idx {
                            env.insert(k.clone(), v);
                        }
                    }
                }
                Node::Invoke(_, name, args) => {
                    self.steps += 1;
                    require(self.steps <= 512, "component expansion limit exceeded")?;
                    let t = &self.program.fragments[name];
                    let mut values = Obj::new();
                    for (k, x) in args {
                        values.insert(k.clone(), x.eval(env)?);
                    }
                    let mut local =
                        self.program
                            .bind(t, Value::Object(values), &mut Value::Null)?;
                    self.body(&t.body, &mut local, out)?;
                }
                Node::Component(kind, args, body) => {
                    let mut obj = json!({});
                    let (code, _, _) = components::schema(kind).unwrap();
                    if code > 0 {
                        self.count += 1;
                        require(self.count <= 40, "component limit exceeded")?;
                        obj["type"] = json!(code);
                        obj["id"] = json!(self.count);
                    }
                    for (k, x) in args {
                        obj[k] = x.eval(env)?;
                    }
                    let mut children = Vec::new();
                    self.body(body, env, &mut children)?;
                    components::assemble(kind, &mut obj, children, self.modal)
                        .map_err(|e| Error(format!("{kind}: {e}")))?;
                    if let Some(id) = obj["custom_id"].as_str() {
                        require(self.custom.insert(id.into()), "duplicate custom_id")?;
                    }
                    if let Some(s) = obj["content"].as_str() {
                        self.length += s.encode_utf16().count();
                        require(self.length <= 4000, "text exceeds 4000 characters")?
                    }
                    out.push(obj);
                }
            }
        }
        Ok(())
    }
}

impl Program {
    /// Render every declaration whose arguments all have defaults.
    pub fn validate_defaults(&self) -> Result<()> {
        for (name, t) in &self.templates {
            if t.params.iter().all(|arg| arg.default.is_some()) {
                self.execute(name, Value::Null)?;
            }
        }
        Ok(())
    }
}
