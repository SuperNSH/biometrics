use std::{cell::Cell, rc::Rc};

use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;

use crate::{auth::LocalAuth, error::BiometricsError, options::BiometricType};

#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Availability {
    pub device_supported: bool,
    pub can_check_biometrics: bool,
    pub biometrics: Vec<BiometricType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvailabilityState {
    Checking,
    Ready(Availability),
    Failed(BiometricsError),
}

#[derive(Clone, Copy)]
pub struct BiometricAvailability {
    state: Signal<AvailabilityState>,
    refresh: Stored<Rc<dyn Fn()>>,
}

impl BiometricAvailability {
    pub fn state(&self) -> AvailabilityState {
        self.state.get()
    }

    pub fn refresh(&self) {
        let check = self.refresh.get();
        check();
    }
}

pub fn use_biometric_availability() -> BiometricAvailability {
    use_biometric_availability_for(LocalAuth::new())
}

pub fn use_biometric_availability_for(auth: LocalAuth) -> BiometricAvailability {
    let owner = Owner::current();
    let state = signal(AvailabilityState::Checking);
    let inflight = stored(None::<Spawned<()>>);
    let gone = Rc::new(Cell::new(false));
    let check: Rc<dyn Fn()> = {
        let gone = Rc::clone(&gone);
        Rc::new(move || {
            if gone.get() {
                return;
            }
            let auth = auth.clone();
            let task = owner.run(|| {
                spawn(async move {
                    let answer = match read(&auth).await {
                        Ok(availability) => AvailabilityState::Ready(availability),
                        Err(error) => AvailabilityState::Failed(error),
                    };
                    state.set(answer);
                })
            });
            drop(inflight.replace(Some(task)));
        })
    };
    let on_foreground = check.clone();
    effect(move || {
        if lifecycle() == Lifecycle::Active {
            on_foreground();
        }
    });
    cleanup({
        let gone = Rc::clone(&gone);
        move || {
            gone.set(true);
            drop(inflight.replace(None));
        }
    });
    BiometricAvailability {
        state,
        refresh: stored(check),
    }
}

async fn read(auth: &LocalAuth) -> Result<Availability, BiometricsError> {
    Ok(Availability {
        device_supported: auth.is_device_supported().await?,
        can_check_biometrics: auth.can_check_biometrics().await?,
        biometrics: auth.available_biometrics().await?,
    })
}
