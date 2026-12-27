#![cfg(target_os = "linux")]

use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use nsh_biometrics::{AuthOptions, BiometricType, ErrorKind, LocalAuth};
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant, object_server::SignalEmitter};

#[derive(Default)]
struct State {
    fingers: Vec<String>,
    verdict: Option<&'static str>,
    hold_polkit: bool,
    checks: Vec<String>,
    cancelled: Vec<String>,
    stops: usize,
    releases: usize,
}

#[derive(Clone, Default)]
struct Mock(Arc<Mutex<State>>);

impl Mock {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_until(&self, what: &str, done: impl Fn(&State) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&self.state()) {
            assert!(Instant::now() < deadline, "the mock never saw: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum PolkitError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Cancelled(String),
}

struct Authority(Mock);

#[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl Authority {
    #[zbus(property)]
    async fn backend_name(&self) -> String {
        "mock".to_owned()
    }

    async fn check_authorization(
        &self,
        _subject: (String, HashMap<String, OwnedVariant>),
        _action_id: String,
        _details: HashMap<String, String>,
        _flags: u32,
        cancellation_id: String,
    ) -> Result<(bool, bool, HashMap<String, String>), PolkitError> {
        let hold = {
            let mut state = self.0.state();
            state.checks.push(cancellation_id.clone());
            state.hold_polkit
        };
        if !hold {
            return Ok((true, false, HashMap::new()));
        }
        let mock = self.0.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline && !mock.state().cancelled.contains(&cancellation_id) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = sender.send(());
        });
        let _ = receiver.await;
        Err(PolkitError::Cancelled("cancelled by the caller".to_owned()))
    }

    async fn cancel_check_authorization(&self, cancellation_id: String) {
        self.0.state().cancelled.push(cancellation_id);
    }
}

struct Manager;

#[zbus::interface(name = "net.reactivated.Fprint.Manager")]
impl Manager {
    async fn get_default_device(&self) -> OwnedObjectPath {
        ObjectPath::from_static_str_unchecked("/net/reactivated/Fprint/Device/0").into()
    }
}

struct Device(Mock);

#[zbus::interface(name = "net.reactivated.Fprint.Device")]
impl Device {
    async fn claim(&self, _username: String) {}

    async fn release(&self) {
        self.0.state().releases += 1;
    }

    async fn list_enrolled_fingers(&self, _username: String) -> Vec<String> {
        self.0.state().fingers.clone()
    }

    async fn verify_start(
        &self,
        _finger_name: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let verdict = self.0.state().verdict;
        let Some(verdict) = verdict else { return };
        let emitter = emitter.to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = zbus::block_on(Device::verify_status(&emitter, verdict, true));
        });
    }

    async fn verify_stop(&self) {
        self.0.state().stops += 1;
    }

    #[zbus(signal)]
    async fn verify_status(
        emitter: &SignalEmitter<'_>,
        result: &str,
        done: bool,
    ) -> zbus::Result<()>;
}

struct Bus(Child);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus() -> (Bus, String) {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("dbus-daemon is installed");
    let mut address = String::new();
    BufReader::new(child.stdout.take().expect("stdout is piped"))
        .read_line(&mut address)
        .expect("dbus-daemon prints its address");
    (Bus(child), address.trim().to_owned())
}

fn options(biometric_only: bool, action: Option<&str>, timeout: u64) -> AuthOptions {
    let mut options = AuthOptions::default();
    options.biometric_only = biometric_only;
    options.polkit_action_id = action.map(str::to_owned);
    options.timeout = Some(Duration::from_secs(timeout));
    options
}

#[test]
fn the_linux_backend_against_a_mock_system_bus() {
    let (_bus, address) = private_bus();
    // SAFETY: nothing else in this test program reads or writes the environment yet.
    unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", &address) };
    let mock = Mock::default();
    let _service = zbus::block_on(async {
        let connection = zbus::connection::Builder::address(address.as_str())
            .serve_at(
                "/org/freedesktop/PolicyKit1/Authority",
                Authority(mock.clone()),
            )
            .serve_at("/net/reactivated/Fprint/Manager", Manager)
            .serve_at("/net/reactivated/Fprint/Device/0", Device(mock.clone()))
            .name("org.freedesktop.PolicyKit1")
            .name("net.reactivated.Fprint")
            .build()
            .await?;
        zbus::Result::Ok(connection)
    })
    .expect("the mock services start");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    let auth = LocalAuth::new();
    let ask = |options: AuthOptions| runtime.block_on(auth.authenticate("Unlock", &options));
    let action = Some("dev.supernsh.biometrics.test.yes");

    mock.state().fingers = vec!["right-index-finger".to_owned()];
    runtime.block_on(async {
        assert_eq!(auth.is_device_supported().await, Ok(true));
        assert_eq!(auth.can_check_biometrics().await, Ok(true));
        assert_eq!(
            auth.available_biometrics().await,
            Ok(vec![BiometricType::Fingerprint])
        );
    });

    mock.state().verdict = Some("verify-no-match");
    assert_eq!(
        ask(options(true, action, 10)),
        Ok(false),
        "biometric_only must not be passed by polkit without a finger"
    );
    assert!(
        mock.state().checks.is_empty(),
        "biometric_only asked polkit"
    );

    mock.state().verdict = Some("verify-match");
    assert_eq!(ask(options(true, action, 10)), Ok(true));
    assert_eq!(ask(options(true, None, 10)), Ok(true));

    mock.state().verdict = None;
    let before = {
        let state = mock.state();
        (state.stops, state.releases)
    };
    assert_eq!(
        ask(options(true, None, 1)).map_err(|e| e.kind()),
        Err(ErrorKind::Timeout)
    );
    mock.wait_until("VerifyStop and Release after a timeout", |state| {
        state.stops > before.0 && state.releases > before.1
    });

    mock.state().fingers = Vec::new();
    assert_eq!(
        ask(options(true, None, 10)).map_err(|e| e.kind()),
        Err(ErrorKind::NotEnrolled)
    );

    mock.state().hold_polkit = true;
    assert_eq!(
        ask(options(false, action, 1)).map_err(|e| e.kind()),
        Err(ErrorKind::Timeout)
    );
    mock.wait_until("CancelCheckAuthorization after a timeout", |state| {
        state.cancelled.len() == 1
    });
    let (cancelled, first_check) = {
        let state = mock.state();
        (state.cancelled.clone(), state.checks[..1].to_vec())
    };
    assert_eq!(cancelled, first_check);

    runtime.block_on(async {
        let pending = options(false, action, 30);
        let (answer, stopped) = tokio::join!(auth.authenticate("Unlock", &pending), async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            auth.stop_authentication().await
        });
        assert_eq!(stopped, Ok(true));
        assert_eq!(answer.map_err(|e| e.kind()), Err(ErrorKind::Cancelled));
    });
    mock.wait_until("CancelCheckAuthorization after a stop", |state| {
        state.cancelled.len() == 2
    });

    mock.state().hold_polkit = false;
    assert_eq!(ask(options(false, action, 10)), Ok(true));
    assert_eq!(
        ask(options(false, None, 10)).map_err(|e| e.kind()),
        Err(ErrorKind::InvalidArgument)
    );
}
