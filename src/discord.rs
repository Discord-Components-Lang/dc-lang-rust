//! One transport for Serenity and Poise. Macros bind to the application's version
//! of the HTTP client, so enabling this feature pulls in no second SDK.
//! Use `send!(http, channel_id, "file/Name", { name })` with Serenity, or
//! `send!(ctx => "file/Name", { name })` with Poise. All operations return
//! `dcl::Result<()>`. Attachment uploads are handled separately by the caller.
#[doc(hidden)]
#[macro_export]
macro_rules! __dcl_http {
    ($request:expr) => {
        $request
            .await
            .map(|_| ())
            .map_err(|e| $crate::Error(format!("Discord: {e}")))
    };
}
#[doc(hidden)]
#[macro_export]
macro_rules! __dcl_poise {
 ($ctx:expr,$mode:ident,$path:expr $(,$($args:tt)*)?)=>{{
 let ctx=$ctx;
 let data=$crate::__payload($path,$crate::__args!($($($args)*)?),match stringify!($mode){"ephemeral"=>"ephemeral","open_modal"=>"modal",_=>"message"});
 async move{
 use ::std::sync::atomic::Ordering::SeqCst;
 let mut data=data.await?;
 let http=ctx.http();
 let mode=stringify!($mode);
 match ctx{
 ::poise::Context::Prefix(p)=>{
 if !matches!(mode,"send"|"reply"){return Err($crate::Error("operation requires an interaction".into()))}
 if mode=="reply"{data["message_reference"]=$crate::__value(::std::collections::BTreeMap::from([("message_id",p.msg.id.to_string())]))?;}
 $crate::__dcl_http!(http.send_message(p.msg.channel_id,vec![],&data))
 }
 ::poise::Context::Application(a)=>{
 let i=a.interaction;
 if a.has_sent_initial_response.load(SeqCst){
 if mode=="open_modal"{return Err($crate::Error("interaction already acknowledged".into()))}
 $crate::__dcl_http!(http.create_followup_message(&i.token,&data,vec![]))
 }else{
 let mut body=$crate::Value::Object(Default::default());
 body["type"]=$crate::Value::from(if mode=="open_modal"{9}else{4});
 body["data"]=data;
 $crate::__dcl_http!(http.create_interaction_response(i.id,&i.token,&body,vec![]))?;
 a.has_sent_initial_response.store(true,SeqCst);
 Ok(())
 }
 }
 }
 }
 }};
}
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_send {
($ctx:expr => $path:expr $(,$($args:tt)*)?)=>{$crate::__dcl_poise!($ctx,send,$path $(,$($args)*)?)};
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"message");
async move {let data=request.await?;$crate::__dcl_http!(http.send_message(target,vec![],&data))} }}; }
/// Send via Serenity HTTP using send_message.
pub use crate::__discord_send as send;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_reply {
($ctx:expr => $path:expr $(,$($args:tt)*)?)=>{$crate::__dcl_poise!($ctx,reply,$path $(,$($args)*)?)};
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__reply(target.id.get(),$path,$crate::__args!($($($args)*)?));
async move {let data=request.await?;$crate::__dcl_http!(http.send_message(target.channel_id,vec![],&data))} }}; }
/// Send via Serenity HTTP using send_message.
pub use crate::__discord_reply as reply;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_respond {
($ctx:expr => $path:expr $(,$($args:tt)*)?)=>{$crate::__dcl_poise!($ctx,respond,$path $(,$($args)*)?)};
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"response");
async move {let data=request.await?;$crate::__dcl_http!(http.create_interaction_response(target.id,&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using create_interaction_response.
pub use crate::__discord_respond as respond;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_ephemeral {
($ctx:expr => $path:expr $(,$($args:tt)*)?)=>{$crate::__dcl_poise!($ctx,ephemeral,$path $(,$($args)*)?)};
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"ephemeral_response");
async move {let data=request.await?;$crate::__dcl_http!(http.create_interaction_response(target.id,&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using create_interaction_response.
pub use crate::__discord_ephemeral as ephemeral;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_open_modal {
($ctx:expr => $path:expr $(,$($args:tt)*)?)=>{$crate::__dcl_poise!($ctx,open_modal,$path $(,$($args)*)?)};
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"open_modal");
async move {let data=request.await?;$crate::__dcl_http!(http.create_interaction_response(target.id,&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using create_interaction_response.
pub use crate::__discord_open_modal as open_modal;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_update {
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"update");
async move {let data=request.await?;$crate::__dcl_http!(http.create_interaction_response(target.id,&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using create_interaction_response.
pub use crate::__discord_update as update;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_followup {
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"followup");
async move {let data=request.await?;$crate::__dcl_http!(http.create_followup_message(&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using create_followup_message.
pub use crate::__discord_followup as followup;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_edit {
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"message");
async move {let data=request.await?;$crate::__dcl_http!(http.edit_message(target.channel_id,target.id,&data,vec![]))} }}; }
/// Send via Serenity HTTP using edit_message.
pub use crate::__discord_edit as edit;
#[doc(hidden)]
#[macro_export]
macro_rules! __discord_edit_response {
($http:expr,$target:expr,$path:expr $(,$($args:tt)*)?)=>{{let http=$http;let target=$target;
let request=$crate::__payload($path,$crate::__args!($($($args)*)?),"message");
async move {let data=request.await?;$crate::__dcl_http!(http.edit_original_interaction_response(&target.token,&data,vec![]))} }}; }
/// Send via Serenity HTTP using edit_original_interaction_response.
pub use crate::__discord_edit_response as edit_response;
