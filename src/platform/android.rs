use std::panic::catch_unwind;

use jni::{
    Env, JavaVM, jni_sig, jni_str,
    objects::{JObject, JValue},
    sys::jint,
};

use super::robius::{off_engine, start_prompt};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend;

const BIOMETRIC_STRONG: jint = 0x000F;
const BIOMETRIC_WEAK: jint = 0x00FF;
const BIOMETRIC_SUCCESS: jint = 0;
const SDK_WITH_AUTHENTICATORS: jint = 30;

impl From<jni::errors::Error> for BiometricsError {
    fn from(_: jni::errors::Error) -> Self {
        BiometricsError::new(ErrorKind::Backend)
    }
}

fn attached<R>(
    work: impl FnOnce(&mut Env<'_>) -> Result<R, BiometricsError>,
) -> Result<R, BiometricsError> {
    let vm = handles()?.vm().cast::<jni::sys::JavaVM>();
    // SAFETY: NSH stores the process's own VM in ndk_context, and it lives as long as the process.
    unsafe { JavaVM::from_raw(vm) }.attach_current_thread(work)
}

fn handles() -> Result<ndk_context::AndroidContext, BiometricsError> {
    catch_unwind(ndk_context::android_context).map_err(|_| BiometricsError::new(ErrorKind::Backend))
}

fn application<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, BiometricsError> {
    let raw: jni::sys::jobject = handles()?.context().cast();
    // SAFETY: NSH stores a global reference to the application context, which is never deleted.
    let borrowed = unsafe { env.as_cast_raw::<JObject>(&raw) }?;
    Ok(env.new_local_ref(&*borrowed)?)
}

async fn query<R: Send + 'static>(
    work: impl FnOnce(&mut Env<'_>) -> Result<R, BiometricsError> + Send + 'static,
) -> Result<R, BiometricsError> {
    off_engine(move || attached(work))
        .await
        .and_then(|answer| answer)
}

fn system_service<'local>(
    env: &mut Env<'local>,
    context: &JObject<'_>,
    name: &str,
) -> Result<JObject<'local>, BiometricsError> {
    let name: JObject<'_> = env.new_string(name)?.into();
    Ok(env
        .call_method(
            context,
            jni_str!("getSystemService"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
            &[JValue::Object(&name)],
        )?
        .l()?)
}

fn sdk_int(env: &mut Env<'_>) -> Result<jint, BiometricsError> {
    Ok(env
        .get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()?)
}

fn status(
    env: &mut Env<'_>,
    manager: &JObject<'_>,
    authenticators: jint,
) -> Result<jint, BiometricsError> {
    if sdk_int(env)? >= SDK_WITH_AUTHENTICATORS {
        Ok(env
            .call_method(
                manager,
                jni_str!("canAuthenticate"),
                jni_sig!("(I)I"),
                &[JValue::Int(authenticators)],
            )?
            .i()?)
    } else {
        Ok(env
            .call_method(manager, jni_str!("canAuthenticate"), jni_sig!("()I"), &[])?
            .i()?)
    }
}

fn enrolled(env: &mut Env<'_>, context: &JObject<'_>) -> Result<bool, BiometricsError> {
    let manager = system_service(env, context, "biometric")?;
    Ok(status(env, &manager, BIOMETRIC_WEAK)? == BIOMETRIC_SUCCESS)
}

fn device_secure(env: &mut Env<'_>) -> Result<bool, BiometricsError> {
    let context = application(env)?;
    let keyguard = system_service(env, &context, "keyguard")?;
    Ok(env
        .call_method(&keyguard, jni_str!("isDeviceSecure"), jni_sig!("()Z"), &[])?
        .z()?)
}

fn can_check(env: &mut Env<'_>) -> Result<bool, BiometricsError> {
    let context = application(env)?;
    enrolled(env, &context)
}

fn biometric_types(env: &mut Env<'_>) -> Result<Vec<BiometricType>, BiometricsError> {
    let context = application(env)?;
    let manager = system_service(env, &context, "biometric")?;
    let mut types = Vec::new();
    if !enrolled(env, &context)? {
        return Ok(types);
    }
    if status(env, &manager, BIOMETRIC_STRONG)? == BIOMETRIC_SUCCESS {
        types.push(BiometricType::Strong);
    } else {
        types.push(BiometricType::Weak);
    }
    let package_manager = env
        .call_method(
            &context,
            jni_str!("getPackageManager"),
            jni_sig!("()Landroid/content/pm/PackageManager;"),
            &[],
        )?
        .l()?;
    let features = [
        ("android.hardware.fingerprint", BiometricType::Fingerprint),
        ("android.hardware.biometrics.face", BiometricType::Face),
        ("android.hardware.biometrics.iris", BiometricType::Iris),
    ];
    for (feature, kind) in features {
        let name: JObject<'_> = env.new_string(feature)?.into();
        let present = env
            .call_method(
                &package_manager,
                jni_str!("hasSystemFeature"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&name)],
            )?
            .z()?;
        if present {
            types.push(kind);
        }
    }
    Ok(types)
}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(query(device_secure))
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(query(can_check))
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(query(biometric_types))
    }

    fn start_prompt(
        &self,
        reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError> {
        start_prompt(reason, options, !options.biometric_only, done)
    }

    fn cancel_prompt(&self) {}
}
