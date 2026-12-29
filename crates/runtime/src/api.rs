//! JSON builders and shared syntax for argument lists.
use super::*;
#[doc(hidden)]
pub fn __value(v: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(v)?)
}
#[doc(hidden)]
pub fn __object(fields: Vec<(&str, Result<Value>)>) -> Result<Value> {
    let mut o = Obj::new();
    for (k, v) in fields {
        if o.insert(k.into(), v?).is_some() {
            return fail(format!("duplicate argument {k}"));
        }
    }
    Ok(Value::Object(o))
}
#[doc(hidden)]
pub fn __array(items: Vec<Result<Value>>) -> Result<Value> {
    Ok(Value::Array(items.into_iter().collect::<Result<_>>()?))
}
#[doc(hidden)]
#[macro_export]
macro_rules! __items {
 (@obj [$($out:tt)*])=>{$crate::__object(vec![$($out)*])};
 (@obj [$($out:tt)*] , $($rest:tt)*)=>{$crate::__items!(@obj [$($out)*] $($rest)*)};
 (@obj [$($out:tt)*] $k:ident : {$($v:tt)*}, $($rest:tt)*)=>{$crate::__items!(@obj [$($out)* (stringify!($k),$crate::__items!(@obj [] $($v)*,)),] $($rest)*)};
 (@obj [$($out:tt)*] $k:ident : [$($v:tt)*], $($rest:tt)*)=>{$crate::__items!(@obj [$($out)* (stringify!($k),$crate::__items!(@arr [] $($v)*,)),] $($rest)*)};
 (@obj [$($out:tt)*] $k:ident : vec![], $($rest:tt)*)=>{$crate::__items!(@obj [$($out)* (stringify!($k),$crate::__array(vec![])),] $($rest)*)};
 (@obj [$($out:tt)*] $k:ident : $v:expr, $($rest:tt)*)=>{$crate::__items!(@obj [$($out)* (stringify!($k),$crate::__value(&$v)),] $($rest)*)};
 (@obj [$($out:tt)*] $k:ident, $($rest:tt)*)=>{$crate::__items!(@obj [$($out)* (stringify!($k),$crate::__value(&$k)),] $($rest)*)};
 (@arr [$($out:tt)*])=>{$crate::__array(vec![$($out)*])};
 (@arr [$($out:tt)*] , $($rest:tt)*)=>{$crate::__items!(@arr [$($out)*] $($rest)*)};
 (@arr [$($out:tt)*] vec![], $($rest:tt)*)=>{$crate::__items!(@arr [$($out)* $crate::__array(vec![]),] $($rest)*)};
 (@arr [$($out:tt)*] [$($v:tt)*], $($rest:tt)*)=>{$crate::__items!(@arr [$($out)* $crate::__items!(@arr [] $($v)*,),] $($rest)*)};
 (@arr [$($out:tt)*] {$($v:tt)*}, $($rest:tt)*)=>{$crate::__items!(@arr [$($out)* $crate::__items!(@obj [] $($v)*,),] $($rest)*)};
 (@arr [$($out:tt)*] $v:expr, $($rest:tt)*)=>{$crate::__items!(@arr [$($out)* $crate::__value(&$v),] $($rest)*)};
}
#[doc(hidden)]
#[macro_export]
macro_rules! __args {
 () => {$crate::__array(vec![])};
 ({$($v:tt)*} $(,)?)=>{$crate::__items!(@obj [] $($v)*,)};
 ([$($v:tt)*] $(,)?)=>{$crate::__items!(@arr [] $($v)*,)};
 ($v:expr $(,)?)=>{$crate::__value(&$v)};
 ($($v:tt)+)=>{$crate::__items!(@arr [] $($v)+,)};
}
#[doc(hidden)]
pub async fn __payload(path: impl AsRef<str>, args: Result<Value>, kind: &str) -> Result<Value> {
    let kind = match kind {
        "message" | "followup" => Kind::Message,
        "ephemeral" => Kind::Ephemeral,
        "modal" => Kind::Modal,
        "response" => Kind::Response,
        "ephemeral_response" => Kind::Private,
        "update" => Kind::Update,
        "open_modal" => Kind::Open,
        _ => Kind::Render,
    };
    engine()?.payload(path.as_ref(), args?, kind).await
}
macro_rules! endpoint{
 ($name:ident,$doc:literal,$d:tt)=>{
 #[doc=$doc]
 pub async fn $name(path:&str,args:impl Serialize)->Result<Value>{__payload(path,__value(args),stringify!($name)).await}
 #[doc=$doc]
 #[macro_export]
 macro_rules! $name{
 ($d path:expr $d(, $d($d args:tt)*)?)=>{$crate::__payload($d path,$crate::__args!($d($d($d args)*)?),stringify!($name))};
 }
 };
}
endpoint!(render,"Render a message or modal, using the global engine.",$);
endpoint!(message,"Render a message payload with the Components V2 flag.",$);
endpoint!(ephemeral,"Render private interaction data with the ephemeral flag.",$);
endpoint!(modal,"Render the data for a modal.",$);
endpoint!(response,"Render a type 4 interaction response.",$);
endpoint!(ephemeral_response,"Render a private type 4 interaction response.",$);
endpoint!(update,"Render a type 7 component update.",$);
endpoint!(open_modal,"Render a type 9 interaction response.",$);
endpoint!(followup,"Render a follow-up webhook message.",$);
/// Build a reply to a Discord message ID.
pub async fn reply(id: u64, path: &str, args: impl Serialize) -> Result<Value> {
    __reply(id, path, __value(args)).await
}
#[doc(hidden)]
pub async fn __reply(id: u64, path: impl AsRef<str>, args: Result<Value>) -> Result<Value> {
    require(id != 0, "invalid message id")?;
    let mut v = __payload(path, args, "message").await?;
    v["message_reference"] = json!({"message_id":id.to_string()});
    Ok(v)
}
/// Build a reply with `reply!(message_id, "file/Name", { name })`.
#[macro_export]
macro_rules! reply{($id:expr,$path:expr $(,$($args:tt)*)?)=>{$crate::__reply($id,$path,$crate::__args!($($($args)*)?))}}
