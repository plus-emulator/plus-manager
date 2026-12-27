mod support;

use app::models::User;
use app::services::rcon::Rcon;
use app::support::permissions::Permission::*;
use laravel::testing::prelude::*;
use serde_json::Value;
use sqlx::MySqlPool;

const ROLES: &str = "/hotel-roles";

fn with_hotel() -> Application {
    support::hotel_as_manager()
}

async fn hotel() -> MySqlPool {
    MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap()
}

fn details(slug: &str, name: &str) -> Value {
    json!({
        "current_password": "password",
        "slug": slug,
        "name": name,
        "description": "Helps new players",
        "weight": 15,
        "security_level": 2,
        "badge_code": "HLP",
        "is_staff": true,
        "is_hidden": false,
    })
}

fn access(original: &[&str], permissions: &[&str], limits: Value) -> Value {
    json!({
        "current_password": "password",
        "original": original,
        "permissions": permissions,
        "limits": limits,
    })
}

async fn role_id(pool: &MySqlPool, slug: &str) -> Option<i32> {
    sqlx::query_scalar("SELECT id FROM roles WHERE slug=?")
        .bind(slug)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn keys_of(pool: &MySqlPool, role: i32) -> Vec<String> {
    sqlx::query_scalar("SELECT permission_key FROM role_permissions WHERE role_id=? ORDER BY permission_key")
        .bind(role)
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn limits_of(pool: &MySqlPool, role: i32) -> Vec<(String, i32)> {
    sqlx::query_as("SELECT limit_key, value FROM role_limits WHERE role_id=? ORDER BY limit_key")
        .bind(role)
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn remove_role(pool: &MySqlPool, slug: &str) {
    sqlx::query("DELETE FROM roles WHERE slug=?")
        .bind(slug)
        .execute(pool)
        .await
        .unwrap();
}

#[laravel::test]
async fn hotel_roles_need_their_own_permissions(app: Application) -> laravel::Result<()> {
    let visitor = support::admin_with(&[]).await?;
    let viewer = support::admin_with(&[HotelRolesView]).await?;
    app.get(ROLES).await.assert_redirect_to("/login");
    app.get(ROLES).acting_as(&visitor).await.assert_forbidden();
    app.get(ROLES)
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("HotelRoles/Index")
        .satisfies("problem", |message: String| !message.is_empty());
    for user in [&visitor, &viewer] {
        app.post(ROLES).acting_as(user).await.assert_forbidden();
        app.put("/hotel-roles/1").acting_as(user).await.assert_forbidden();
        app.delete("/hotel-roles/1").acting_as(user).await.assert_forbidden();
        app.put("/hotel-roles/1/access")
            .acting_as(user)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn role_changes_need_the_password_and_valid_details(app: Application) -> laravel::Result<()> {
    let manager = support::admin_with(&[HotelRolesView, HotelRolesManage]).await?;
    let mut wrong = details("helper", "Helper");
    wrong["current_password"] = json!("wrong");
    app.post(ROLES)
        .acting_as(&manager)
        .json(wrong)
        .await
        .assert_invalid(&["current_password"]);
    for (field, value) in [
        ("slug", json!("Helper")),
        ("slug", json!("catalog.pages")),
        ("slug", json!("x")),
        ("name", json!("")),
        ("security_level", json!(8)),
        ("security_level", json!(0)),
        ("weight", json!(-1)),
        ("badge_code", json!("BAD CODE")),
    ] {
        let mut invalid = details("helper", "Helper");
        invalid[field] = value;
        app.post(ROLES)
            .acting_as(&manager)
            .json(invalid)
            .await
            .assert_invalid(&[field]);
    }
    let mut wrong = access(&[], &["room.item_take"], json!([]));
    wrong["current_password"] = json!("wrong");
    app.put("/hotel-roles/1/access")
        .acting_as(&manager)
        .json(wrong)
        .await
        .assert_invalid(&["current_password"]);
    app.put("/hotel-roles/1/access")
        .acting_as(&manager)
        .json(access(&[], &["bad key"], json!([])))
        .await
        .assert_invalid(&["permissions.0"]);
    app.put("/hotel-roles/1/access")
        .acting_as(&manager)
        .json(access(&[], &[], json!([{"key":"limit.daily_respects","value":-1}])))
        .await
        .assert_invalid(&["limits.0.value"]);
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn roles_are_listed_by_weight_with_members_keys_and_limits(app: Application) -> laravel::Result<()> {
    let pool = hotel().await;
    sqlx::query(
        "INSERT INTO acl_permissions (`key`, category, description, is_orphan) VALUES
         ('panel_listing.use', 'panel_listing', 'Uses the listing', 0),
         ('panel_listing.old', 'panel_listing', 'Old key', 1)
         ON DUPLICATE KEY UPDATE is_orphan=VALUES(is_orphan)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let viewer = support::admin_with(&[HotelRolesView]).await?;
    app.get(ROLES)
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("HotelRoles/Index")
        .equals("problem", Value::Null)
        .equals("can_manage", false)
        .satisfies("hotel.roles", |roles: Vec<Value>| {
            let weights: Vec<i64> = roles.iter().map(|role| role["weight"].as_i64().unwrap()).collect();
            let owner = roles.iter().find(|role| role["slug"] == "owner").unwrap();
            let user = roles.iter().find(|role| role["slug"] == "default").unwrap();
            weights.is_sorted()
                && roles[0]["slug"] == "default"
                && owner["security_level"] == 7
                && owner["permissions"].as_array().is_some_and(|keys| !keys.is_empty())
                && user["limits"]["limit.daily_respects"] == 10
                && user["members"].is_number()
        })
        .satisfies("hotel.keys", |keys: Vec<Value>| {
            keys.iter()
                .any(|key| key["key"] == "panel_listing.use" && key["description"] == "Uses the listing")
                && !keys.iter().any(|key| key["key"] == "panel_listing.old")
        })
        .satisfies("hotel.limit_keys", |keys: Vec<Value>| {
            keys.iter()
                .any(|key| key["key"] == "limit.daily_respects" && key["fallback"] == 10)
        });
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn a_role_is_created_changed_and_deleted(app: Application) -> laravel::Result<()> {
    let pool = hotel().await;
    remove_role(&pool, "panel_helper").await;
    let rcon = app.swap(Rcon::fake());
    let manager = support::admin_with(&[HotelRolesView, HotelRolesManage, EmulatorReload]).await?;

    app.post(ROLES)
        .acting_as(&manager)
        .from(ROLES)
        .json(details("panel_helper", "Panel helper"))
        .await
        .assert_redirect_to(ROLES)
        .assert_session_present("status");
    let id = role_id(&pool, "panel_helper").await.expect("the role exists");
    let created: (String, String, i32, u8, String, bool, bool) = sqlx::query_as(
        "SELECT name, description, weight, security_level, badge_code, is_staff, is_hidden FROM roles WHERE id=?",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        created,
        (
            "Panel helper".into(),
            "Helps new players".into(),
            15,
            2,
            "HLP".into(),
            true,
            false
        )
    );
    rcon.assert_sent("reload_ranks", &[]);
    app.assert_database_has("audit_logs", json!({"action":"hotel_roles.create"}))
        .await;

    app.post(ROLES)
        .acting_as(&manager)
        .from(ROLES)
        .json(details("panel_helper", "Second helper"))
        .await
        .assert_session_present("error");

    let mut changed = details("ignored_slug", "Senior helper");
    changed["weight"] = json!(25);
    changed["is_hidden"] = json!(true);
    app.put(format!("{ROLES}/{id}"))
        .acting_as(&manager)
        .from(ROLES)
        .json(changed)
        .await
        .assert_session_present("status");
    let (slug, name, weight, hidden): (String, String, i32, bool) =
        sqlx::query_as("SELECT slug, name, weight, is_hidden FROM roles WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (slug.as_str(), name.as_str(), weight, hidden),
        ("panel_helper", "Senior helper", 25, true)
    );
    app.assert_database_has("audit_logs", json!({"action":"hotel_roles.update"}))
        .await;

    app.delete(format!("{ROLES}/{id}"))
        .acting_as(&manager)
        .from(ROLES)
        .json(json!({"current_password":"password"}))
        .await
        .assert_session_present("status");
    assert_eq!(role_id(&pool, "panel_helper").await, None);
    app.assert_database_has("audit_logs", json!({"action":"hotel_roles.delete"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn roles_in_use_or_needed_by_every_player_stay(app: Application) -> laravel::Result<()> {
    let pool = hotel().await;
    let manager = support::admin_with(&[HotelRolesView, HotelRolesManage]).await?;
    for slug in ["default", "administrator"] {
        let id = role_id(&pool, slug).await.unwrap();
        app.delete(format!("{ROLES}/{id}"))
            .acting_as(&manager)
            .from(ROLES)
            .json(json!({"current_password":"password"}))
            .await
            .assert_session_present("error")
            .assert_session_missing("status");
        assert_eq!(role_id(&pool, slug).await, Some(id));
    }
    let id = role_id(&pool, "moderator").await.unwrap();
    app.delete(format!("{ROLES}/{id}"))
        .acting_as(&manager)
        .from(ROLES)
        .json(json!({"current_password":"wrong"}))
        .await
        .assert_invalid(&["current_password"]);
    assert_eq!(role_id(&pool, "moderator").await, Some(id));
    app.assert_database_missing("audit_logs", json!({"action":"hotel_roles.delete"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn access_changes_add_and_remove_only_what_the_admin_chose(app: Application) -> laravel::Result<()> {
    let pool = hotel().await;
    remove_role(&pool, "panel_access").await;
    sqlx::query(
        "INSERT INTO acl_permissions (`key`, category, description, is_orphan) VALUES
         ('panel_access.use', 'panel_access', 'Uses the panel test', 0),
         ('panel_access.gone', 'panel_access', 'Removed with its plugin', 1),
         ('panel_access.points', 'panel_access', 'Points per day', 0)
         ON DUPLICATE KEY UPDATE is_orphan=VALUES(is_orphan)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO roles (slug, name, weight) VALUES ('panel_access', 'Panel access', 12)")
        .execute(&pool)
        .await
        .unwrap();
    let id = role_id(&pool, "panel_access").await.unwrap();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission_key) VALUES (?, 'panel_access.gone'), (?, 'room.item_take')",
    )
    .bind(id)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let rcon = app.swap(Rcon::fake());
    let manager = support::admin_with(&[HotelRolesView, HotelRolesManage]).await?;
    let path = format!("{ROLES}/{id}/access");
    let original = ["panel_access.gone", "room.item_take"];

    for refused in [
        access(
            &original,
            &["panel_access.gone", "room.item_take", "panel_unknown.use"],
            json!([]),
        ),
        access(&original, &["panel_access.gone", "room.item_take", "*"], json!([])),
        access(&original, &["panel_access.gone", "room.item_take", "room.*"], json!([])),
        access(&original, &original, json!([{"key":"panel_unknown.points","value":3}])),
        access(&["room.item_take"], &["room.item_take"], json!([])),
    ] {
        app.put(&path)
            .acting_as(&manager)
            .from(ROLES)
            .json(refused)
            .await
            .assert_session_present("error")
            .assert_session_missing("status");
    }
    assert_eq!(keys_of(&pool, id).await, original);

    app.put(&path)
        .acting_as(&manager)
        .from(ROLES)
        .json(access(
            &["room.item_take", "panel_access.gone"],
            &["panel_access.gone", "panel_access.use"],
            json!([{"key":"limit.daily_respects","value":25},{"key":"panel_access.points","value":4}]),
        ))
        .await
        .assert_session_present("status");
    assert_eq!(keys_of(&pool, id).await, ["panel_access.gone", "panel_access.use"]);
    assert_eq!(
        limits_of(&pool, id).await,
        [("limit.daily_respects".into(), 25), ("panel_access.points".into(), 4)]
    );
    app.assert_database_has(
        "audit_logs",
        json!({"action":"hotel_roles.access","target":"panel_access: +panel_access.use, -room.item_take, limit.daily_respects=25, panel_access.points=4"}),
    )
    .await;
    rcon.assert_nothing_sent();

    app.put(&path)
        .acting_as(&manager)
        .from(ROLES)
        .json(access(
            &["panel_access.gone", "panel_access.use"],
            &["panel_access.use"],
            json!([{"key":"panel_access.points","value":4}]),
        ))
        .await
        .assert_session_present("status");
    assert_eq!(keys_of(&pool, id).await, ["panel_access.use"]);
    assert_eq!(limits_of(&pool, id).await, [("panel_access.points".into(), 4)]);

    let owner = User::factory().super_admin().create().await?;
    app.put(&path)
        .acting_as(&owner)
        .from(ROLES)
        .json(access(
            &["panel_access.use"],
            &["panel_access.use", "room.*"],
            json!([]),
        ))
        .await
        .assert_session_present("status");
    assert_eq!(keys_of(&pool, id).await, ["panel_access.use", "room.*"]);
    app.put(&path)
        .acting_as(&manager)
        .from(ROLES)
        .json(access(
            &["panel_access.use", "room.*"],
            &["panel_access.use"],
            json!([]),
        ))
        .await
        .assert_session_present("error")
        .assert_session_missing("status");
    assert_eq!(keys_of(&pool, id).await, ["panel_access.use", "room.*"]);
    remove_role(&pool, "panel_access").await;
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn a_limit_that_is_already_set_can_be_changed(app: Application) -> laravel::Result<()> {
    let pool = hotel().await;
    remove_role(&pool, "panel_limits").await;
    sqlx::query("INSERT INTO roles (slug, name, weight) VALUES ('panel_limits', 'Panel limits', 13)")
        .execute(&pool)
        .await
        .unwrap();
    let id = role_id(&pool, "panel_limits").await.unwrap();
    sqlx::query("INSERT INTO role_limits (role_id, limit_key, value) VALUES (?, 'limit.daily_respects', 3)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    app.swap(Rcon::fake());
    let manager = support::admin_with(&[HotelRolesView, HotelRolesManage]).await?;

    app.put(format!("{ROLES}/{id}/access"))
        .acting_as(&manager)
        .from(ROLES)
        .json(access(&[], &[], json!([{"key":"limit.daily_respects","value":8}])))
        .await
        .assert_session_present("status");

    assert_eq!(limits_of(&pool, id).await, [("limit.daily_respects".into(), 8)]);
    remove_role(&pool, "panel_limits").await;
    Ok(())
}
