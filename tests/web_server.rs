mod support;

use std::fs;
use std::path::{Path, PathBuf};
use support::admin_with;

use app::config::server::WebServerConfig;
use app::services::nginx::{WebServer, WebServerError};
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const CONFIG: &str = r#"# Main site { not a block
server {
    listen 80;
    server_name example.com www.example.com;
    add_header X-Note "a { b";
    location / {
        proxy_pass http://127.0.0.1:3000;
    }
}

# Old name
server {
    listen 80;
    server_name old.example.com;
    return 301 https://example.com$request_uri;
}

server {
    listen 80;
    server_name files.example.com;
    root /var/www/files;
}
"#;

struct Site {
    _dir: TempDir,
    config: PathBuf,
    backups: PathBuf,
}

impl Site {
    fn read(&self) -> String {
        fs::read_to_string(&self.config).expect("config is readable")
    }

    fn backup_files(&self) -> Vec<PathBuf> {
        match fs::read_dir(&self.backups) {
            Ok(entries) => entries.map(|entry| entry.expect("entry").path()).collect(),
            Err(_) => Vec::new(),
        }
    }
}

fn web_server(app: &Application, control_command: Option<&str>) -> Site {
    let dir = TempDir::new().expect("temp dir");
    let config = dir.path().join("default.conf");
    let backups = dir.path().join("backups");
    fs::write(&config, CONFIG).expect("config is written");
    app.swap(WebServer::new(WebServerConfig {
        config: Some(path(&config)),
        control_command: control_command.map(str::to_owned),
        site_listen: "127.0.0.1:8081".to_owned(),
        backups: path(&backups),
    }));

    Site {
        _dir: dir,
        config,
        backups,
    }
}

fn path(path: &Path) -> String {
    path.to_str().expect("utf-8 path").to_owned()
}

#[laravel::test]
async fn the_web_server_page_needs_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    let _site = web_server(&app, Some("nginxctl"));

    app.get("/web-server").acting_as(&user).await.assert_forbidden();
    app.get("/web-server/config").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn the_web_server_page_lists_each_site(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView]).await?;
    let _site = web_server(&app, Some("nginxctl"));

    app.get("/web-server")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("WebServer/Index")
        .equals("configured", true)
        .equals(
            "sites",
            json!([
                {
                    "index": 0,
                    "names": ["example.com", "www.example.com"],
                    "listen": ["80"],
                    "kind": "proxy",
                    "target": "http://127.0.0.1:3000",
                },
                {
                    "index": 1,
                    "names": ["old.example.com"],
                    "listen": ["80"],
                    "kind": "redirect",
                    "target": "https://example.com$request_uri",
                },
                {
                    "index": 2,
                    "names": ["files.example.com"],
                    "listen": ["80"],
                    "kind": "files",
                    "target": "/var/www/files",
                },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_web_server_page_says_when_no_config_is_set(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView]).await?;
    app.swap(WebServer::new(WebServerConfig {
        config: None,
        control_command: None,
        site_listen: "80".to_owned(),
        backups: "storage/app/nginx-backups".to_owned(),
    }));

    app.get("/web-server")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("configured", false)
        .equals("sites", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_config_page_shows_the_config_and_the_backups(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView]).await?;
    let _site = web_server(&app, Some("nginxctl"));

    app.get("/web-server/config")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("WebServer/Config")
        .equals("config", CONFIG)
        .equals("backups", json!([]));

    Ok(())
}

#[laravel::test]
async fn web_server_read_errors_are_separate_from_action_errors(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView]).await?;
    let site = web_server(&app, Some("nginxctl"));
    fs::remove_file(site.config)?;

    for path in ["/web-server", "/web-server/config"] {
        app.get(path)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("error", Value::Null)
            .satisfies("read_error", |error: String| error.contains("could not be read"));
    }

    Ok(())
}

#[laravel::test]
async fn a_failed_save_shows_the_error_alongside_the_current_config(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView, Permission::WebServerManage]).await?;
    let _site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake().with(
        "nginxctl test",
        process::result().error_output("invalid config\n").exit_code(1),
    );

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", "server { listen 80; }}")])
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("config", CONFIG)
        .equals("error", "invalid config")
        .equals("read_error", Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_failed_site_deletion_shows_the_error_alongside_the_sites(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView, Permission::WebServerManage]).await?;
    let _site = web_server(&app, Some("nginxctl"));

    app.delete("/web-server/sites/9")
        .acting_as(&user)
        .from("/web-server")
        .form([("name", "files.example.com")])
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sites", 3)
        .equals("error", WebServerError::Changed.to_string())
        .equals("read_error", Value::Null);

    Ok(())
}

#[laravel::test]
async fn saving_the_config_tests_it_reloads_and_keeps_a_backup(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage, Permission::WebServerView]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();
    let changed = CONFIG.replace("3000", "3001");

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", changed.as_str())])
        .await
        .assert_redirect_to("/web-server/config")
        .assert_session_present("status")
        .assert_session_missing("error");

    processes.assert_ran_in_order(["nginxctl test", "nginxctl reload"]);
    assert_eq!(site.read(), changed);

    let backups = site.backup_files();
    assert_eq!(backups.len(), 1, "one backup is kept");
    assert_eq!(
        fs::read_to_string(&backups[0])?,
        CONFIG,
        "the backup holds the old config"
    );

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "webserver.update" }),
    )
    .await;

    app.get("/web-server/config")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("backups", 1)
        .has("backups.0.name")
        .has("backups.0.size")
        .has("backups.0.created_at");

    Ok(())
}

#[laravel::test]
async fn a_config_that_fails_the_test_is_put_back(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake().with(
        "nginxctl test",
        process::result()
            .error_output("nginx: [emerg] unexpected \"}\" in default.conf:12\n")
            .exit_code(1),
    );

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", "server { listen 80; }}")])
        .await
        .assert_redirect_to("/web-server/config")
        .assert_session_where("error", |error: String| error.contains("unexpected"))
        .assert_session_missing("status");

    assert_eq!(site.read(), CONFIG, "the old config is back");
    processes.assert_not_ran("nginxctl reload");
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_failed_reload_puts_the_old_config_back(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake().with(
        "nginxctl reload",
        process::result()
            .error_output("The web server does not run\n")
            .exit_code(1),
    );

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", CONFIG.replace("3000", "3001").as_str())])
        .await
        .assert_session_where("error", |error: String| error.contains("does not run"));

    assert_eq!(site.read(), CONFIG);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn without_a_control_command_nginx_itself_tests_and_reloads(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let _site = web_server(&app, None);
    let processes = process::fake();

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", CONFIG.replace("3000", "3001").as_str())])
        .await
        .assert_session_present("status");

    processes.assert_ran_in_order(["nginx -t", "nginx -s reload"]);

    Ok(())
}

#[laravel::test]
async fn saving_the_config_validates_it(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", "   ")])
        .await
        .assert_redirect_back_with_errors(&["config"]);

    processes.assert_nothing_ran();
    assert_eq!(site.read(), CONFIG);

    Ok(())
}

#[laravel::test]
async fn adding_a_site_appends_a_proxy_block(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    app.post("/web-server/sites")
        .acting_as(&user)
        .from("/web-server")
        .form([("domain", "new.example.com"), ("port", "8200")])
        .await
        .assert_redirect_to("/web-server")
        .assert_session_present("status");

    let config = site.read();
    assert!(config.starts_with(CONFIG), "the old sites stay");
    assert!(config.contains("listen 127.0.0.1:8081;"));
    assert!(config.contains("server_name new.example.com;"));
    assert!(config.contains("proxy_pass http://127.0.0.1:8200;"));
    processes.assert_ran_in_order(["nginxctl test", "nginxctl reload"]);

    app.assert_database_has(
        "audit_logs",
        json!({ "action": "webserver.site_create", "target": "new.example.com" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn adding_a_site_validates_the_domain_and_the_port(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    for domain in ["bad domain", "a;b.com", "-x.com", "example", "www.example.com"] {
        app.post("/web-server/sites")
            .acting_as(&user)
            .from("/web-server")
            .form([("domain", domain), ("port", "8200")])
            .await
            .assert_redirect_back_with_errors(&["domain"]);
    }

    for port in ["0", "70000", "http"] {
        app.post("/web-server/sites")
            .acting_as(&user)
            .from("/web-server")
            .form([("domain", "new.example.com"), ("port", port)])
            .await
            .assert_redirect_back_with_errors(&["port"]);
    }

    processes.assert_nothing_ran();
    assert_eq!(site.read(), CONFIG);

    Ok(())
}

#[laravel::test]
async fn deleting_a_site_removes_its_block_and_its_comment(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    app.delete("/web-server/sites/1")
        .acting_as(&user)
        .from("/web-server")
        .form([("name", "old.example.com")])
        .await
        .assert_redirect_to("/web-server")
        .assert_session_present("status");

    let config = site.read();
    assert!(!config.contains("old.example.com"));
    assert!(!config.contains("# Old name"));
    assert!(config.contains("server_name example.com www.example.com;"));
    assert!(config.contains("server_name files.example.com;"));
    processes.assert_ran_in_order(["nginxctl test", "nginxctl reload"]);

    app.assert_database_has(
        "audit_logs",
        json!({ "action": "webserver.site_delete", "target": "old.example.com" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_site_that_changed_does_nothing(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    app.delete("/web-server/sites/1")
        .acting_as(&user)
        .from("/web-server")
        .form([("name", "files.example.com")])
        .await
        .assert_redirect_to("/web-server")
        .assert_session_present("error");

    app.delete("/web-server/sites/9")
        .acting_as(&user)
        .from("/web-server")
        .form([("name", "files.example.com")])
        .await
        .assert_session_present("error");

    assert_eq!(site.read(), CONFIG);
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn a_backup_can_be_restored(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage, Permission::WebServerView]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake();
    let changed = CONFIG.replace("3000", "3001");

    app.put("/web-server/config")
        .acting_as(&user)
        .form([("config", changed.as_str())])
        .await;

    let response = app.get("/web-server/config").acting_as(&user).await;
    let name = response
        .assert_inertia()
        .prop("backups.0.name")
        .and_then(Value::as_str)
        .expect("a backup name")
        .to_owned();

    app.post(format!("/web-server/backups/{name}/restore"))
        .acting_as(&user)
        .from("/web-server/config")
        .await
        .assert_redirect_to("/web-server/config")
        .assert_session_present("status");

    assert_eq!(site.read(), CONFIG);
    app.assert_database_has("audit_logs", json!({ "action": "webserver.restore", "target": name }))
        .await;

    Ok(())
}

#[laravel::test]
async fn an_unknown_backup_gives_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    for name in ["nope.conf", "..%2Fdefault.conf", "%2Fetc%2Fpasswd"] {
        app.post(format!("/web-server/backups/{name}/restore"))
            .acting_as(&user)
            .await
            .assert_not_found();
    }

    assert_eq!(site.read(), CONFIG);
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn changes_need_the_manage_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerView]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();

    app.put("/web-server/config")
        .acting_as(&user)
        .form([("config", "server {}")])
        .await
        .assert_forbidden();
    app.post("/web-server/sites")
        .acting_as(&user)
        .form([("domain", "new.example.com"), ("port", "8200")])
        .await
        .assert_forbidden();
    app.delete("/web-server/sites/0")
        .acting_as(&user)
        .form([("name", "example.com")])
        .await
        .assert_forbidden();

    assert_eq!(site.read(), CONFIG);
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn adding_a_site_checks_the_domain_under_the_lock(app: Application) -> laravel::Result<()> {
    let site = web_server(&app, Some("nginxctl"));
    let processes = process::fake();
    let server = WebServer::new(WebServerConfig {
        config: Some(path(&site.config)),
        control_command: Some("nginxctl".to_owned()),
        site_listen: "127.0.0.1:8081".to_owned(),
        backups: path(&site.backups),
    });

    let result = server.add_site("old.example.com", 8200).await;
    assert!(matches!(result, Err(WebServerError::Exists)), "got {result:?}");
    assert_eq!(site.read(), CONFIG);
    processes.assert_nothing_ran();

    let (first, second) = tokio::join!(
        server.add_site("new.example.com", 8200),
        server.add_site("new.example.com", 8201),
    );
    assert_eq!(
        usize::from(first.is_ok()) + usize::from(second.is_ok()),
        1,
        "only one of two adds at once goes through"
    );
    assert!(matches!(first.err().or(second.err()), Some(WebServerError::Exists)));
    assert_eq!(site.read().matches("server_name new.example.com;").count(), 1);

    Ok(())
}

#[laravel::test]
async fn deleting_an_inline_site_preserves_sibling_blocks_and_directives(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake();
    let before = "http { server { server_name first.example.com; } ";
    let after = " server { server_name last.example.com; } }\n";
    fs::write(
        &site.config,
        format!("{before}server {{ server_name old.example.com; }}{after}"),
    )?;

    app.delete("/web-server/sites/1")
        .acting_as(&user)
        .from("/web-server")
        .form([("name", "old.example.com")])
        .await
        .assert_session_present("status");

    assert_eq!(site.read(), format!("{before}{after}"));
    Ok(())
}

#[laravel::test]
async fn saving_replaces_the_complete_config_and_preserves_its_link_and_mode(app: Application) -> laravel::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake();
    let target = site.config.with_extension("target");
    fs::rename(&site.config, &target)?;
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640))?;
    symlink(&target, &site.config)?;
    let previous = fs::File::open(&target)?;

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", "server { listen 8080; }")])
        .await
        .assert_session_present("status");

    assert_eq!(std::io::read_to_string(previous)?, CONFIG);
    assert_eq!(fs::read_link(&site.config)?, target);
    assert_eq!(fs::metadata(&target)?.permissions().mode() & 0o777, 0o640);
    assert_eq!(site.read().trim(), "server { listen 8080; }");
    Ok(())
}

#[laravel::test]
async fn nginx_config_backups_are_private(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::WebServerManage]).await?;
    let site = web_server(&app, Some("nginxctl"));
    let _processes = process::fake();

    app.put("/web-server/config")
        .acting_as(&user)
        .from("/web-server/config")
        .form([("config", "server { listen 8080; }")])
        .await
        .assert_session_present("status");

    assert_eq!(support::mode(&site.backup_files()[0]), 0o600);
    assert_eq!(support::mode(&site.backups), 0o700);
    Ok(())
}
