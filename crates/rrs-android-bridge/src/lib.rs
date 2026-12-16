//! JNI surface for the RRS Android app.
//!
//! The Kotlin side owns the UI, the MediaCodec encoder and the MediaMuxer;
//! everything that decides what a frame looks like lives here, in the same
//! `rrs-core` the desktop app and the CLI use.
//!
//! Every entry point is panic-safe: a Rust panic becomes a Java exception with
//! the panic message instead of taking the process down.

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jbyteArray, jdouble, jint, jstring};
use jni::JNIEnv;
use rrs_core::compositor::Compositor;
use rrs_core::config::SceneCollection;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn java_string(env: &mut JNIEnv<'_>, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let obj = unsafe { JString::from_raw(s) };
    env.get_string(&obj).ok().map(|s| s.into())
}

fn new_string(env: &mut JNIEnv<'_>, value: &str) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn throw(env: &mut JNIEnv<'_>, message: &str) {
    let _ = env.throw_new("java/lang/RuntimeException", message);
}

fn collection(json: &str) -> Result<SceneCollection, String> {
    SceneCollection::from_json(json).map_err(|e| format!("collection JSON: {e}"))
}

fn run<T, F>(env: &mut JNIEnv<'_>, f: F) -> Option<T>
where
    F: FnOnce() -> Result<T, String>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Some(v),
        Ok(Err(msg)) => {
            throw(env, &msg);
            None
        }
        Err(panic) => {
            let msg = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic in native code".into());
            throw(env, &format!("rrs-core panicked: {msg}"));
            None
        }
    }
}

fn to_byte_array(env: &mut JNIEnv<'_>, bytes: &[u8]) -> jbyteArray {
    match env.byte_array_from_slice(bytes) {
        Ok(a) => a.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// `Native.version()`
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_version<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
) -> jstring {
    new_string(&mut env, rrs_core::version())
}

/// `Native.demoCollection()` — the built-in demo scene collection as JSON.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_demoCollection<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
) -> jstring {
    let json = rrs_core::demo::demo_collection()
        .to_json()
        .unwrap_or_else(|_| "{}".into());
    new_string(&mut env, &json)
}

/// `Native.scenes(json)` — `[{ "name": ..., "items": n }, ...]`.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_scenes<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
) -> jstring {
    let Some(text) = java_string(&mut env, json) else {
        throw(&mut env, "scenes: missing json");
        return std::ptr::null_mut();
    };
    let out = run(&mut env, || {
        let coll = collection(&text)?;
        let scenes: Vec<serde_json::Value> = coll
            .scenes
            .iter()
            .map(|s| {
                serde_json::json!({
                    "name": s.name,
                    "items": s.items.len(),
                    "transition": s.transition,
                })
            })
            .collect();
        Ok(serde_json::json!({
            "name": coll.name,
            "canvas": {
                "width": coll.canvas.width,
                "height": coll.canvas.height,
                "fps": coll.canvas.fps,
            },
            "scenes": scenes,
            "problems": coll.validate(),
        })
        .to_string())
    });
    match out {
        Some(s) => new_string(&mut env, &s),
        None => std::ptr::null_mut(),
    }
}

/// One compositor per thread, kept across calls so gradients, text rasters and
/// capture frames survive from one frame to the next. Rebuilding them every
/// frame is the difference between 60 fps and one frame per second on a phone.
struct Engine {
    key: (u64, u32, u32),
    coll: SceneCollection,
    compositor: Compositor,
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

fn hash_json(json: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut hasher);
    hasher.finish()
}

fn with_engine<T, F>(json: &str, width: u32, height: u32, f: F) -> Result<T, String>
where
    F: FnOnce(&SceneCollection, &mut Compositor) -> Result<T, String>,
{
    ENGINE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let key = (hash_json(json), width, height);
        if slot.as_ref().map(|e| e.key) != Some(key) {
            let coll = collection(json)?;
            let mut compositor = Compositor::new(coll.canvas.width, coll.canvas.height);
            compositor.scale = (width as f32 / coll.canvas.width as f32).min(1.0);
            rrs_core::demo::register_fallback_providers(&mut compositor, &coll);
            *slot = Some(Engine {
                key,
                coll,
                compositor,
            });
        }
        let engine = slot.as_mut().expect("engine just initialised");
        f(&engine.coll, &mut engine.compositor)
    })
}

fn render_bytes(
    json: &str,
    scene: &str,
    t: f64,
    width: u32,
    height: u32,
    i420: bool,
) -> Result<Vec<u8>, String> {
    // Render the scene at its canvas size and scale the output, so a preview
    // at 480p shows the same layout as a 1080p recording.
    let frame = with_engine(json, width, height, |coll, compositor| {
        compositor
            .render(coll, scene, t)
            .map_err(|e| format!("render: {e}"))
    })?;
    let frame = if frame.width == width && frame.height == height {
        frame
    } else {
        frame.resize(width, height, rrs_core::frame::ScaleMode::Bilinear)
    };
    if i420 {
        Ok(frame.to_i420())
    } else {
        Ok(frame.data)
    }
}

/// `Native.renderRgba(json, scene, t, w, h)` — RGBA8888 for the preview.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_renderRgba<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
    scene: jstring,
    t: jdouble,
    width: jint,
    height: jint,
) -> jbyteArray {
    let (Some(json), Some(scene)) = (java_string(&mut env, json), java_string(&mut env, scene))
    else {
        throw(&mut env, "renderRgba: missing argument");
        return std::ptr::null_mut();
    };
    match run(&mut env, || {
        render_bytes(
            &json,
            &scene,
            t,
            width.max(16) as u32,
            height.max(16) as u32,
            false,
        )
    }) {
        Some(bytes) => to_byte_array(&mut env, &bytes),
        None => std::ptr::null_mut(),
    }
}

/// `Native.renderI420(json, scene, t, w, h)` — planar YUV for MediaCodec.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_renderI420<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
    scene: jstring,
    t: jdouble,
    width: jint,
    height: jint,
) -> jbyteArray {
    let (Some(json), Some(scene)) = (java_string(&mut env, json), java_string(&mut env, scene))
    else {
        throw(&mut env, "renderI420: missing argument");
        return std::ptr::null_mut();
    };
    match run(&mut env, || {
        render_bytes(
            &json,
            &scene,
            t,
            width.max(16) as u32,
            height.max(16) as u32,
            true,
        )
    }) {
        Some(bytes) => to_byte_array(&mut env, &bytes),
        None => std::ptr::null_mut(),
    }
}

/// `Native.renderTransition(json, from, to, progress, t, w, h)` — blended frame.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_renderTransition<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
    from: jstring,
    to: jstring,
    progress: jdouble,
    t: jdouble,
    width: jint,
    height: jint,
) -> jbyteArray {
    let (Some(json), Some(from), Some(to)) = (
        java_string(&mut env, json),
        java_string(&mut env, from),
        java_string(&mut env, to),
    ) else {
        throw(&mut env, "renderTransition: missing argument");
        return std::ptr::null_mut();
    };
    let out = run(&mut env, || {
        let (w, h) = (width.max(16) as u32, height.max(16) as u32);
        let (a, b, transition) = with_engine(&json, w, h, |coll, compositor| {
            let a = compositor
                .render(coll, &from, t)
                .map_err(|e| format!("render {from}: {e}"))?;
            let b = compositor
                .render(coll, &to, t)
                .map_err(|e| format!("render {to}: {e}"))?;
            let transition = coll
                .transitions
                .iter()
                .find(|tr| tr.name == "Fade")
                .cloned()
                .unwrap_or_else(|| rrs_core::transition::Transition::fade(300));
            Ok((a, b, transition))
        })?;
        let out = rrs_core::transition::blend(&a, &b, &transition, progress as f32);
        let out = if out.width == w && out.height == h {
            out
        } else {
            out.resize(w, h, rrs_core::frame::ScaleMode::Bilinear)
        };
        Ok(out.data)
    });
    match out {
        Some(bytes) => to_byte_array(&mut env, &bytes),
        None => std::ptr::null_mut(),
    }
}

/// `Native.savePng(json, scene, t, w, h, path)` — writes a still.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_savePng<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
    scene: jstring,
    t: jdouble,
    width: jint,
    height: jint,
    path: jstring,
) -> jboolean {
    let (Some(json), Some(scene), Some(path)) = (
        java_string(&mut env, json),
        java_string(&mut env, scene),
        java_string(&mut env, path),
    ) else {
        throw(&mut env, "savePng: missing argument");
        return 0;
    };
    let result = run(&mut env, || {
        let (w, h) = (width.max(16) as u32, height.max(16) as u32);
        let frame = with_engine(&json, w, h, |coll, compositor| {
            compositor
                .render(coll, &scene, t)
                .map_err(|e| format!("render: {e}"))
        })?;
        let frame = if frame.width == w && frame.height == h {
            frame
        } else {
            frame.resize(w, h, rrs_core::frame::ScaleMode::Bilinear)
        };
        frame
            .save_png(std::path::Path::new(&path))
            .map_err(|e| format!("png: {e}"))?;
        Ok(true)
    });
    result.unwrap_or(false) as jboolean
}

/// `Native.validate(json)` — validation problems as a JSON array.
#[no_mangle]
pub extern "system" fn Java_dev_rrs_studio_Native_validate<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    json: jstring,
) -> jstring {
    let Some(text) = java_string(&mut env, json) else {
        throw(&mut env, "validate: missing json");
        return std::ptr::null_mut();
    };
    let out = run(&mut env, || {
        let coll = collection(&text)?;
        Ok(serde_json::to_string(&coll.validate()).unwrap_or_else(|_| "[]".into()))
    });
    match out {
        Some(s) => new_string(&mut env, &s),
        None => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i420_conversion_has_expected_size() {
        let json = rrs_core::demo::demo_collection().to_json().unwrap();
        let bytes = render_bytes(&json, "Studio", 1.0, 320, 180, true).unwrap();
        assert_eq!(bytes.len(), 320 * 180 * 3 / 2);
    }

    #[test]
    fn rgba_conversion_has_expected_size() {
        let json = rrs_core::demo::demo_collection().to_json().unwrap();
        let bytes = render_bytes(&json, "Studio", 1.0, 64, 36, false).unwrap();
        assert_eq!(bytes.len(), 64 * 36 * 4);
    }

    #[test]
    fn bad_json_is_an_error_not_a_panic() {
        assert!(render_bytes("{", "Studio", 0.0, 64, 36, false).is_err());
    }
}
