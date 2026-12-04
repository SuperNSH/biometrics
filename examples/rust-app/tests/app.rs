use std::sync::OnceLock;
use std::time::SystemTime;

use nsh_biometrics::{BiometricType, FakeBackend, LocalAuth};
use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;

static FAKE: OnceLock<FakeBackend> = OnceLock::new();

fn fake() -> FakeBackend {
    FAKE.get_or_init(FakeBackend::new).clone()
}

#[component]
pub fn TestApp() -> impl IntoElement {
    rust_app::screen(LocalAuth::with_backend(fake()))
}

#[test]
fn availability_renders_and_refreshes_with_fake_backend() -> Result<(), String> {
    let backend = fake();
    backend.set_device_supported(Ok(true));
    backend.set_can_check_biometrics(Ok(true));
    backend.set_available_biometrics(Ok(vec![BiometricType::Face]));

    let config = EngineConfig {
        clock: Clock::manual(SystemTime::UNIX_EPOCH),
        ..EngineConfig::new(Root::of::<TestApp>())
    };
    let mut app = Headless::start(config).map_err(|e| format!("the engine did not start: {e}"))?;
    app.wait_for("supported=true enrolled=true kinds=[Face]")?;

    backend.set_available_biometrics(Ok(vec![BiometricType::Fingerprint]));
    app.press("id:refresh").map_err(|e| e.to_string())?;
    app.wait_for("supported=true enrolled=true kinds=[Fingerprint]")?;
    Ok(())
}
