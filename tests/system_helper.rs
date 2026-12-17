use std::fs;
use std::path::Path;

use app::services::system_helper::Helper;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const MANAGER_RULE: &str = "PlusManager-0123456789abcdef";

fn helper(dir: &TempDir) -> Helper {
    Helper::new(dir.path().join("state"), dir.path().join("sites"))
}

async fn send(helper: &Helper, request: Value) -> Value {
    serde_json::from_str(&helper.handle(&request.to_string()).await).expect("the helper answers with JSON")
}

fn env(process: &process::Invocation, name: &str) -> String {
    process
        .env(name)
        .unwrap_or_else(|| panic!("expected {name} to be set"))
        .to_string_lossy()
        .into_owned()
}

fn refused(response: &Value) -> bool {
    response["error"].as_str().is_some_and(|error| !error.is_empty()) && response.get("ok").is_none()
}

#[laravel::test]
async fn firewall_rules_are_added_to_the_manager_group_only(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let processes = process::fake();
    let response = send(
        &helper(&dir),
        json!({"request":"firewall_add","action":"deny","protocol":"tcp","port":"6000:6007,80","from":"203.0.113.0/24","comment":"Game ports"}),
    )
    .await;

    let name = response["ok"]["name"].as_str().expect("the new rule name").to_owned();
    assert!(name.starts_with("PlusManager-") && name.len() == 28, "{name}");
    let ran = processes.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].program().to_str(), Some("powershell.exe"));
    assert_eq!(env(&ran[0], "PLUS_NAME"), name);
    assert_eq!(env(&ran[0], "PLUS_GROUP"), "Plus Manager");
    assert_eq!(env(&ran[0], "PLUS_ACTION"), "Block");
    assert_eq!(env(&ran[0], "PLUS_PROTOCOL"), "TCP");
    assert_eq!(env(&ran[0], "PLUS_PORTS"), "6000-6007,80");
    assert_eq!(env(&ran[0], "PLUS_REMOTE"), "203.0.113.0/24");
    assert_eq!(env(&ran[0], "PLUS_COMMENT"), "Game ports");

    Ok(())
}

#[laravel::test]
async fn the_helper_refuses_firewall_requests_outside_its_allowlist(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let helper = helper(&dir);
    let processes = process::fake();
    for request in [
        json!({"request":"firewall_add","action":"reject","protocol":"tcp","port":"80"}),
        json!({"request":"firewall_add","action":"limit","protocol":"tcp","port":"80"}),
        json!({"request":"firewall_add","action":"allow","protocol":"any","port":"80"}),
        json!({"request":"firewall_add","action":"allow","protocol":"tcp","port":"0"}),
        json!({"request":"firewall_add","action":"allow","protocol":"tcp","port":"80;calc"}),
        json!({"request":"firewall_add","action":"allow","protocol":"tcp","port":"80","from":"1.2.3.4'"}),
        json!({"request":"firewall_add","action":"allow","protocol":"tcp","port":"80","comment":"it's"}),
        json!({"request":"firewall_delete","name":"CoreNet-DHCP-In"}),
        json!({"request":"firewall_delete","name":"PlusManager-zz"}),
        json!({"request":"firewall_disable"}),
        json!({"request":"run","command":"cmd.exe"}),
    ] {
        let response = send(&helper, request.clone()).await;
        assert!(refused(&response), "{request} gave {response}");
    }
    assert!(refused(&serde_json::from_str(&helper.handle("not json").await)?));
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn deleting_a_firewall_rule_names_one_manager_rule(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let processes = process::fake();
    let response = send(&helper(&dir), json!({"request":"firewall_delete","name":MANAGER_RULE})).await;

    assert_eq!(response, json!({"ok": null}));
    let ran = processes.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(env(&ran[0], "PLUS_NAME"), MANAGER_RULE);
    assert_eq!(env(&ran[0], "PLUS_GROUP"), "Plus Manager");

    Ok(())
}

#[laravel::test]
async fn firewall_rules_are_read_from_the_manager_group(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let listed = json!([
        {"name":MANAGER_RULE,"action":"Allow","direction":"Inbound","protocol":"TCP","ports":["3389"],"remote":["Any"],"comment":"Remote desktop"},
        {"name":"PlusManager-fedcba9876543210","action":"Block","direction":"Inbound","protocol":"UDP","ports":["6000-6007","80"],"remote":["203.0.113.0/24"],"comment":"Plus Manager rule"}
    ]);
    let _processes = process::fake().with("*", listed.to_string());
    let response = send(&helper(&dir), json!({"request":"firewall_rules"})).await;

    assert_eq!(response["ok"], listed);

    Ok(())
}

#[laravel::test]
async fn sites_are_added_with_their_own_folder(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let processes = process::fake();
    let response = send(
        &helper(&dir),
        json!({"request":"site_add","domain":"shop.example.com","port":8080}),
    )
    .await;

    assert_eq!(response, json!({"ok": null}));
    let ran = processes.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(env(&ran[0], "PLUS_DOMAIN"), "shop.example.com");
    assert_eq!(env(&ran[0], "PLUS_PORT"), "8080");
    assert_eq!(env(&ran[0], "PLUS_SITE"), "Plus Manager shop.example.com");
    assert_eq!(
        Path::new(&env(&ran[0], "PLUS_FOLDER")),
        dir.path().join("sites").join("shop.example.com")
    );

    Ok(())
}

#[laravel::test]
async fn the_helper_refuses_sites_outside_its_allowlist(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let helper = helper(&dir);
    let processes = process::fake();
    for request in [
        json!({"request":"site_add","domain":"Example.com","port":8080}),
        json!({"request":"site_add","domain":"..\\windows.com","port":8080}),
        json!({"request":"site_add","domain":"shop.example.com","port":0}),
        json!({"request":"site_delete","domain":"shop example.com"}),
    ] {
        let response = send(&helper, request.clone()).await;
        assert!(refused(&response), "{request} gave {response}");
    }
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn sites_list_the_target_port_from_their_folder(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let folder = dir.path().join("sites").join("shop.example.com");
    fs::create_dir_all(&folder)?;
    fs::write(
        folder.join("web.config"),
        r#"<action type="Rewrite" url="http://127.0.0.1:8080/{R:1}" />"#,
    )?;
    let listed = json!([
        {"name":"Plus Manager shop.example.com","state":"Started","bindings":["http *:80:shop.example.com"]}
    ]);
    let _processes = process::fake().with("*", listed.to_string());
    let response = send(&helper(&dir), json!({"request":"sites"})).await;

    assert_eq!(
        response["ok"],
        json!([{"domain":"shop.example.com","port":8080,"bindings":["http *:80:shop.example.com"],"running":true}])
    );

    Ok(())
}

#[laravel::test]
async fn maintenance_lists_the_installer_backups(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let nightly = dir.path().join("state").join("backups").join("nightly");
    let backup = nightly.join("20261217-040000-123");
    fs::create_dir_all(&backup)?;
    fs::write(backup.join("database.sql.gz"), [0; 10])?;
    fs::write(backup.join("hotel.tar.gz"), [0; 5])?;
    fs::create_dir_all(nightly.join("20261217-100000-456.partial"))?;
    fs::create_dir_all(nightly.join("notes"))?;
    let processes = process::fake();
    let response = send(&helper(&dir), json!({"request":"maintenance_status"})).await;

    assert_eq!(
        response["ok"],
        json!({
            "actions": ["check", "update", "backup"],
            "selective": false,
            "r2": false,
            "recover": false,
            "backups": [{"id":"20261217-040000-123","bytes":15,"assets":false}],
            "last": null
        })
    );
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn maintenance_runs_the_installer_backup_and_records_the_job(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let helper = helper(&dir);
    let processes = process::fake();

    for action in ["restore", "assets", "recover"] {
        let response = send(&helper, json!({"request":"maintenance_start","action":action})).await;
        assert!(refused(&response), "{action} gave {response}");
    }
    processes.assert_nothing_ran();

    let response = send(&helper, json!({"request":"maintenance_start","action":"backup"})).await;
    assert_eq!(response, json!({"ok": null}));
    let mut last = Value::Null;
    for _ in 0..50 {
        last = send(&helper, json!({"request":"maintenance_status"})).await["ok"]["last"].clone();
        if last["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(last["action"], "backup");
    assert_eq!(last["state"], "succeeded");
    let ran = processes.ran();
    assert_eq!(ran.len(), 1);
    assert!(ran[0].command().contains("plusemu-backup.ps1"), "{}", ran[0].command());

    Ok(())
}

#[laravel::test]
async fn maintenance_reads_the_update_check_result(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let helper = helper(&dir);
    let _processes = process::fake().with("*", "PlusEMU hotel update\n  Install the update with: plusemu-update\n");

    let response = send(&helper, json!({"request":"maintenance_start","action":"check"})).await;
    assert_eq!(response, json!({"ok": null}));
    let mut last = Value::Null;
    for _ in 0..50 {
        last = send(&helper, json!({"request":"maintenance_status"})).await["ok"]["last"].clone();
        if last["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(last["action"], "check");
    assert_eq!(last["state"], "available");

    Ok(())
}
