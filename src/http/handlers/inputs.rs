use laravel::http::UploadedFile;

use crate::services::system::PowerAction;

#[laravel::input]
#[validate(authenticated)]
pub struct PackageUpload {
    #[validate(required)]
    pub package: UploadedFile,
    pub replace: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PluginToggle {
    pub enabled: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Power {
    pub action: PowerAction,
}
