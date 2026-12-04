use nsh_base::theme;
use nsh_biometrics::{AvailabilityState, LocalAuth, use_biometric_availability_for};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

#[native_module("rust-app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    window().id("main").content(|| screen(LocalAuth::new()))
}

pub fn screen(auth: LocalAuth) -> impl IntoElement {
    let availability = use_biometric_availability_for(auth);
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_6()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(text("nsh-biometrics"))
        .child(text(move || match availability.state() {
            AvailabilityState::Checking => "checking".to_owned(),
            AvailabilityState::Ready(report) => format!(
                "supported={} enrolled={} kinds={:?}",
                report.device_supported, report.can_check_biometrics, report.biometrics
            ),
            AvailabilityState::Failed(error) => format!("failed {}", error.code()),
        }))
        .child(
            view()
                .test_id("refresh")
                .role(AccessibilityRole::Button)
                .label("Refresh")
                .on_press(move || availability.refresh())
                .child(text("Refresh")),
        )
}
