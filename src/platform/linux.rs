use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use async_io::Timer;
use futures_lite::{StreamExt, future};
use zbus::{Connection, OwnedObjectPath};
use zbus_polkit::policykit1::{AuthorityProxy, CheckAuthorizationFlags, Subject};

use super::{
    codes,
    prompt::{POLL, PROMPT_LIMIT, Prompts, Ticket, off_engine},
};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend {
    prompts: Prompts,
}

const CALL_LIMIT: Duration = Duration::from_secs(10);
const SCAN_LIMIT: Duration = Duration::from_secs(60);

#[zbus::proxy(
    interface = "net.reactivated.Fprint.Manager",
    default_service = "net.reactivated.Fprint",
    default_path = "/net/reactivated/Fprint/Manager"
)]
trait FprintManager {
    fn get_default_device(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "net.reactivated.Fprint.Device",
    default_service = "net.reactivated.Fprint"
)]
trait FprintDevice {
    fn claim(&self, username: &str) -> zbus::Result<()>;
    fn release(&self) -> zbus::Result<()>;
    fn list_enrolled_fingers(&self, username: &str) -> zbus::Result<Vec<String>>;
    fn verify_start(&self, finger_name: &str) -> zbus::Result<()>;
    fn verify_stop(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn verify_status(&self, result: &str, done: bool) -> zbus::Result<()>;
}

async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    future::or(async { Some(work.await) }, async {
        Timer::after(limit).await;
        None
    })
    .await
}

async fn system_bus() -> zbus::Result<Connection> {
    zbus::connection::Builder::system()
        .method_timeout(CALL_LIMIT)
        .build()
        .await
}

fn fprintd_error(error: zbus::Error) -> BiometricsError {
    match error {
        zbus::Error::MethodError(name, _, _) => codes::fprintd_error(&name),
        _ => BiometricsError::new(ErrorKind::NotAvailable),
    }
}

async fn reader(connection: &Connection) -> Result<FprintDeviceProxy<'_>, BiometricsError> {
    let manager = FprintManagerProxy::new(connection)
        .await
        .map_err(fprintd_error)?;
    let path = manager.get_default_device().await.map_err(fprintd_error)?;
    FprintDeviceProxy::builder(connection)
        .path(path)
        .build()
        .await
        .map_err(fprintd_error)
}

fn fingerprint_enrolled() -> bool {
    zbus::block_on(async {
        let Ok(connection) = system_bus().await else {
            return false;
        };
        let Ok(device) = reader(&connection).await else {
            return false;
        };
        // why: an empty name asks fprintd for the calling user.
        device
            .list_enrolled_fingers("")
            .await
            .is_ok_and(|fingers| !fingers.is_empty())
    })
}

fn device_supported() -> bool {
    let polkit = zbus::block_on(async {
        let Ok(connection) = system_bus().await else {
            return false;
        };
        let Ok(authority) = AuthorityProxy::new(&connection).await else {
            return false;
        };
        authority.backend_name().await.is_ok()
    });
    polkit || fingerprint_enrolled()
}

fn interrupted(ticket: &Ticket, deadline: Instant) -> Option<BiometricsError> {
    if ticket.is_cancelled() {
        Some(BiometricsError::new(ErrorKind::Cancelled))
    } else if Instant::now() >= deadline {
        Some(BiometricsError::new(ErrorKind::Timeout))
    } else {
        None
    }
}

async fn scan(ticket: &Ticket, device: &FprintDeviceProxy<'_>) -> Result<bool, BiometricsError> {
    let fingers = device
        .list_enrolled_fingers("")
        .await
        .map_err(fprintd_error)?;
    if fingers.is_empty() {
        return Err(BiometricsError::new(ErrorKind::NotEnrolled));
    }
    let mut statuses = device
        .receive_verify_status()
        .await
        .map_err(fprintd_error)?;
    device.verify_start("any").await.map_err(fprintd_error)?;
    let deadline = Instant::now() + SCAN_LIMIT;
    let answer = loop {
        if let Some(error) = interrupted(ticket, deadline) {
            break Err(error);
        }
        match within(POLL, statuses.next()).await {
            Some(Some(signal)) => {
                let Ok(args) = signal.args() else {
                    break Err(BiometricsError::new(ErrorKind::Backend));
                };
                if let Some(answer) = codes::fprintd_status(args.result, args.done) {
                    break answer;
                }
            }
            Some(None) => break Err(BiometricsError::new(ErrorKind::Backend)),
            None => {}
        }
    };
    let _ = device.verify_stop().await;
    answer
}

async fn fingerprint(ticket: &Ticket) -> Result<bool, BiometricsError> {
    let connection = system_bus()
        .await
        .map_err(|_| BiometricsError::new(ErrorKind::NotAvailable))?;
    let device = reader(&connection).await?;
    device.claim("").await.map_err(fprintd_error)?;
    let answer = scan(ticket, &device).await;
    let _ = device.release().await;
    answer
}

fn polkit_error(error: zbus::Error) -> Result<bool, BiometricsError> {
    match error {
        zbus::Error::MethodError(name, _, _) => codes::polkit_error(&name),
        _ => Err(BiometricsError::new(ErrorKind::NotAvailable)),
    }
}

async fn polkit(ticket: &Ticket, action: &str) -> Result<bool, BiometricsError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unavailable = |_| BiometricsError::new(ErrorKind::NotAvailable);
    let connection = Connection::system().await.map_err(unavailable)?;
    let authority = AuthorityProxy::new(&connection)
        .await
        .map_err(unavailable)?;
    let subject = Subject::new_for_pid(std::process::id(), None, None)
        .map_err(|_| BiometricsError::new(ErrorKind::Backend))?;
    let id = format!(
        "nsh-biometrics-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let details = HashMap::new();
    let deadline = Instant::now() + PROMPT_LIMIT;
    let check = async {
        Some(
            authority
                .check_authorization(
                    &subject,
                    action,
                    &details,
                    CheckAuthorizationFlags::ALLOW_USER_INTERACTION,
                    &id,
                )
                .await,
        )
    };
    let give_up = async {
        while interrupted(ticket, deadline).is_none() {
            Timer::after(POLL).await;
        }
        None
    };
    match future::or(check, give_up).await {
        Some(Ok(result)) => codes::polkit_result(
            result.is_authorized,
            result.is_challenge,
            result.details.contains_key("polkit.dismissed"),
        ),
        Some(Err(error)) => polkit_error(error),
        None => {
            let _ = within(CALL_LIMIT, authority.cancel_check_authorization(&id)).await;
            Err(interrupted(ticket, deadline).unwrap_or(BiometricsError::new(ErrorKind::Cancelled)))
        }
    }
}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(off_engine(device_supported))
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(off_engine(fingerprint_enrolled))
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(async {
            let enrolled = off_engine(fingerprint_enrolled).await?;
            let types = if enrolled {
                vec![BiometricType::Fingerprint]
            } else {
                Vec::new()
            };
            Ok::<_, BiometricsError>(types)
        })
    }

    fn start_prompt(
        &self,
        _reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError> {
        if options.biometric_only {
            return self
                .prompts
                .start(done, |ticket| zbus::block_on(fingerprint(ticket)));
        }
        let action = options
            .polkit_action_id
            .as_deref()
            .map(str::trim)
            .filter(|action| !action.is_empty())
            .ok_or(BiometricsError::new(ErrorKind::InvalidArgument))?
            .to_owned();
        self.prompts
            .start(done, move |ticket| zbus::block_on(polkit(ticket, &action)))
    }

    fn cancel_prompt(&self) {
        self.prompts.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_never_answers_is_given_up() {
        let never = within(Duration::from_millis(20), future::pending::<()>());
        assert_eq!(zbus::block_on(never), None);
        assert_eq!(zbus::block_on(within(CALL_LIMIT, async { 1 })), Some(1));
    }
}
