fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        println!("cargo:rerun-if-changed=web/braccato/widget.css");
        strip_embedded_widget_font();
    }
    if target_os == "android" {
        println!("cargo:rerun-if-changed=android/java/app/vey/VeyBridge.java");
        println!("cargo:rerun-if-changed=android/java/app/vey/VeyPlaybackService.java");
        println!("cargo:rerun-if-env-changed=VEY_ANDROID_PACKAGING_DIR");
        for name in ["ANDROID_HOME", "ANDROID_SDK_ROOT", "JAVA_HOME"] {
            println!("cargo:rerun-if-env-changed={name}");
        }
        android_bridge();
    }
}

fn android_bridge() {
    use std::{path::PathBuf, process::Command};
    let sdk = PathBuf::from(
        std::env::var_os("ANDROID_HOME")
            .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
            .expect("Android SDK is required"),
    );
    let java = PathBuf::from(std::env::var_os("JAVA_HOME").expect("JDK 17+ is required"));
    let newest = |dir: PathBuf| {
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        paths.sort_by_key(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|s| s.parse::<u32>().ok())
                .collect::<Vec<_>>()
        });
        paths.pop().expect("Android SDK components are missing")
    };
    let platform = newest(sdk.join("platforms")).join("android.jar");
    let d8 = newest(sdk.join("build-tools")).join("lib/d8.jar");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("android-bridge");
    let classes = out.join("java");
    std::fs::create_dir_all(&classes).unwrap();
    let exe = |name: &str| {
        java.join("bin").join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        })
    };
    assert!(
        Command::new(exe("javac"))
            .args([
                "-source",
                "8",
                "-target",
                "8",
                "-encoding",
                "UTF-8",
                "-classpath"
            ])
            .arg(&platform)
            .arg("-d")
            .arg(&classes)
            .arg("android/java/app/vey/VeyBridge.java")
            .arg("android/java/app/vey/VeyPlaybackService.java")
            .status()
            .unwrap()
            .success(),
        "Android bridge javac failed"
    );
    let files: Vec<_> = std::fs::read_dir(classes.join("app/vey"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "class"))
        .collect();
    assert!(
        Command::new(exe("java"))
            .arg("-cp")
            .arg(d8)
            .arg("com.android.tools.r8.D8")
            .arg("--min-api")
            .arg("26")
            .arg("--lib")
            .arg(platform)
            .arg("--output")
            .arg(&out)
            .args(files)
            .status()
            .unwrap()
            .success(),
        "Android bridge dex compilation failed"
    );

    // Embed the bridge DEX for JNI and stage the same classes in the APK's
    // application class path so Android can instantiate the declared service.
    if let Some(package_dir) = std::env::var_os("VEY_ANDROID_PACKAGING_DIR") {
        let target = std::env::var("TARGET").expect("Android target is required");
        let package_dir = PathBuf::from(package_dir).join(target);
        std::fs::create_dir_all(&package_dir).expect("create Android packaging directory");
        let published_dex = package_dir.join("classes.dex");
        let temporary_dex = package_dir.join("classes.dex.tmp");
        std::fs::copy(out.join("classes.dex"), &temporary_dex)
            .expect("copy Android bridge DEX for APK packaging");
        if published_dex.exists() {
            std::fs::remove_file(&published_dex).expect("replace Android bridge DEX");
        }
        std::fs::rename(temporary_dex, published_dex)
            .expect("publish Android bridge DEX for APK packaging");
    }
}

fn strip_embedded_widget_font() {
    let css =
        std::fs::read_to_string("web/braccato/widget.css").expect("read web/braccato/widget.css");
    let marker = "url(data:font/ttf;base64,";
    let rewritten = if let Some(start) = css.find(marker) {
        let end = start
            + css[start..]
                .find(')')
                .expect("closing paren for embedded font");
        format!("{}url(/roboto.ttf){}", &css[..start], &css[end + 1..])
    } else {
        css
    };
    let out =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("braccato-widget.css");
    if std::fs::read_to_string(&out).ok().as_deref() != Some(rewritten.as_str()) {
        std::fs::write(out, rewritten).expect("write OUT_DIR/braccato-widget.css");
    }
}
