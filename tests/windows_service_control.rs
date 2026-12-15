#![cfg(windows)]

use app::config::emulator::EmulatorConfig;
use app::config::server::ServicesConfig;
use app::services::system::{PowerAction, ServiceHost, ServiceManager, ServiceState};
use laravel::testing::prelude::*;

const SERVICE: &str = "W32Time";

#[laravel::test]
async fn powershell_controls_and_reads_a_real_windows_service(_app: Application) -> laravel::Result<()> {
    let manager = ServiceManager::on(
        ServiceHost::Windows,
        ServicesConfig {
            control_command: None,
            services: String::new(),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: SERVICE.to_owned(),
        },
    );

    for (action, state) in [
        (PowerAction::Start, ServiceState::Running),
        (PowerAction::Stop, ServiceState::Stopped),
        (PowerAction::Restart, ServiceState::Running),
        (PowerAction::Stop, ServiceState::Stopped),
    ] {
        manager.run(SERVICE, action).await.expect("the power action failed");
        assert_eq!(manager.state(SERVICE).await, state, "after {}", action.verb());
    }

    let error = manager
        .run("PlusManagerMissingService", PowerAction::Start)
        .await
        .expect_err("a missing service must fail");
    assert!(error.to_string().contains("PlusManagerMissingService"), "{error}");
    assert_eq!(error.to_string().lines().count(), 1, "{error}");
    assert_eq!(manager.state("PlusManagerMissingService").await, ServiceState::Unknown);

    Ok(())
}
