//! The way to Kotlin and back. The other side is `Host.kt` in `gen/android`.
use std::path::PathBuf;
use std::sync::OnceLock;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::signature::ReturnType;
use jni::{JNIEnv, JavaVM};

struct Host {
    vm: JavaVM,
    class: GlobalRef,
    data: PathBuf,
    engines: PathBuf,
}

static HOST: OnceLock<Host> = OnceLock::new();

/// Riplet's own folder. Other apps cannot read it.
pub fn data() -> Option<PathBuf> {
    HOST.get().map(|host| host.data.clone())
}

/// Android only starts programs that came with the app, and only from this folder.
pub fn engines() -> Option<PathBuf> {
    HOST.get().map(|host| host.engines.clone())
}

/// Calls a method of `Host` that takes texts and returns a text or null.
pub fn call(method: &str, arguments: &[&str]) -> Option<String> {
    let host = HOST.get()?;
    let mut env = host.vm.attach_current_thread().ok()?;
    let result = call_with(&mut env, host, method, arguments);
    if result.is_err() {
        // Otherwise the next call into Java would end the app.
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result.ok().flatten()
}

fn call_with(
    env: &mut JNIEnv,
    host: &Host,
    method: &str,
    arguments: &[&str],
) -> jni::errors::Result<Option<String>> {
    env.with_local_frame(16, |env| {
        let texts = arguments
            .iter()
            .map(|text| env.new_string(text).map(JObject::from))
            .collect::<Result<Vec<_>, _>>()?;
        let values: Vec<_> = texts.iter().map(|text| JValue::from(text).as_jni()).collect();
        let text = "Ljava/lang/String;";
        // Not looked up by name: threads that Rust started only know the classes of Android.
        let class = <&JClass>::from(host.class.as_obj());
        let method =
            env.get_static_method_id(class, method, format!("({}){text}", text.repeat(texts.len())))?;
        // The signature above matches the arguments.
        let result =
            unsafe { env.call_static_method_unchecked(class, method, ReturnType::Object, &values) }?
                .l()?;
        if result.is_null() {
            return Ok(None);
        }
        let result = JString::from(result);
        let result = env.get_string(&result)?.into();
        Ok(Some(result))
    })
}

fn text(env: &mut JNIEnv, value: &JString) -> String {
    env.get_string(value).map(Into::into).unwrap_or_default()
}

/// The first thing that runs, before a window or the keyboard opens.
#[no_mangle]
extern "system" fn Java_app_riplet_android_Host_start(
    mut env: JNIEnv,
    class: JClass,
    context: JObject,
    data: JString,
    engines: JString,
    cache: JString,
) {
    if HOST.get().is_some() {
        return;
    }
    let (Ok(vm), Ok(class), Ok(context)) = (
        env.get_java_vm(),
        env.new_global_ref(class),
        env.new_global_ref(context),
    ) else {
        return;
    };
    // Android has no folder for temporary files that every app may use.
    std::env::set_var("TMPDIR", text(&mut env, &cache));
    // The microphone needs this, also when only the keyboard is open.
    unsafe {
        ndk_context::initialize_android_context(
            vm.get_java_vm_pointer().cast(),
            context.as_obj().as_raw().cast(),
        );
    }
    // It has to stay valid as long as the app runs.
    std::mem::forget(context);
    let data = text(&mut env, &data).into();
    let engines = text(&mut env, &engines).into();
    let _ = HOST.set(Host {
        vm,
        class,
        data,
        engines,
    });
}

/// Tauri sets the same value for the first window and stops if there is one already.
#[no_mangle]
extern "system" fn Java_app_riplet_android_Host_beforeWindow(_: JNIEnv, _: JClass) {
    unsafe { ndk_context::release_android_context() };
}

/// A second window in the same program. Tauri only opens the first one by itself.
#[no_mangle]
extern "system" fn Java_app_riplet_android_Host_reopen(_: JNIEnv, _: JClass) {
    std::thread::spawn(super::reopen);
}

/// Null if there is no such file.
#[no_mangle]
extern "system" fn Java_app_riplet_android_Host_asset<'a>(
    mut env: JNIEnv<'a>,
    _: JClass,
    path: JString,
) -> JByteArray<'a> {
    let path = text(&mut env, &path);
    super::keyboard::asset(&path)
        .and_then(|file| env.byte_array_from_slice(&file).ok())
        .unwrap_or_default()
}

/// A request of the keyboard page. Returns its answer as JSON.
#[no_mangle]
extern "system" fn Java_app_riplet_android_Host_invoke<'a>(
    mut env: JNIEnv<'a>,
    _: JClass,
    command: JString,
    target: jni::sys::jint,
) -> JString<'a> {
    let command = text(&mut env, &command);
    let answer = super::keyboard::invoke(&command, target as isize);
    env.new_string(answer.to_string()).unwrap_or_default()
}
