use crate::config::server::R2Config;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::backups::{BackupError, Backups};
use crate::services::maintenance::Maintenance;

pub async fn index(settings: Section<R2Config>, manager: Inject<Maintenance>) -> Page {
    let store = Backups::new(&settings);
    let configured = store.bucket.is_some();
    let restore = match &store.bucket {
        Some(bucket) => manager.recovers(bucket).await,
        None => false,
    };
    let mut props = props! { configured, restore, bucket => &store.bucket, nightly => store.nightly };
    if configured {
        props.insert("backups", inertia::defer(async move || store.list().await.ok()));
    } else {
        props.insert("backups", ());
    }
    inertia::render("Backups/Index", props)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    settings: Section<R2Config>,
    request: Request,
) -> laravel::Result<Redirect> {
    match Backups::new(&settings).delete(&id).await {
        Ok(()) => {}
        Err(BackupError::Invalid) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    }
    AuditLog::record(&user, AuditAction::BackupDelete, Some(&id), request.ip()).await?;
    Ok(Redirect::back().with("status", "R2 backup deleted."))
}
