use laravel::db::seeder;

/// Creates nothing. Run `manager:install` to create the first super admin.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    Ok(())
}
