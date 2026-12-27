use std::{panic::catch_unwind, thread, time::Instant};

use futures_lite::future;
use jni::{
    Env, JavaVM, jni_sig, jni_str,
    objects::{JClass, JObject, JValue},
    strings::JNIStr,
    sys::jint,
};
use nsh::activity::{self, ActivityError};

use super::{
    codes,
    prompt::{Attempt, POLL, PROMPT_LIMIT, Prompts, Ticket, off_engine, sticky},
};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricStrength, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend {
    prompts: Prompts,
}

static DEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classes.dex"));

const STRONG: jint = 0x000F;
const WEAK: jint = 0x00FF;
const DEVICE_CREDENTIAL: jint = 0x8000;
const NEW_TASK: jint = 0x1000_0000;
const FOREGROUND: jint = 100;
const NEGATIVE_BUTTON: i32 = -2;

type Answer = Result<bool, BiometricsError>;

struct Failure(BiometricsError);

impl From<jni::errors::Error> for Failure {
    fn from(error: jni::errors::Error) -> Self {
        log::warn!("nsh-biometrics: {error}");
        Self(BiometricsError::new(ErrorKind::Backend))
    }
}

impl From<BiometricsError> for Failure {
    fn from(error: BiometricsError) -> Self {
        Self(error)
    }
}

impl From<ErrorKind> for Failure {
    fn from(kind: ErrorKind) -> Self {
        Self(BiometricsError::new(kind))
    }
}

fn handles() -> Result<ndk_context::AndroidContext, BiometricsError> {
    catch_unwind(ndk_context::android_context).map_err(|_| BiometricsError::new(ErrorKind::Backend))
}

fn attached<R>(
    work: impl FnOnce(&mut Env<'_>) -> Result<R, Failure>,
) -> Result<R, BiometricsError> {
    let vm = handles()?.vm().cast::<jni::sys::JavaVM>();
    // SAFETY: NSH stores the process's own VM in ndk_context, and it lives as long as the process.
    unsafe { JavaVM::from_raw(vm) }
        .attach_current_thread(work)
        .map_err(|failure: Failure| failure.0)
}

fn application<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Failure> {
    let raw: jni::sys::jobject = handles()?.context().cast();
    // SAFETY: NSH stores a global reference to the application context, which is never deleted.
    let borrowed = unsafe { env.as_cast_raw::<JObject>(&raw) }?;
    Ok(env.new_local_ref(&*borrowed)?)
}

fn text<'local>(env: &mut Env<'local>, value: &str) -> Result<JObject<'local>, Failure> {
    Ok(env.new_string(value)?.into())
}

fn system_service<'local>(
    env: &mut Env<'local>,
    context: &JObject<'_>,
    name: &str,
) -> Result<JObject<'local>, Failure> {
    let name = text(env, name)?;
    Ok(env
        .call_method(
            context,
            jni_str!("getSystemService"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
            &[JValue::Object(&name)],
        )?
        .l()?)
}

fn answers_yes(env: &mut Env<'_>, target: &JObject<'_>, method: &JNIStr) -> Result<bool, Failure> {
    Ok(env.call_method(target, method, jni_sig!("()Z"), &[])?.z()?)
}

fn sdk_int(env: &mut Env<'_>) -> Result<jint, Failure> {
    Ok(env
        .get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()?)
}

fn device_secure(env: &mut Env<'_>, context: &JObject<'_>) -> Result<bool, Failure> {
    let keyguard = system_service(env, context, "keyguard")?;
    answers_yes(env, &keyguard, jni_str!("isDeviceSecure"))
}

fn can_authenticate(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    authenticators: jint,
) -> Result<jint, Failure> {
    let manager = system_service(env, context, "biometric")?;
    if manager.is_null() {
        return Ok(12);
    }
    let answer = if sdk_int(env)? >= 30 {
        env.call_method(
            &manager,
            jni_str!("canAuthenticate"),
            jni_sig!("(I)I"),
            &[JValue::Int(authenticators)],
        )?
    } else {
        env.call_method(&manager, jni_str!("canAuthenticate"), jni_sig!("()I"), &[])?
    };
    Ok(answer.i()?)
}

struct Fingerprints {
    hardware: bool,
    enrolled: bool,
}

fn fingerprints(env: &mut Env<'_>, context: &JObject<'_>) -> Result<Fingerprints, Failure> {
    let manager = system_service(env, context, "fingerprint")?;
    if manager.is_null() {
        return Ok(Fingerprints {
            hardware: false,
            enrolled: false,
        });
    }
    let hardware = answers_yes(env, &manager, jni_str!("isHardwareDetected"))?;
    let enrolled = hardware && answers_yes(env, &manager, jni_str!("hasEnrolledFingerprints"))?;
    Ok(Fingerprints { hardware, enrolled })
}

fn enrolled(env: &mut Env<'_>, context: &JObject<'_>) -> Result<bool, Failure> {
    if sdk_int(env)? >= 29 {
        Ok(can_authenticate(env, context, WEAK)? == 0)
    } else {
        Ok(fingerprints(env, context)?.enrolled)
    }
}

fn has_feature(env: &mut Env<'_>, context: &JObject<'_>, feature: &str) -> Result<bool, Failure> {
    let manager = env
        .call_method(
            context,
            jni_str!("getPackageManager"),
            jni_sig!("()Landroid/content/pm/PackageManager;"),
            &[],
        )?
        .l()?;
    let name = text(env, feature)?;
    Ok(env
        .call_method(
            &manager,
            jni_str!("hasSystemFeature"),
            jni_sig!("(Ljava/lang/String;)Z"),
            &[JValue::Object(&name)],
        )?
        .z()?)
}

fn biometric_types() -> Result<Vec<BiometricType>, BiometricsError> {
    attached(|env| {
        let context = application(env)?;
        if !enrolled(env, &context)? {
            return Ok(Vec::new());
        }
        // why: below Android 11 the system cannot say which class the enrolled sensor is.
        let strong = sdk_int(env)? >= 30 && can_authenticate(env, &context, STRONG)? == 0;
        let mut types = vec![if strong {
            BiometricType::Strong
        } else {
            BiometricType::Weak
        }];
        let features = [
            ("android.hardware.fingerprint", BiometricType::Fingerprint),
            ("android.hardware.biometrics.face", BiometricType::Face),
            ("android.hardware.biometrics.iris", BiometricType::Iris),
        ];
        for (feature, kind) in features {
            if has_feature(env, &context, feature)? {
                types.push(kind);
            }
        }
        Ok(types)
    })
}

#[derive(Clone)]
struct Request {
    reason: String,
    title: Option<String>,
    subtitle: Option<String>,
    negative_button: Option<String>,
    cancel_title: Option<String>,
    biometric_only: bool,
    authenticators: jint,
    confirmation: bool,
}

#[derive(Clone, Copy)]
enum Route {
    Prompt,
    Fingerprint,
    Credential,
}

fn route(env: &mut Env<'_>, request: &Request) -> Result<(Route, jint), Failure> {
    let context = application(env)?;
    let sdk = sdk_int(env)?;
    if !request.biometric_only && !device_secure(env, &context)? {
        return Err(ErrorKind::PasscodeNotSet.into());
    }
    if sdk >= 29 {
        if request.biometric_only {
            codes::android_can_authenticate(can_authenticate(
                env,
                &context,
                request.authenticators,
            )?)?;
        }
        return Ok((Route::Prompt, sdk));
    }
    let sensor = fingerprints(env, &context)?;
    let route = if request.biometric_only {
        if !sensor.hardware {
            return Err(ErrorKind::NotAvailable.into());
        }
        if !sensor.enrolled {
            return Err(ErrorKind::NotEnrolled.into());
        }
        if sdk == 28 {
            Route::Prompt
        } else {
            Route::Fingerprint
        }
    } else if sdk == 28 && sensor.enrolled {
        Route::Prompt
    } else {
        Route::Credential
    };
    Ok((route, sdk))
}

fn class<'local>(env: &mut Env<'local>, name: &str) -> Result<JClass<'local>, Failure> {
    let bytes = env.byte_array_from_slice(DEX)?;
    let buffer = env
        .call_static_method(
            jni_str!("java/nio/ByteBuffer"),
            jni_str!("wrap"),
            jni_sig!("([B)Ljava/nio/ByteBuffer;"),
            &[JValue::Object(&bytes)],
        )?
        .l()?;
    // why: with no parent, Android 8 cannot resolve a framework superclass for a loader of this kind.
    let parent = env
        .call_static_method(
            jni_str!("java/lang/ClassLoader"),
            jni_str!("getSystemClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let loader = env.new_object(
        jni_str!("dalvik/system/InMemoryDexClassLoader"),
        jni_sig!("(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V"),
        &[JValue::Object(&buffer), JValue::Object(&parent)],
    )?;
    let name = text(env, name)?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    Ok(env.cast_local::<JClass>(class)?)
}

struct Waiter<'local> {
    queue: JObject<'local>,
    callback: JObject<'local>,
    signal: JObject<'local>,
}

fn waiter<'local>(
    env: &mut Env<'local>,
    class: &JClass<'local>,
) -> Result<Waiter<'local>, Failure> {
    let queue = env.new_object(
        jni_str!("java/util/concurrent/LinkedBlockingQueue"),
        jni_sig!("()V"),
        &[],
    )?;
    let callback = env.new_object(
        class,
        jni_sig!("(Ljava/util/concurrent/LinkedBlockingQueue;)V"),
        &[JValue::Object(&queue)],
    )?;
    let signal = env.new_object(
        jni_str!("android/os/CancellationSignal"),
        jni_sig!("()V"),
        &[],
    )?;
    Ok(Waiter {
        queue,
        callback,
        signal,
    })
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

impl Waiter<'_> {
    fn wait(&self, env: &mut Env<'_>, ticket: &Ticket, deadline: Instant) -> Result<i32, Failure> {
        loop {
            let code = env.with_local_frame(8, |env| {
                let unit = env
                    .get_static_field(
                        jni_str!("java/util/concurrent/TimeUnit"),
                        jni_str!("MILLISECONDS"),
                        jni_sig!("Ljava/util/concurrent/TimeUnit;"),
                    )?
                    .l()?;
                let value = env
                    .call_method(
                        &self.queue,
                        jni_str!("poll"),
                        jni_sig!("(JLjava/util/concurrent/TimeUnit;)Ljava/lang/Object;"),
                        &[JValue::Long(POLL.as_millis() as i64), JValue::Object(&unit)],
                    )?
                    .l()?;
                if value.is_null() {
                    return Ok::<_, Failure>(None);
                }
                let code = env
                    .call_method(&value, jni_str!("intValue"), jni_sig!("()I"), &[])?
                    .i()?;
                Ok(Some(code))
            })?;
            if let Some(code) = code {
                return Ok(code);
            }
            if let Some(error) = interrupted(ticket, deadline) {
                env.call_method(&self.signal, jni_str!("cancel"), jni_sig!("()V"), &[])?;
                return Err(error.into());
            }
        }
    }
}

fn biometric_prompt(
    env: &mut Env<'_>,
    ticket: &Ticket,
    request: &Request,
    sdk: jint,
    deadline: Instant,
) -> Result<i32, Failure> {
    let context = application(env)?;
    let callback_class = class(env, "dev.supernsh.biometrics.PromptCallback")?;
    let waiter = waiter(env, &callback_class)?;
    let builder = env.new_object(
        jni_str!("android/hardware/biometrics/BiometricPrompt$Builder"),
        jni_sig!("(Landroid/content/Context;)V"),
        &[JValue::Object(&context)],
    )?;
    let executor = env
        .call_method(
            &context,
            jni_str!("getMainExecutor"),
            jni_sig!("()Ljava/util/concurrent/Executor;"),
            &[],
        )?
        .l()?;
    let title = text(env, request.title.as_deref().unwrap_or(&request.reason))?;
    env.call_method(
        &builder,
        jni_str!("setTitle"),
        jni_sig!("(Ljava/lang/CharSequence;)Landroid/hardware/biometrics/BiometricPrompt$Builder;"),
        &[JValue::Object(&title)],
    )?;
    if let Some(subtitle) = request.subtitle.as_deref() {
        let subtitle = text(env, subtitle)?;
        env.call_method(
            &builder,
            jni_str!("setSubtitle"),
            jni_sig!(
                "(Ljava/lang/CharSequence;)Landroid/hardware/biometrics/BiometricPrompt$Builder;"
            ),
            &[JValue::Object(&subtitle)],
        )?;
    }
    if request.title.is_some() {
        let reason = text(env, &request.reason)?;
        env.call_method(
            &builder,
            jni_str!("setDescription"),
            jni_sig!(
                "(Ljava/lang/CharSequence;)Landroid/hardware/biometrics/BiometricPrompt$Builder;"
            ),
            &[JValue::Object(&reason)],
        )?;
    }
    if sdk >= 30 {
        env.call_method(
            &builder,
            jni_str!("setAllowedAuthenticators"),
            jni_sig!("(I)Landroid/hardware/biometrics/BiometricPrompt$Builder;"),
            &[JValue::Int(request.authenticators)],
        )?;
    } else if sdk == 29 && !request.biometric_only {
        env.call_method(
            &builder,
            jni_str!("setDeviceCredentialAllowed"),
            jni_sig!("(Z)Landroid/hardware/biometrics/BiometricPrompt$Builder;"),
            &[JValue::Bool(true)],
        )?;
    }
    if request.biometric_only || sdk == 28 {
        let chosen = request.negative_button.as_deref();
        let label = if request.biometric_only {
            chosen
                .or(request.cancel_title.as_deref())
                .unwrap_or("Cancel")
        } else {
            chosen.unwrap_or("Use screen lock")
        };
        let label = text(env, label)?;
        env.call_method(
            &builder,
            jni_str!("setNegativeButton"),
            jni_sig!("(Ljava/lang/CharSequence;Ljava/util/concurrent/Executor;Landroid/content/DialogInterface$OnClickListener;)Landroid/hardware/biometrics/BiometricPrompt$Builder;"),
            &[
                JValue::Object(&label),
                JValue::Object(&executor),
                JValue::Object(&waiter.callback),
            ],
        )?;
    }
    if sdk >= 29 {
        env.call_method(
            &builder,
            jni_str!("setConfirmationRequired"),
            jni_sig!("(Z)Landroid/hardware/biometrics/BiometricPrompt$Builder;"),
            &[JValue::Bool(request.confirmation)],
        )?;
    }
    let prompt = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/hardware/biometrics/BiometricPrompt;"),
            &[],
        )?
        .l()?;
    env.call_method(
        &prompt,
        jni_str!("authenticate"),
        jni_sig!("(Landroid/os/CancellationSignal;Ljava/util/concurrent/Executor;Landroid/hardware/biometrics/BiometricPrompt$AuthenticationCallback;)V"),
        &[
            JValue::Object(&waiter.signal),
            JValue::Object(&executor),
            JValue::Object(&waiter.callback),
        ],
    )?;
    waiter.wait(env, ticket, deadline)
}

fn fingerprint_sensor(
    env: &mut Env<'_>,
    ticket: &Ticket,
    request: &Request,
    deadline: Instant,
) -> Result<i32, Failure> {
    let context = application(env)?;
    let callback_class = class(env, "dev.supernsh.biometrics.FingerprintCallback")?;
    let waiter = waiter(env, &callback_class)?;
    let reason = text(env, &request.reason)?;
    env.call_static_method(
        &callback_class,
        jni_str!("say"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/CharSequence;)V"),
        &[JValue::Object(&context), JValue::Object(&reason)],
    )?;
    let manager = system_service(env, &context, "fingerprint")?;
    let none = JObject::null();
    env.call_method(
        &manager,
        jni_str!("authenticate"),
        jni_sig!("(Landroid/hardware/fingerprint/FingerprintManager$CryptoObject;Landroid/os/CancellationSignal;ILandroid/hardware/fingerprint/FingerprintManager$AuthenticationCallback;Landroid/os/Handler;)V"),
        &[
            JValue::Object(&none),
            JValue::Object(&waiter.signal),
            JValue::Int(0),
            JValue::Object(&waiter.callback),
            JValue::Object(&none),
        ],
    )?;
    waiter.wait(env, ticket, deadline)
}

type Started =
    std::pin::Pin<Box<dyn Future<Output = Result<activity::ActivityResult, ActivityError>> + Send>>;

fn confirm_credential_screen(request: &Request) -> Result<Option<Started>, BiometricsError> {
    let context: nsh::jni::sys::jobject = handles()?.context().cast();
    let title = request.title.as_deref().unwrap_or(&request.reason);
    let reason = request.reason.as_str();
    nsh::with_env(|env| {
        use nsh::jni::objects::{JObject, JValue};
        // SAFETY: NSH's global reference to the application context, which outlives this call; dropping the wrapper deletes nothing.
        let context = unsafe { JObject::from_raw(context) };
        let name = env.new_string("keyguard")?;
        let keyguard = env
            .call_method(
                &context,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let title = env.new_string(title)?;
        let reason = env.new_string(reason)?;
        let intent = env
            .call_method(
                &keyguard,
                "createConfirmDeviceCredentialIntent",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&title), JValue::Object(&reason)],
            )?
            .l()?;
        if intent.is_null() {
            return Ok(None);
        }
        let started: Started = Box::pin(activity::start_for_result(env, &intent));
        Ok(Some(started))
    })
    .map_err(|_| BiometricsError::new(ErrorKind::Backend))
}

fn credential(ticket: &Ticket, request: &Request, deadline: Instant) -> Answer {
    let Some(mut screen) = confirm_credential_screen(request)? else {
        return Err(BiometricsError::new(ErrorKind::PasscodeNotSet));
    };
    loop {
        if let Some(result) = future::block_on(future::poll_once(&mut screen)) {
            return match result {
                Ok(result) if result.code == activity::RESULT_OK => Ok(true),
                Ok(_) => Err(BiometricsError::new(ErrorKind::Cancelled)),
                Err(ActivityError::NoActivity(_) | ActivityError::NotStarted) => {
                    Err(BiometricsError::new(ErrorKind::NoActivity))
                }
                Err(ActivityError::NotFound) => Err(BiometricsError::new(ErrorKind::NotAvailable)),
                Err(_) => Err(BiometricsError::new(ErrorKind::Backend)),
            };
        }
        // why: Android has no call that closes its confirm-credential screen; the answer is given up instead.
        if let Some(error) = interrupted(ticket, deadline) {
            return Err(error);
        }
        thread::sleep(POLL);
    }
}

fn attempt(ticket: &Ticket, request: &Request, deadline: Instant) -> Attempt {
    let shown = attached(|env| {
        let (route, sdk) = route(env, request)?;
        let code = match route {
            Route::Prompt => Some(biometric_prompt(env, ticket, request, sdk, deadline)?),
            Route::Fingerprint => Some(fingerprint_sensor(env, ticket, request, deadline)?),
            Route::Credential => None,
        };
        Ok(code)
    });
    match shown {
        Err(error) => Attempt::Done(Err(error)),
        Ok(None) => Attempt::Done(credential(ticket, request, deadline)),
        Ok(Some(NEGATIVE_BUTTON)) if !request.biometric_only => {
            Attempt::Done(credential(ticket, request, deadline))
        }
        Ok(Some(NEGATIVE_BUTTON)) => Attempt::Done(Err(BiometricsError::new(ErrorKind::Cancelled))),
        Ok(Some(code)) => match codes::android(code) {
            Err(error) if codes::android_interrupted(code) => Attempt::Interrupted(error),
            answer => Attempt::Done(answer),
        },
    }
}

fn in_front() -> bool {
    attached(|env| {
        let info = env.new_object(
            jni_str!("android/app/ActivityManager$RunningAppProcessInfo"),
            jni_sig!("()V"),
            &[],
        )?;
        env.call_static_method(
            jni_str!("android/app/ActivityManager"),
            jni_str!("getMyMemoryState"),
            jni_sig!("(Landroid/app/ActivityManager$RunningAppProcessInfo;)V"),
            &[JValue::Object(&info)],
        )?;
        let importance = env
            .get_field(&info, jni_str!("importance"), jni_sig!("I"))?
            .i()?;
        Ok(importance == FOREGROUND)
    })
    .unwrap_or(false)
}

fn open_settings(missing: ErrorKind) -> Result<(), BiometricsError> {
    attached(|env| {
        let context = application(env)?;
        let sdk = sdk_int(env)?;
        let action = match missing {
            ErrorKind::NotEnrolled if sdk >= 30 => "android.settings.BIOMETRIC_ENROLL",
            ErrorKind::NotEnrolled if sdk >= 28 => "android.settings.FINGERPRINT_ENROLL",
            _ => "android.settings.SECURITY_SETTINGS",
        };
        let action = text(env, action)?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&action)],
        )?;
        env.call_method(
            &intent,
            jni_str!("addFlags"),
            jni_sig!("(I)Landroid/content/Intent;"),
            &[JValue::Int(NEW_TASK)],
        )?;
        env.call_method(
            &context,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    })
}

async fn query<R: Send + 'static>(
    work: impl FnOnce(&mut Env<'_>) -> Result<R, Failure> + Send + 'static,
) -> Result<R, BiometricsError> {
    off_engine(move || attached(work)).await?
}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(query(|env| {
            let context = application(env)?;
            device_secure(env, &context)
        }))
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(query(|env| {
            let context = application(env)?;
            enrolled(env, &context)
        }))
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(async { off_engine(biometric_types).await? })
    }

    fn start_prompt(
        &self,
        reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError> {
        let class = match options.biometric_strength.unwrap_or_default() {
            BiometricStrength::Strong => STRONG,
            BiometricStrength::Weak => WEAK,
        };
        let request = Request {
            reason: reason.to_owned(),
            title: options.title.clone(),
            subtitle: options.subtitle.clone(),
            negative_button: options.negative_button.clone(),
            cancel_title: options.cancel_title.clone(),
            biometric_only: options.biometric_only,
            authenticators: if options.biometric_only {
                class
            } else {
                class | DEVICE_CREDENTIAL
            },
            confirmation: options.sensitive_transaction,
        };
        let resume = options.sticky_auth;
        let settings = options.use_error_dialogs;
        self.prompts.start(done, move |ticket| {
            let deadline = Instant::now() + PROMPT_LIMIT;
            let answer = sticky(ticket, resume, in_front, || {
                attempt(ticket, &request, deadline)
            });
            if let Err(error) = &answer
                && settings
                && matches!(
                    error.kind(),
                    ErrorKind::NotEnrolled | ErrorKind::PasscodeNotSet
                )
            {
                let _ = open_settings(error.kind());
            }
            answer
        })
    }

    fn cancel_prompt(&self) {
        self.prompts.cancel();
    }
}
