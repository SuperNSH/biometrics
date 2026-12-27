use std::{
    env, fs,
    path::{Path, PathBuf},
};

const SOURCES: [&str; 2] = ["PromptCallback", "FingerprintCallback"];

fn compile(class_path: &[&Path], into: &Path, sources: &[String]) {
    let mut javac = android_build::JavaBuild::new();
    for entry in class_path {
        javac.class_path(entry);
    }
    javac.classes_out_dir(into);
    for source in sources {
        javac.file(source);
    }
    assert!(
        javac.compile().expect("javac runs").success(),
        "javac failed"
    );
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=android");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let classes = out.join("classes");
    let _ = fs::remove_dir_all(&classes);
    fs::create_dir_all(&classes).expect("the output directory is writable");

    let android = android_build::android_jar(None).expect("the Android SDK has an android.jar");
    // why: android.jar of API 38 no longer lists FingerprintManager, which Android 8 still needs.
    let stubs = out.join("stubs");
    compile(
        &[&android],
        &stubs,
        &["android/stubs/android/hardware/fingerprint/FingerprintManager.java".to_owned()],
    );
    let sources = SOURCES.map(|name| format!("android/java/dev/supernsh/biometrics/{name}.java"));
    compile(&[&android, &stubs], &classes, &sources);

    let built = classes.join("dev/supernsh/biometrics");
    let compiled: Vec<_> = fs::read_dir(&built)
        .expect("javac wrote the classes")
        .map(|entry| entry.expect("the class directory is readable").path())
        .collect();
    let d8 = android_build::android_d8_jar(None).expect("the Android build tools have d8.jar");
    let mut run = android_build::JavaRun::new();
    run.class_path(d8)
        .main_class("com.android.tools.r8.D8")
        .args(["--release", "--min-api", "26", "--lib"])
        .arg(&android)
        .arg("--output")
        .arg(&out)
        .args(&compiled);
    assert!(run.run().expect("d8 runs").success(), "d8 failed");
}
