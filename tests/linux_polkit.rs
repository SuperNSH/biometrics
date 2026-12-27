#![cfg(target_os = "linux")]

use std::time::Duration;

use nsh_biometrics::{AuthOptions, BiometricsError, ErrorKind, LocalAuth};

fn ask(action: &str) -> Result<bool, ErrorKind> {
    let mut options = AuthOptions::default();
    options.polkit_action_id = Some(action.to_owned());
    options.timeout = Some(Duration::from_secs(20));
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime")
        .block_on(LocalAuth::new().authenticate("Unlock", &options))
        .map_err(|error: BiometricsError| error.kind())
}

#[test]
#[ignore = "needs polkitd with tests/linux/*.policy installed, as CI does"]
fn the_linux_backend_against_the_real_polkit() {
    assert_eq!(ask("dev.supernsh.biometrics.test.yes"), Ok(true));
    assert_eq!(ask("dev.supernsh.biometrics.test.no"), Ok(false));
    assert_eq!(
        ask("dev.supernsh.biometrics.test.auth"),
        Err(ErrorKind::NotAvailable)
    );
    assert_eq!(
        ask("dev.supernsh.biometrics.test.unregistered"),
        Err(ErrorKind::NotAvailable)
    );
}
