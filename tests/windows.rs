#![cfg(target_os = "windows")]

use std::time::Duration;

use nsh_biometrics::{AuthOptions, ErrorKind, LocalAuth};

#[test]
fn a_runner_without_windows_hello_is_never_asked_for_a_password() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    let auth = LocalAuth::new();
    runtime.block_on(async {
        assert_eq!(auth.is_device_supported().await, Ok(false));
        assert_eq!(auth.can_check_biometrics().await, Ok(false));
        assert_eq!(auth.available_biometrics().await, Ok(Vec::new()));
        for biometric_only in [true, false] {
            let mut options = AuthOptions::default();
            options.biometric_only = biometric_only;
            options.timeout = Some(Duration::from_secs(10));
            let answer = auth.authenticate("Unlock", &options).await;
            let kind = answer.map_err(|e| e.kind());
            assert!(
                matches!(kind, Err(ErrorKind::NotAvailable | ErrorKind::NotEnrolled)),
                "biometric_only={biometric_only} gave {kind:?}"
            );
        }
    });
}
