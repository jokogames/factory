//! Shareable crash report: app log + Android system log (logcat) from the
//! previous session, sent through the Android share sheet.

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;

use crate::storage::data_dir;

fn report_path() -> PathBuf {
    data_dir().join("report.txt")
}

/// Keywords of logcat lines useful for diagnosis.
const KEYWORDS: &[&str] = &[
    " F/",
    " E/",
    "libc",
    "DEBUG",
    "factory",
    "Rust",
    "wgpu",
    "naga",
    "vulkan",
    "Vulkan",
    "mali",
    "Mali",
    "gralloc",
    "AndroidRuntime",
    "ActivityManager",
    "lowmemory",
    "lmkd",
    "ANR",
    "not responding",
    "NativeActivity",
    "bevy",
    "EGL",
    "GLES",
    "Adreno",
    "OpenGL",
];

/// Builds the report (called at startup when the previous session crashed).
/// logcat is read on a thread so startup is not delayed.
pub fn build(header: String) {
    let _ = std::fs::write(report_path(), &header);
    std::thread::spawn(move || build_sync(header));
}

/// Blocking version (up to ~8 s for logcat): never call it on the main thread.
fn build_sync(header: String) {
    let mut text = header;
    text.push_str("\n=== stderr ===\n");
    if let Ok(err) = std::fs::read_to_string(data_dir().join("stderr-prev.txt")) {
        let lines: Vec<&str> = err.lines().collect();
        for l in &lines[lines.len().saturating_sub(30)..] {
            text.push_str(&l.chars().take(300).collect::<String>());
            text.push('\n');
        }
    }
    text.push_str("\n=== Journal de l'app (session précédente) ===\n");
    if let Ok(prev) = std::fs::read_to_string(data_dir().join("log-prev.txt")) {
        // Head (startup, GPU) + tail, folding repeated lines.
        let lines: Vec<&str> = prev.lines().collect();
        let mut picked: Vec<&str> = lines.iter().take(25).copied().collect();
        picked.push("[…]");
        picked.extend(lines.iter().skip(25.max(lines.len().saturating_sub(60))).copied());
        let mut last_msg = "";
        let mut repeat = 0;
        for l in picked {
            let msg = l.get(9..).unwrap_or(l);
            if msg == last_msg {
                repeat += 1;
                continue;
            }
            if repeat > 0 {
                text.push_str(&format!("   (×{} de plus)\n", repeat));
                repeat = 0;
            }
            last_msg = msg;
            text.push_str(&l.chars().take(220).collect::<String>());
            text.push('\n');
        }
        if repeat > 0 {
            text.push_str(&format!("   (×{} de plus)\n", repeat));
        }
    }
    text.push_str("\n=== logcat ===\n");
    text.push_str(&read_logcat());
    let _ = std::fs::write(report_path(), text);
}

fn read_logcat() -> String {
    if !cfg!(target_os = "android") {
        return "(non disponible hors Android)\n".into();
    }
    let child = std::process::Command::new("logcat")
        .args(["-d", "-v", "time", "-t", "3000"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn();
    let Ok(child) = child else {
        return "(logcat indisponible)\n".into();
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let Ok(Ok(out)) = rx.recv_timeout(Duration::from_secs(8)) else {
        return "(logcat : délai dépassé)\n".into();
    };
    let all = String::from_utf8_lossy(&out.stdout);
    // Keep useful lines, but no more than 12 stack frames per trace.
    let mut kept: Vec<&str> = Vec::new();
    let mut frames = 0;
    for l in all.lines() {
        if !KEYWORDS.iter().any(|k| l.contains(k)) {
            continue;
        }
        if l.contains("backtrace:") {
            frames = 0;
        } else if l.contains(" pc ") {
            frames += 1;
            if frames > 12 {
                continue;
            }
        }
        kept.push(l);
    }
    let mut s = String::new();
    for l in &kept[kept.len().saturating_sub(120)..] {
        s.push_str(&l.chars().take(300).collect::<String>());
        s.push('\n');
    }
    if s.is_empty() {
        s = "(aucune ligne)\n".into();
    }
    s
}

pub fn exists() -> bool {
    report_path().exists()
}

/// Opens the share sheet with the report (Android). Elsewhere: returns its path.
pub fn share() -> Result<(), String> {
    let text = std::fs::read_to_string(report_path()).map_err(|e| e.to_string())?;
    share_text("Rapport Factory", &text)
}

#[cfg(target_os = "android")]
fn share_text(subject: &str, text: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    let app = bevy::android::ANDROID_APP.get().ok_or("no AndroidApp")?;
    // SAFETY: both pointers come from the live NativeActivity owned by android-activity.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let result = (|| -> jni::errors::Result<()> {
        let action = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
        let mime = env.new_string("text/plain")?;
        env.call_method(&intent, "setType", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&mime)])?;
        let put = "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;";
        let k_text = env.new_string("android.intent.extra.TEXT")?;
        let v_text = env.new_string(text)?;
        env.call_method(&intent, "putExtra", put, &[JValue::Object(&k_text), JValue::Object(&v_text)])?;
        let k_sub = env.new_string("android.intent.extra.SUBJECT")?;
        let v_sub = env.new_string(subject)?;
        env.call_method(&intent, "putExtra", put, &[JValue::Object(&k_sub), JValue::Object(&v_sub)])?;
        let chooser = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&intent), JValue::Object(&v_sub)],
            )?
            .l()?;
        env.call_method(&activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&chooser)])?;
        Ok(())
    })();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result.map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
fn share_text(_subject: &str, _text: &str) -> Result<(), String> {
    Err(format!("Rapport enregistré dans {}", report_path().display()))
}
