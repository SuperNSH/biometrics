
use nsh_biometrics::{AuthOptions, BiometricsError, LocalAuth};

pub async fn unlock() -> Result<bool, BiometricsError> {
    let mut options = AuthOptions::default();
    options.polkit_action_id = Some("com.example.notes.unlock".to_owned());
    LocalAuth::new()
        .authenticate("Unlock your notes", &options)
        .await
}
