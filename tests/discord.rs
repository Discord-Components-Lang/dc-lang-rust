#![cfg(feature = "discord")]
use dcl::{Result, Value, discord};
use std::sync::{Mutex, atomic::AtomicBool};

// Expand both Poise branches in a downstream crate without a network client.
extern crate self as poise;
struct Message {
    id: u64,
    channel_id: u64,
}
struct Prefix<'a> {
    http: &'a Http,
    msg: &'a Message,
}
struct Application<'a> {
    http: &'a Http,
    interaction: &'a Interaction,
    has_sent_initial_response: AtomicBool,
}
#[derive(Clone, Copy)]
enum Context<'a> {
    Prefix(&'a Prefix<'a>),
    Application(&'a Application<'a>),
}
impl<'a> Context<'a> {
    fn http(self) -> &'a Http {
        match self {
            Self::Prefix(p) => p.http,
            Self::Application(a) => a.http,
        }
    }
}
struct Http(Mutex<Vec<Value>>);
struct Interaction {
    id: u64,
    token: String,
}
impl Http {
    async fn send_message(&self, _: u64, _: Vec<()>, payload: &Value) -> Result<()> {
        self.0.lock().unwrap().push(payload.clone());
        Ok(())
    }
    async fn create_followup_message(&self, _: &str, payload: &Value, _: Vec<()>) -> Result<()> {
        self.send_message(0, vec![], payload).await
    }
    async fn create_interaction_response(
        &self,
        _: u64,
        _: &str,
        payload: &Value,
        _: Vec<()>,
    ) -> Result<()> {
        self.send_message(0, vec![], payload).await
    }
}
#[tokio::test]
async fn payloads() -> Result<()> {
    dcl::init("components").await?;
    let http = &Http(Mutex::default());
    let command = &Interaction {
        id: 123,
        token: "test".into(),
    };
    discord::send!(http, 1, "profile/Inventory", [vec![]]).await?;
    discord::ephemeral!(http,command,"profile/Profile",{name:"Ada"}).await?;
    discord::open_modal!(http, command, "profile/Feedback").await?;
    let prefix = Context::Prefix(&Prefix {
        http,
        msg: &Message {
            id: 87,
            channel_id: 1,
        },
    });
    discord::reply!(prefix => "profile/Inventory", [vec![]]).await?;
    let ctx = Context::Application(&Application {
        http,
        interaction: command,
        has_sent_initial_response: AtomicBool::new(false),
    });
    discord::ephemeral!(ctx => "profile/Inventory", [vec![]]).await?;
    discord::send!(ctx => "profile/Inventory", [vec![]]).await?;
    assert!(
        discord::open_modal!(ctx => "profile/Feedback")
            .await
            .is_err()
    );
    let sent = http.0.lock().unwrap();
    assert_eq!(sent[3]["message_reference"]["message_id"], "87");
    assert_eq!(sent[4]["data"]["flags"], 32832);
    assert_eq!(sent[5]["flags"], 32768);
    assert_eq!(sent[0]["flags"], 32768);
    assert_eq!(sent[1]["type"], 4);
    assert_eq!(sent[1]["data"]["flags"], 32832);
    assert_eq!(sent[2]["type"], 9);
    assert_eq!(sent[2]["data"]["components"][0]["label"], "Your feedback");
    Ok(())
}
