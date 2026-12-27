#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod codes;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_arch = "wasm32"))]
mod prompt;
#[cfg(any(target_vendor = "apple", target_os = "android", target_os = "linux"))]
mod robius;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
)))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::Arc;

use crate::backend::Backend;

#[cfg(target_os = "android")]
use android::NativeBackend;
#[cfg(target_vendor = "apple")]
use apple::NativeBackend;
#[cfg(target_os = "linux")]
use linux::NativeBackend;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
)))]
use unsupported::NativeBackend;
#[cfg(target_os = "windows")]
use windows::NativeBackend;

pub(crate) fn default_backend() -> Arc<dyn Backend> {
    Arc::<NativeBackend>::default()
}
