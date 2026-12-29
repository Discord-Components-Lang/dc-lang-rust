use serde::Serialize;

#[derive(Serialize)]
struct Player<'a> {
    name: &'a str,
    level: i32,
    is_premium: bool,
    roles: Vec<&'a str>,
}

#[tokio::main]
async fn main() -> dcl::Result<()> {
    dcl::init("components").await?;

    let player = Player {
        name: "Alice",
        level: 25,
        is_premium: true,
        roles: vec!["Admin", "Moderator"],
    };
    let payload = dcl::render!("profile/PlayerProfile", { player }).await?;
    println!("{payload}");
    Ok(())
}
