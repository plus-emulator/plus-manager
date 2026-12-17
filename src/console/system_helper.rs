use laravel::console::{Console, command};

#[doc = "Run the Windows system helper. It applies the panel's firewall, IIS and maintenance requests as LocalSystem."]
#[command("system-helper")]
async fn system_helper(
    #[doc = "The SID of the account that may connect, for example the SID of NT SERVICE\\PlusManager."]
    #[arg(long)]
    allow: String,
    #[doc = "The named pipe to listen on."]
    #[arg(long, default_value = crate::services::system_helper::DEFAULT_PIPE)]
    pipe: String,
    #[doc = "The PlusEMU installer folder with plusemu-update.ps1, plusemu-backup.ps1 and the backups."]
    #[arg(long, default_value = r"C:\ProgramData\PlusEMU")]
    state_dir: String,
    #[doc = "The folder for the IIS sites that the panel adds. The helper keeps it closed to everyone except IIS, which may read it."]
    #[arg(long, default_value = r"C:\ProgramData\PlusEMU\manager-sites")]
    sites_dir: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    run(allow, pipe, state_dir, sites_dir, console).await
}

#[cfg(windows)]
async fn run(
    allow: String,
    pipe: String,
    state_dir: String,
    sites_dir: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    use crate::services::system_helper::{Helper, serve};

    let helper = std::sync::Arc::new(Helper::new(state_dir.into(), sites_dir.into()));
    console.info(format!("The system helper listens on {pipe}."));
    if let Err(error) = serve(helper, &pipe, &allow).await {
        console.error(format!("The system helper stopped: {error}"));
        return Ok(1);
    }
    Ok(0)
}

#[cfg(not(windows))]
async fn run(
    _allow: String,
    _pipe: String,
    _state_dir: String,
    _sites_dir: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    console.error("The system helper runs only on Windows. On Linux, use the installer's plus-manager-system command.");
    Ok(1)
}
