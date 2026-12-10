use laravel::inertia::{self, Page, props};

use crate::models::AuditLog;

pub async fn index() -> laravel::Result<Page> {
    let entries = AuditLog::query()
        .order_by(AuditLog::created_at.desc())
        .order_by(AuditLog::id.desc())
        .paginate(50)
        .await?
        .map(AuditLog::entry);

    Ok(inertia::render("Audit/Index", props! { entries }))
}
