use crate::config::server::R2Config;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::backups::{BackupError, Backups};

pub async fn index(settings: Section<R2Config>) -> Page {
    let store = Backups::new(&settings);
    let backups = store.list().await.ok();
    inertia::render(
        "Backups/Index",
        props! { configured => store.bucket.is_some(), bucket => store.bucket, nightly => store.nightly, backups },
    )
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
