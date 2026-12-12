use std::collections::HashSet;

use laravel::http::{File, UploadedFile};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::assets::{Assets, clean, is_preview, join_path, valid_upload_name};

#[laravel::query]
pub struct FilePath {
    path: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    path: Option<String>,
    #[validate(required)]
    files: Vec<UploadedFile>,
    overwrite: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Remove {
    #[validate(required)]
    path: String,
}

pub async fn show(
    Params(key): Params<String>,
    Query(query): Query<FilePath>,
    assets: Inject<Assets>,
) -> laravel::Result<File> {
    let Some(root) = assets.root(&key) else {
        laravel::abort!(404);
    };
    let path = query.path.unwrap_or_default();
    let Ok(file) = assets.file(root, &path) else {
        laravel::abort!(404);
    };
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let file = if is_preview(&name) {
        File::new(file)
    } else {
        File::download(file)
    };

    Ok(file)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(key): Params<String>,
    assets: Inject<Assets>,
    input: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let Some(root) = assets.root(&key) else {
        laravel::abort!(404);
    };
    let path = input.path.clone().unwrap_or_default();
    let (Some(folder_path), Ok(folder)) = (clean(&path), assets.folder(root, &path)) else {
        laravel::abort!(404);
    };
    let overwrite = input.overwrite.unwrap_or(false);
    let limit = assets.max_upload_mb() * 1024 * 1024;

    let mut names = HashSet::new();
    let mut problems = Vec::new();
    for file in &input.files {
        let name = file.client_name();
        if !valid_upload_name(name) {
            problems.push(format!("{name} has a name or type that is not allowed"));
        } else if file.size() > limit {
            problems.push(format!("{name} is larger than {} MB", assets.max_upload_mb()));
        } else if !overwrite && !names.insert(name) {
            problems.push(format!("{name} appears more than once"));
        } else if !overwrite && folder.join(name).symlink_metadata().is_ok() {
            problems.push(format!("{name} already exists"));
        }
    }
    if !problems.is_empty() {
        return Ok(Redirect::back().with("error", format!("Nothing is uploaded. {}.", problems.join(". "))));
    }

    for file in &input.files {
        let name = file.client_name();
        if let Err(error) = assets.store(&folder, name, file.path(), overwrite).await {
            return Ok(Redirect::back().with("error", error.to_string()));
        }
        let target = format!("{}/{}", root.key, join_path(&folder_path, name));
        AuditLog::record(&user, AuditAction::AssetUpload, Some(&target), input.request().ip()).await?;
    }

    let count = input.files.len();
    let status = if count == 1 {
        format!("{} is uploaded.", input.files[0].client_name())
    } else {
        format!("{count} files are uploaded.")
    };

    Ok(Redirect::back().with("status", status))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(key): Params<String>,
    assets: Inject<Assets>,
    input: ValidRequest<Remove>,
) -> laravel::Result<Redirect> {
    let Some(root) = assets.root(&key) else {
        laravel::abort!(404);
    };
    let Some(path) = clean(&input.path) else {
        laravel::abort!(404);
    };
    if assets.file(root, &path).is_err() {
        laravel::abort!(404);
    }

    if let Err(error) = assets.delete(root, &path).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    let target = format!("{}/{path}", root.key);
    AuditLog::record(&user, AuditAction::AssetDelete, Some(&target), input.request().ip()).await?;

    Ok(Redirect::back().with("status", format!("{path} is deleted.")))
}
