use dcl::*;
use serde::Serialize;
#[derive(Serialize)]
struct Profile<'a> {
    name: &'a str,
    level: i32,
    roles: Vec<&'a str>,
}
#[tokio::test]
async fn syntax() -> Result<()> {
    init("components").await?;
    let name = "Алиса";
    let path = "profile/Profile";
    let roles = vec!["Admin", "Moderator"];
    let a = render!(path,{name, level:24+1,roles: ["Admin","Moderator"],},).await?;
    assert_eq!(
        a,
        message!(path, [name, 25, vec!["Admin", "Moderator"]]).await?
    );
    assert_eq!(a, render!(path, [name, 25, ["Admin", "Moderator"]],).await?);
    assert_eq!(a, render!(path, (name, 25, &roles)).await?);
    assert_eq!(a, render!(path, name, 25, &roles).await?);
    assert_eq!(
        a,
        render!(
            path,
            Profile {
                name,
                level: 25,
                roles
            }
        )
        .await?
    );
    let empty = render!("profile/Inventory", [vec![]]).await?;
    assert_eq!(empty, render!("profile/Inventory", [[]]).await?);
    assert_eq!(empty, render!("profile/Inventory",{items:vec![]}).await?);
    assert_eq!(
        render!("profile/NotFound").await?,
        message!("profile/NotFound", []).await?
    );
    assert_eq!(
        reply!(123, path, { name }).await?["message_reference"]["message_id"],
        "123"
    );
    assert_eq!(ephemeral!(path, { name }).await?["flags"], 32832);
    assert_eq!(response!(path, { name }).await?["type"], 4);
    assert_eq!(update!(path, { name }).await?["type"], 7);
    assert_eq!(open_modal!("profile/Feedback").await?["type"], 9);
    assert!(message!("profile/Feedback").await.is_err());
    assert!(render!("../file/Name").await.is_err());
    assert!(render!(path,{name,name}).await.is_err());
    Ok(())
}

#[test]
fn player_profile() -> Result<()> {
    let program = compile(include_str!("../components/profile.dc"))?;
    let render_player = |premium: bool, roles: Vec<&str>| {
        program.render(
            "PlayerProfile",
            serde_json::json!({
                "player": {"name": "Alice", "level": 25, "is_premium": premium, "roles": roles}
            }),
        )
    };
    let premium = render_player(true, vec!["Admin", "Moderator"])?;
    let rows = &premium["components"][0]["components"];
    assert_eq!(rows[0]["content"], "## Alice");
    assert_eq!(rows[1]["content"], "Level: 25");
    assert_eq!(rows[2]["content"], "Premium");
    assert_eq!(rows[4]["content"], "• Moderator");
    let basic = render_player(false, vec![])?;
    assert_eq!(
        basic["components"][0]["components"][2]["content"],
        "No roles"
    );
    Ok(())
}
