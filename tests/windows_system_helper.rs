#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use app::config::server::{FirewallConfig, WebServerConfig};
use app::services::firewall::{Firewall, NewRule, Protocol, RuleAction};
use app::services::maintenance::{Action, Maintenance};
use app::services::nginx::{WebServer, WebServerError};
use app::services::system_helper::{Helper, HelperClient, serve};
use laravel::testing::prelude::*;
use tempfile::TempDir;

const DOMAIN: &str = "ci.plus-manager.test";

fn powershell(script: &str) -> String {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .expect("PowerShell runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn start_helper(dir: &TempDir) -> HelperClient {
    let sid = powershell("[Security.Principal.WindowsIdentity]::GetCurrent().User.Value");
    let id = dir
        .path()
        .file_name()
        .expect("a temporary folder name")
        .to_string_lossy();
    let pipe = format!(r"\\.\pipe\plus-manager-test-{id}");
    let helper = Arc::new(Helper::new(dir.path().join("state"), sites_dir(dir)));
    let server = pipe.clone();
    laravel::task::spawn(async move { serve(helper, &server, &sid).await.expect("the helper serves") });
    HelperClient::new(pipe)
}

fn sites_dir(dir: &TempDir) -> PathBuf {
    let id = dir.path().file_name().expect("a temporary folder name");
    Path::new(r"C:\plus-manager-ci-sites").join(id)
}

fn rule_exists(name: &str) -> bool {
    powershell(&format!(
        "[bool](Get-NetFirewallRule -Name '{name}' -ErrorAction SilentlyContinue)"
    )) == "True"
}

#[laravel::test]
async fn the_helper_manages_windows_firewall_rules_in_its_group(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let firewall = Firewall::with_helper(
        FirewallConfig {
            command: None,
            protected_ports: "3389".to_owned(),
        },
        start_helper(&dir),
    );
    assert!(firewall.configured());

    let spec = firewall
        .add(&NewRule {
            action: RuleAction::Allow,
            port: "45678".to_owned(),
            protocol: Protocol::Tcp,
            from: Some("203.0.113.0/24".to_owned()),
            comment: Some("CI rule".to_owned()),
        })
        .await
        .expect("the rule is added");
    let rules = firewall.rules().await.expect("the rules are listed");
    let rule = rules
        .iter()
        .find(|rule| rule.spec == spec)
        .expect("the new rule is listed");
    assert_eq!(rule.port.as_deref(), Some("45678"));
    assert_eq!(rule.protocol, "tcp");
    assert_eq!(rule.from, "203.0.113.0/24");
    assert_eq!(rule.comment.as_deref(), Some("CI rule"));
    assert!(rule_exists(&spec));

    let blocked = firewall
        .add(&NewRule {
            action: RuleAction::Deny,
            port: "3389".to_owned(),
            protocol: Protocol::Tcp,
            from: None,
            comment: None,
        })
        .await;
    assert!(blocked.is_err(), "a protected port must stay open");

    firewall.delete(&spec).await.expect("the rule is deleted");
    assert!(!rule_exists(&spec));

    powershell(
        "New-NetFirewallRule -Name 'PlusManager-aaaaaaaaaaaaaaaa' -DisplayName 'Other group' -Group 'Other' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 45679 | Out-Null",
    );
    let other_dir = TempDir::new()?;
    let helper = start_helper(&other_dir);
    let other = helper
        .send::<serde_json::Value>(&serde_json::from_value(
            json!({"request":"firewall_delete","name":"PlusManager-aaaaaaaaaaaaaaaa"}),
        )?)
        .await;
    assert!(other.is_err(), "a rule outside the group must stay");
    assert!(rule_exists("PlusManager-aaaaaaaaaaaaaaaa"));
    powershell("Remove-NetFirewallRule -Name 'PlusManager-aaaaaaaaaaaaaaaa'");

    firewall.enable().await.expect("the firewall is switched on");
    let status = firewall.status().await.expect("the status is read");
    assert!(status.active);
    assert!(firewall.disable().await.is_err(), "Windows Firewall stays on");

    Ok(())
}

#[laravel::test]
async fn the_helper_adds_and_removes_iis_proxy_sites(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let web_server = WebServer::with_helper(
        WebServerConfig {
            config: None,
            control_command: None,
            site_listen: "80".to_owned(),
            backups: dir.path().join("backups").to_string_lossy().into_owned(),
        },
        start_helper(&dir),
    );
    assert!(web_server.configured());

    web_server.add_site(DOMAIN, 18080).await.expect("the site is added");
    let sites = web_server.sites().await.expect("the sites are listed");
    let site = sites
        .iter()
        .find(|site| site.names == [DOMAIN])
        .expect("the new site is listed");
    assert_eq!(site.target.as_deref(), Some("http://127.0.0.1:18080"));
    assert_eq!(
        powershell(&format!(
            "Import-Module WebAdministration; (Get-WebBinding -HostHeader '{DOMAIN}').bindingInformation"
        )),
        format!("*:80:{DOMAIN}")
    );
    assert!(matches!(
        web_server.add_site(DOMAIN, 18081).await,
        Err(WebServerError::Exists)
    ));

    web_server
        .delete_site(site.index, DOMAIN)
        .await
        .expect("the site is deleted");
    assert!(web_server.sites().await?.iter().all(|site| site.names != [DOMAIN]));
    assert!(!sites_dir(&dir).join(DOMAIN).exists());

    Ok(())
}

#[laravel::test]
async fn the_helper_reports_windows_maintenance(_app: Application) -> laravel::Result<()> {
    let dir = TempDir::new()?;
    let backup = dir
        .path()
        .join("state")
        .join("backups")
        .join("nightly")
        .join("20261217-040000-123");
    std::fs::create_dir_all(&backup)?;
    std::fs::write(backup.join("database.sql.gz"), [0; 10])?;
    let maintenance = Maintenance::with_helper(start_helper(&dir));

    let status = serde_json::to_value(maintenance.status().await.expect("the status is read"))?;
    assert_eq!(status["actions"], json!(["check", "update", "backup"]));
    assert_eq!(status["backups"][0]["id"], "20261217-040000-123");
    assert!(
        maintenance
            .start(Action::Restore, &["20261217-040000-123"])
            .await
            .is_err()
    );

    Ok(())
}
