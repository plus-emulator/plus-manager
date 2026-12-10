use app::config::server::FirewallConfig;
use app::models::{Role, User};
use app::services::firewall::Firewall;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;

const STATUS: &str = "Status: active
Logging: on (low)
Default: deny (incoming), allow (outgoing), disabled (routed)
New profiles: skip

To                         Action      From
--                         ------      ----
22/tcp                     ALLOW IN    Anywhere
";

const RULES: &str = "Added user rules (see 'ufw status' for running firewall):
ufw allow 22/tcp
ufw allow from 10.0.0.0/8 to any port 3306 proto tcp comment 'Database'
ufw deny 9092
ufw allow 6000:6007/udp
ufw allow in on tailscale0
";

const LISTENING: &str = "tcp   LISTEN 0      4096         0.0.0.0:22         0.0.0.0:*
tcp   LISTEN 0      511          0.0.0.0:3773       0.0.0.0:*
tcp   LISTEN 0      1024         0.0.0.0:30002      0.0.0.0:*
tcp   LISTEN 0      4096       127.0.0.1:3306       0.0.0.0:*
tcp   LISTEN 0      4096   127.0.0.53%lo:53         0.0.0.0:*
tcp   LISTEN 0      4096      0.0.0.0%lo:42957      0.0.0.0:*
tcp   LISTEN 0      4096            [::]:22            [::]:*
tcp   LISTEN 0      4096               *:9093             *:*
tcp   LISTEN 0      4096           [::1]:5432          [::]:*
udp   UNCONN 0      0            0.0.0.0:6001       0.0.0.0:*
";

async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

fn firewall(app: &Application) {
    app.swap(Firewall::new(FirewallConfig {
        command: Some("sudo -n ufw".to_owned()),
        protected_ports: "22".to_owned(),
    }));
}

fn ran_command_starting_with(processes: &process::ProcessFake, prefix: &str) -> bool {
    processes
        .ran()
        .iter()
        .any(|process| process.command().starts_with(prefix))
}

fn position(processes: &process::ProcessFake, command: &str) -> usize {
    processes
        .ran()
        .iter()
        .position(|process| process.command() == command)
        .unwrap_or_else(|| panic!("expected `{command}` to run"))
}

fn ufw() -> process::ProcessFake {
    process::fake()
        .with("sudo -n ufw status verbose", STATUS)
        .with("sudo -n ufw show added", RULES)
        .with("ss *", LISTENING)
}

#[laravel::test]
async fn the_firewall_page_needs_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    firewall(&app);
    let _processes = ufw();

    app.get("/firewall").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_shows_the_status_and_the_rules(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = ufw();

    app.get("/firewall")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Firewall/Index")
        .equals("configured", true)
        .equals("error", Value::Null)
        .equals(
            "status",
            json!({ "active": true, "incoming": "deny", "outgoing": "allow" }),
        )
        .equals("protected_ports", json!([22]))
        .equals(
            "rules",
            json!([
                {
                    "spec": "allow 22/tcp",
                    "action": "allow",
                    "port": "22",
                    "protocol": "tcp",
                    "from": "Anywhere",
                    "comment": null,
                    "protected": true,
                },
                {
                    "spec": "allow from 10.0.0.0/8 to any port 3306 proto tcp comment 'Database'",
                    "action": "allow",
                    "port": "3306",
                    "protocol": "tcp",
                    "from": "10.0.0.0/8",
                    "comment": "Database",
                    "protected": false,
                },
                {
                    "spec": "deny 9092",
                    "action": "deny",
                    "port": "9092",
                    "protocol": "any",
                    "from": "Anywhere",
                    "comment": null,
                    "protected": false,
                },
                {
                    "spec": "allow 6000:6007/udp",
                    "action": "allow",
                    "port": "6000:6007",
                    "protocol": "udp",
                    "from": "Anywhere",
                    "comment": null,
                    "protected": false,
                },
                {
                    "spec": "allow in on tailscale0",
                    "action": "allow",
                    "port": null,
                    "protocol": "any",
                    "from": "Anywhere",
                    "comment": null,
                    "protected": false,
                },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_lists_the_public_ports_and_whether_a_rule_allows_them(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = ufw();

    app.get("/firewall")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "ports",
            json!([
                { "port": 22, "protocol": "tcp", "address": "0.0.0.0", "allowed": true },
                { "port": 3773, "protocol": "tcp", "address": "0.0.0.0", "allowed": false },
                { "port": 6001, "protocol": "udp", "address": "0.0.0.0", "allowed": true },
                { "port": 9093, "protocol": "tcp", "address": "*", "allowed": false },
                { "port": 30002, "protocol": "tcp", "address": "0.0.0.0", "allowed": false },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_shows_an_inactive_firewall(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = process::fake()
        .with("sudo -n ufw status verbose", "Status: inactive\n")
        .with(
            "sudo -n ufw show added",
            "Added user rules (see 'ufw status' for running firewall):\n(None)\n",
        )
        .with("ss *", LISTENING);

    app.get("/firewall")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("status", json!({ "active": false, "incoming": null, "outgoing": null }))
        .equals("rules", json!([]))
        .equals("ports.0.allowed", false);

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_shows_a_command_error(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = process::fake()
        .with(
            "sudo *",
            process::result()
                .error_output("sudo: a password is required\n")
                .exit_code(1),
        )
        .with("ss *", LISTENING);

    app.get("/firewall")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("status", Value::Null)
        .equals("rules", json!([]))
        .equals("error", "sudo: a password is required")
        .has_count("ports", 5);

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_says_when_no_command_is_set(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    app.swap(Firewall::new(FirewallConfig {
        command: None,
        protected_ports: "22".to_owned(),
    }));
    let processes = process::fake().with("ss *", LISTENING);

    app.get("/firewall")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("configured", false)
        .equals("status", Value::Null)
        .equals("rules", json!([]));

    assert!(!ran_command_starting_with(&processes, "ufw"));

    Ok(())
}

#[laravel::test]
async fn adding_a_rule_runs_ufw_with_the_rule(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "allow"),
            ("port", "30002"),
            ("protocol", "tcp"),
            ("from", ""),
            ("comment", "Hotel websocket"),
        ])
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status")
        .assert_session_missing("error");

    processes.assert_ran("sudo -n ufw allow proto tcp from any to any port 30002 comment 'Hotel websocket'");

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "deny"),
            ("port", "9000:9100"),
            ("protocol", "udp"),
            ("from", "203.0.113.0/24"),
            ("comment", ""),
        ])
        .await
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw deny proto udp from 203.0.113.0/24 to any port 9000:9100");

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "limit"),
            ("port", "8443"),
            ("protocol", "any"),
            ("from", "2001:db8::1"),
            ("comment", ""),
        ])
        .await
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw limit from 2001:db8::1 to any port 8443");

    app.assert_database_count("audit_logs", 3).await;
    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "firewall.rule_create" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn adding_a_rule_validates_every_field(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();
    let valid = [
        ("action", "allow"),
        ("port", "8080"),
        ("protocol", "tcp"),
        ("from", ""),
        ("comment", ""),
    ];
    let cases: [(&str, &str); 12] = [
        ("action", "accept"),
        ("action", ""),
        ("port", "abc"),
        ("port", "0"),
        ("port", "70000"),
        ("port", "10:5"),
        ("port", "22;reboot"),
        ("protocol", "icmp"),
        ("from", "999.1.1.1"),
        ("from", "any; reboot"),
        ("comment", "it's"),
        (
            "comment",
            "this comment is far too long to keep in one short firewall rule line",
        ),
    ];

    for (field, value) in cases {
        let form: Vec<(&str, &str)> = valid
            .iter()
            .map(|(name, default)| (*name, if *name == field { value } else { *default }))
            .collect();

        app.post("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form(form)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "allow"),
            ("port", "6000:6007"),
            ("protocol", "any"),
            ("from", ""),
            ("comment", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["protocol"]);

    assert!(!ran_command_starting_with(&processes, "sudo -n ufw allow "));
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn blocking_a_protected_port_for_everyone_is_refused(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    for (action, port) in [("deny", "22"), ("reject", "20:30")] {
        app.post("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([
                ("action", action),
                ("port", port),
                ("protocol", "tcp"),
                ("from", ""),
                ("comment", ""),
            ])
            .await
            .assert_redirect_back_with_errors(&["port"]);
    }

    assert!(!ran_command_starting_with(&processes, "sudo -n ufw deny "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw reject "));

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "deny"),
            ("port", "22"),
            ("protocol", "tcp"),
            ("from", "198.51.100.7"),
            ("comment", "Attacker"),
        ])
        .await
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw deny proto tcp from 198.51.100.7 to any port 22 comment Attacker");

    Ok(())
}

#[laravel::test]
async fn deleting_a_rule_runs_ufw_delete_with_the_rule(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    app.delete("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([(
            "spec",
            "allow from 10.0.0.0/8 to any port 3306 proto tcp comment 'Database'",
        )])
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw delete allow from 10.0.0.0/8 to any port 3306 proto tcp");

    app.assert_database_has(
        "audit_logs",
        json!({
            "action": "firewall.rule_delete",
            "target": "allow from 10.0.0.0/8 to any port 3306 proto tcp comment 'Database'",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deleting_an_unknown_or_the_last_protected_rule_is_refused(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    for spec in ["allow 22/tcp", "allow 9999/tcp", "allow 22/tcp; reboot"] {
        app.delete("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([("spec", spec)])
            .await
            .assert_redirect_to("/firewall")
            .assert_session_present("error");
    }

    assert!(!ran_command_starting_with(&processes, "sudo -n ufw delete "));
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn switching_on_keeps_the_protected_ports_open_first(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = process::fake()
        .with("sudo -n ufw status verbose", "Status: inactive\n")
        .with(
            "sudo -n ufw show added",
            "Added user rules (see 'ufw status' for running firewall):\nufw allow 80/tcp\n",
        );

    app.post("/firewall/enable")
        .acting_as(&user)
        .from("/firewall")
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status");

    let allow = position(
        &processes,
        "sudo -n ufw allow 22/tcp comment 'Kept open by Plus Manager'",
    );
    let enable = position(&processes, "sudo -n ufw --force enable");
    assert!(
        allow < enable,
        "the protected port is opened before the firewall goes on"
    );
    app.assert_database_has("audit_logs", json!({ "action": "firewall.enable" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn switching_on_adds_no_rule_when_the_protected_ports_are_open(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    app.post("/firewall/enable")
        .acting_as(&user)
        .from("/firewall")
        .await
        .assert_session_present("status");

    processes.assert_not_ran("sudo -n ufw allow 22/tcp comment 'Kept open by Plus Manager'");
    processes.assert_ran("sudo -n ufw --force enable");

    Ok(())
}

#[laravel::test]
async fn switching_off_runs_ufw_disable(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    app.post("/firewall/disable")
        .acting_as(&user)
        .from("/firewall")
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw disable");
    app.assert_database_has("audit_logs", json!({ "action": "firewall.disable" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_failed_ufw_command_flashes_the_error(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let _processes = ufw().with(
        "sudo -n ufw --force enable",
        process::result()
            .error_output("ERROR: problem running ufw-init\n")
            .exit_code(1),
    );

    app.post("/firewall/enable")
        .acting_as(&user)
        .from("/firewall")
        .await
        .assert_session_where("error", |error: String| error.contains("ufw-init"))
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn changes_need_the_manage_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let processes = ufw();

    app.post("/firewall/enable").acting_as(&user).await.assert_forbidden();
    app.post("/firewall/disable").acting_as(&user).await.assert_forbidden();
    app.post("/firewall/rules")
        .acting_as(&user)
        .form([("action", "allow"), ("port", "80"), ("protocol", "tcp")])
        .await
        .assert_forbidden();
    app.delete("/firewall/rules")
        .acting_as(&user)
        .form([("spec", "deny 9092")])
        .await
        .assert_forbidden();

    processes.assert_nothing_ran();

    Ok(())
}
