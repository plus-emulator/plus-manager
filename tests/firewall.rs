mod support;

use app::config::server::FirewallConfig;
use app::services::firewall::{Firewall, NewRule, Protocol, Rule, RuleAction, keeps_open, parse_rule};
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::admin_with;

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

fn ufw_with_rules(rules: &str) -> process::ProcessFake {
    process::fake()
        .with("sudo -n ufw status verbose", STATUS)
        .with(
            "sudo -n ufw show added",
            process::result().output(format!(
                "Added user rules (see 'ufw status' for running firewall):\n{rules}"
            )),
        )
        .with("ss *", LISTENING)
}

fn rule(spec: &str) -> Rule {
    parse_rule(spec).unwrap_or_else(|| panic!("`{spec}` is a rule"))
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
        .equals("read_error", Value::Null)
        .equals("status", Value::Null)
        .equals(
            "firewall_status",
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
        .equals(
            "firewall_status",
            json!({ "active": false, "incoming": null, "outgoing": null }),
        )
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
        .equals("firewall_status", Value::Null)
        .equals("rules", json!([]))
        .equals("error", Value::Null)
        .equals("read_error", "sudo: a password is required")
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
        .equals("firewall_status", Value::Null)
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

    processes.assert_ran("sudo -n ufw prepend deny proto udp from 203.0.113.0/24 to any port 9000:9100");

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

    processes.assert_ran("sudo -n ufw prepend deny proto tcp from 198.51.100.7 to any port 22 comment Attacker");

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
        "sudo -n ufw prepend allow 22/tcp comment 'Kept open by Plus Manager'",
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
    processes.assert_not_ran("sudo -n ufw prepend allow 22/tcp comment 'Kept open by Plus Manager'");
    processes.assert_ran("sudo -n ufw --force enable");

    Ok(())
}

#[laravel::test]
async fn the_firewall_page_keeps_action_messages_with_the_current_status(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView, Permission::FirewallManage]).await?;
    firewall(&app);
    let _processes = ufw().with(
        "sudo -n ufw disable",
        process::result().error_output("disable failed\n").exit_code(1),
    );

    app.post("/firewall/enable")
        .acting_as(&user)
        .from("/firewall")
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("status", "The firewall is on.")
        .equals("firewall_status.active", true);

    app.post("/firewall/disable")
        .acting_as(&user)
        .from("/firewall")
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("error", "disable failed")
        .equals("read_error", Value::Null)
        .equals("firewall_status.active", true);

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

#[laravel::test]
async fn blocking_a_protected_port_for_a_large_network_is_refused(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    for (action, port, protocol, from) in [
        ("deny", "22", "tcp", "0.0.0.0/0"),
        ("deny", "22", "any", "::/0"),
        ("deny", "22", "tcp", "10.0.0.0/7"),
        ("reject", "20:30", "tcp", "0.0.0.0/0"),
    ] {
        app.post("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([
                ("action", action),
                ("port", port),
                ("protocol", protocol),
                ("from", from),
                ("comment", ""),
            ])
            .await
            .assert_redirect_back_with_errors(&["port"])
            .assert_invalid_messages(&[("port", "Port 22 must stay open")]);
    }

    assert!(!ran_command_starting_with(&processes, "sudo -n ufw deny "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw reject "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw prepend "));
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn blocking_a_protected_port_over_udp_is_allowed(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    app.post("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([
            ("action", "deny"),
            ("port", "22"),
            ("protocol", "udp"),
            ("from", ""),
            ("comment", ""),
        ])
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw prepend deny proto udp from any to any port 22");

    Ok(())
}

#[laravel::test]
async fn block_rules_go_in_front_of_the_allow_rules(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    for (action, port, protocol, from) in [
        ("deny", "80", "tcp", "1.2.3.4"),
        ("reject", "9092", "any", ""),
        ("allow", "8080", "tcp", ""),
        ("limit", "8443", "tcp", ""),
    ] {
        app.post("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([
                ("action", action),
                ("port", port),
                ("protocol", protocol),
                ("from", from),
                ("comment", ""),
            ])
            .await
            .assert_session_present("status");
    }

    processes.assert_ran("sudo -n ufw prepend deny proto tcp from 1.2.3.4 to any port 80");
    processes.assert_ran("sudo -n ufw prepend reject from any to any port 9092");
    processes.assert_ran("sudo -n ufw allow proto tcp from any to any port 8080");
    processes.assert_ran("sudo -n ufw limit proto tcp from any to any port 8443");
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw deny "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw reject "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw prepend allow "));
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw prepend limit "));

    Ok(())
}

#[laravel::test]
async fn a_comment_must_start_with_a_letter_or_a_digit(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw();

    for comment in ["--dry-run", "-v", ".hidden"] {
        app.post("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([
                ("action", "allow"),
                ("port", "8080"),
                ("protocol", "tcp"),
                ("from", ""),
                ("comment", comment),
            ])
            .await
            .assert_redirect_back_with_errors(&["comment"]);
    }

    assert!(!ran_command_starting_with(&processes, "sudo -n ufw allow "));

    Ok(())
}

#[laravel::test]
async fn switching_on_opens_a_protected_port_in_front_when_no_rule_keeps_it_open(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);

    for rules in [
        "ufw deny 22\nufw allow 22/tcp\n",
        "ufw deny from 0.0.0.0/0 to any port 22\nufw allow 22/tcp\n",
        "ufw allow from 203.0.113.7 to any port 22\n",
        "ufw allow out 22/tcp\n",
        "ufw allow 22/udp\n",
    ] {
        let processes = ufw_with_rules(rules);

        app.post("/firewall/enable")
            .acting_as(&user)
            .from("/firewall")
            .await
            .assert_session_present("status");

        let allow = position(
            &processes,
            "sudo -n ufw prepend allow 22/tcp comment 'Kept open by Plus Manager'",
        );
        let enable = position(&processes, "sudo -n ufw --force enable");
        assert!(
            allow < enable,
            "port 22 is opened before the firewall goes on for {rules:?}"
        );
        processes.assert_not_ran("sudo -n ufw allow 22/tcp comment 'Kept open by Plus Manager'");
    }

    Ok(())
}

#[laravel::test]
async fn switching_on_adds_nothing_when_the_first_rule_for_a_protected_port_opens_it(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);

    for rules in [
        "ufw allow 22/tcp\nufw deny 22\n",
        "ufw allow 22\n",
        "ufw limit 22/tcp\n",
        "ufw deny from 198.51.100.7 to any port 22\nufw allow 22/tcp\n",
    ] {
        let processes = ufw_with_rules(rules);

        app.post("/firewall/enable")
            .acting_as(&user)
            .from("/firewall")
            .await
            .assert_session_present("status");

        assert!(
            !ran_command_starting_with(&processes, "sudo -n ufw prepend allow 22/tcp"),
            "nothing is added for {rules:?}"
        );
        assert!(
            !ran_command_starting_with(&processes, "sudo -n ufw allow 22/tcp"),
            "nothing is added for {rules:?}"
        );
        processes.assert_ran("sudo -n ufw --force enable");
    }

    Ok(())
}

const PORT_22_RULES: &str = "ufw deny from 198.51.100.7 to any port 22
ufw allow from 203.0.113.7 to any port 22
ufw allow out 22/tcp
ufw allow 22/tcp
ufw deny 22
ufw allow 22
";

#[laravel::test]
async fn only_the_rule_that_keeps_a_protected_port_open_is_marked_protected(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = ufw_with_rules(PORT_22_RULES);

    let response = app.get("/firewall").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.has_count("rules", 6);

    let protected: Vec<(String, bool)> = page
        .prop("rules")
        .and_then(Value::as_array)
        .map(|rules| {
            rules
                .iter()
                .map(|rule| {
                    (
                        rule["spec"].as_str().unwrap_or_default().to_owned(),
                        rule["protected"].as_bool().unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        protected,
        [
            ("deny from 198.51.100.7 to any port 22".to_owned(), false),
            ("allow from 203.0.113.7 to any port 22".to_owned(), false),
            ("allow out 22/tcp".to_owned(), false),
            ("allow 22/tcp".to_owned(), true),
            ("deny 22".to_owned(), false),
            ("allow 22".to_owned(), false),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn deleting_the_rule_that_keeps_a_protected_port_open_is_refused(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);

    for rules in [
        "ufw allow 22/tcp\nufw deny from 0.0.0.0/0 to any port 22\nufw allow 22\n",
        PORT_22_RULES,
    ] {
        let processes = ufw_with_rules(rules);

        app.delete("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([("spec", "allow 22/tcp")])
            .await
            .assert_redirect_to("/firewall")
            .assert_session_where("error", |error: String| error.contains("keeps a protected port open"));

        assert!(
            !ran_command_starting_with(&processes, "sudo -n ufw delete "),
            "nothing is deleted for {rules:?}"
        );
    }

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_rule_that_does_not_open_a_protected_port_to_everyone_is_allowed(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);
    let processes = ufw_with_rules("ufw allow from 203.0.113.7 to any port 22\n");

    app.delete("/firewall/rules")
        .acting_as(&user)
        .from("/firewall")
        .form([("spec", "allow from 203.0.113.7 to any port 22")])
        .await
        .assert_redirect_to("/firewall")
        .assert_session_present("status");

    processes.assert_ran("sudo -n ufw delete allow from 203.0.113.7 to any port 22");

    Ok(())
}

#[laravel::test]
async fn deleting_a_rule_is_allowed_when_another_rule_keeps_the_port_open(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);

    for (rules, spec, command) in [
        (
            "ufw allow 22/tcp\nufw allow 22\nufw deny 22\n",
            "allow 22/tcp",
            "sudo -n ufw delete allow 22/tcp",
        ),
        (
            "ufw deny 22\nufw allow 22/tcp\n",
            "deny 22",
            "sudo -n ufw delete deny 22",
        ),
    ] {
        let processes = ufw_with_rules(rules);

        app.delete("/firewall/rules")
            .acting_as(&user)
            .from("/firewall")
            .form([("spec", spec)])
            .await
            .assert_session_present("status");

        processes.assert_ran(command);
    }

    Ok(())
}

#[laravel::test]
async fn an_outgoing_rule_does_not_allow_a_listening_port(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallView]).await?;
    firewall(&app);
    let _processes = ufw_with_rules("ufw allow out 3773/tcp\nufw allow from 10.0.0.0/8 to any port 30002 proto tcp\n");

    let response = app.get("/firewall").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    let allowed = |port: u64| {
        page.prop("ports")
            .and_then(Value::as_array)
            .and_then(|ports| ports.iter().find(|entry| entry["port"] == port))
            .and_then(|entry| entry["allowed"].as_bool())
    };

    assert_eq!(allowed(3773), Some(false), "an outgoing rule does not count");
    assert_eq!(allowed(30002), Some(true), "a rule for one network still counts");

    Ok(())
}

#[test]
fn a_rule_opens_a_port_only_for_everyone_coming_in_over_tcp() {
    for spec in [
        "allow 22/tcp",
        "allow 22",
        "limit 22/tcp",
        "allow 20:30/tcp",
        "allow in 22/tcp",
        "allow proto tcp from any to any port 22",
    ] {
        assert!(rule(spec).opens(22), "`{spec}` opens port 22");
    }

    for spec in [
        "allow 22/udp",
        "allow from 203.0.113.7 to any port 22",
        "allow out 22/tcp",
        "allow from any to 10.0.0.5 port 22 proto tcp",
        "deny 22",
        "allow 80/tcp",
        "allow in on tailscale0",
    ] {
        assert!(!rule(spec).opens(22), "`{spec}` does not open port 22");
    }
}

#[test]
fn a_rule_closes_a_port_when_it_blocks_everyone_or_a_large_network() {
    for spec in [
        "deny 22",
        "reject 22/tcp",
        "deny in 22/tcp",
        "deny 20:30/tcp",
        "deny proto tcp from any to any port 22",
        "deny from 0.0.0.0/0 to any port 22",
        "deny from 10.0.0.0/7 to any port 22 proto tcp",
        "deny from ::/0 to any port 22",
        "deny from 2000::/15 to any port 22",
    ] {
        assert!(rule(spec).closes(22), "`{spec}` closes port 22");
    }

    for spec in [
        "deny from 10.0.0.0/8 to any port 22",
        "deny from 2001:db8::/16 to any port 22",
        "deny from 198.51.100.7 to any port 22",
        "deny from 2001:db8::1 to any port 22",
        "deny 22/udp",
        "deny out 22/tcp",
        "deny from any to 10.0.0.5 port 22 proto tcp",
        "deny 80",
        "allow 22/tcp",
        "limit 22/tcp",
    ] {
        assert!(!rule(spec).closes(22), "`{spec}` does not close port 22");
    }
}

#[test]
fn the_first_rule_that_opens_or_closes_a_port_decides_if_it_stays_open() {
    let rules = |specs: &[&str]| specs.iter().map(|spec| rule(spec)).collect::<Vec<_>>();

    assert!(keeps_open(&rules(&["allow 22/tcp", "deny 22"]), 22));
    assert!(keeps_open(
        &rules(&["deny from 198.51.100.7 to any port 22", "allow 22/tcp"]),
        22
    ));
    assert!(!keeps_open(&rules(&["deny 22", "allow 22/tcp"]), 22));
    assert!(!keeps_open(&rules(&["allow from 203.0.113.7 to any port 22"]), 22));
    assert!(!keeps_open(&rules(&["allow out 22/tcp"]), 22));
    assert!(!keeps_open(&rules(&["allow 80/tcp"]), 22));
    assert!(!keeps_open(&[], 22));
}

#[test]
fn a_block_rule_without_a_port_or_with_an_app_name_closes_every_port() {
    for spec in [
        "deny from 0.0.0.0/0",
        "deny from 10.0.0.0/7",
        "reject from ::/0",
        "deny OpenSSH",
        "deny in on eth0 22/tcp",
        "deny in on eth0 to any port 22",
    ] {
        assert!(rule(spec).closes(22), "`{spec}` closes port 22");
    }

    for spec in [
        "deny from 198.51.100.7",
        "deny from 10.0.0.0/8",
        "deny out from 0.0.0.0/0",
        "deny proto udp from 0.0.0.0/0",
        "allow OpenSSH",
    ] {
        assert!(!rule(spec).closes(22), "`{spec}` does not close port 22");
    }
}

#[test]
fn a_rule_for_one_network_interface_or_an_app_name_does_not_open_a_port() {
    for spec in [
        "allow in on eth0 22/tcp",
        "allow in on tailscale0 to any port 22",
        "allow OpenSSH",
        "allow from 0.0.0.0/0",
    ] {
        assert!(!rule(spec).opens(22), "`{spec}` does not open port 22 for everyone");
    }

    assert!(rule("allow in 22/tcp").opens(22));
}

#[test]
fn a_port_is_not_kept_open_behind_a_block_rule_for_every_port() {
    let rules = |specs: &[&str]| specs.iter().map(|spec| rule(spec)).collect::<Vec<_>>();

    assert!(!keeps_open(&rules(&["deny from 0.0.0.0/0", "allow 22/tcp"]), 22));
    assert!(!keeps_open(&rules(&["deny OpenSSH", "allow 22/tcp"]), 22));
    assert!(!keeps_open(&rules(&["allow in on eth0 22/tcp"]), 22));
    assert!(keeps_open(&rules(&["deny from 198.51.100.7", "allow 22/tcp"]), 22));
    assert!(keeps_open(&rules(&["allow 22/tcp", "deny from 0.0.0.0/0"]), 22));
}

#[laravel::test]
async fn switching_on_opens_a_protected_port_in_front_of_a_block_rule_for_every_port(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    firewall(&app);

    for rules in [
        "ufw deny from 0.0.0.0/0\nufw allow 22/tcp\n",
        "ufw deny OpenSSH\nufw allow 22/tcp\n",
        "ufw allow in on eth0 22/tcp\n",
    ] {
        let processes = ufw_with_rules(rules);

        app.post("/firewall/enable")
            .acting_as(&user)
            .from("/firewall")
            .await
            .assert_session_present("status");

        let allow = position(
            &processes,
            "sudo -n ufw prepend allow 22/tcp comment 'Kept open by Plus Manager'",
        );
        let enable = position(&processes, "sudo -n ufw --force enable");
        assert!(allow < enable, "port 22 is opened first for {rules:?}");
    }

    Ok(())
}

#[laravel::test]
async fn invalid_protected_ports_prevent_firewall_changes(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::FirewallManage]).await?;
    let processes = ufw();

    for ports in ["22,typo", "0", "65536", "22,,80", "22,", "22/tcp", "+22"] {
        app.swap(Firewall::new(FirewallConfig {
            command: Some("sudo -n ufw".to_owned()),
            protected_ports: ports.to_owned(),
        }));
        app.post("/firewall/enable")
            .acting_as(&user)
            .from("/firewall")
            .await
            .assert_session_where("error", |error: String| error.contains("FIREWALL_PROTECTED_PORTS"));
    }

    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn the_firewall_service_refuses_rules_that_block_protected_ports(_app: Application) -> laravel::Result<()> {
    let processes = ufw();
    let firewall = Firewall::new(FirewallConfig {
        command: Some("sudo -n ufw".to_owned()),
        protected_ports: "22, 443".to_owned(),
    });
    let rule = NewRule {
        action: RuleAction::Reject,
        port: "440:445".to_owned(),
        protocol: Protocol::Tcp,
        from: None,
        comment: None,
    };

    let error = firewall.add(&rule).await.unwrap_err();
    assert!(error.to_string().contains("443"));
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn an_empty_protected_port_list_still_allows_changes(_app: Application) -> laravel::Result<()> {
    let processes = ufw();
    let firewall = Firewall::new(FirewallConfig {
        command: Some("sudo -n ufw".to_owned()),
        protected_ports: String::new(),
    });

    firewall.enable().await?;
    processes.assert_ran("sudo -n ufw --force enable");
    assert!(!ran_command_starting_with(&processes, "sudo -n ufw prepend "));

    Ok(())
}
