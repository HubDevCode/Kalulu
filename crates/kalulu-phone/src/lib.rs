//! Il ponte con Android. Rust chiede con [`ask`] e Java racconta a chi si è messo in ascolto con [`on`]:
//! in tutti e due i versi passano solo due testi, il nome della cosa e ciò che serve per farla.
//! Dall'altra parte c'è `android/java/dev/kalulu/app/Bridge.java`. Sul computer è vuoto.
#![cfg(target_os = "android")]
// Lo usa una macro di `jni`.
#![allow(deprecated)]

use jni::objects::{JClass, JClassLoader, JObject, JString, LoaderContext};
use jni::refs::Global;
use jni::{Env, JavaVM, bind_java_type};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

bind_java_type! {
    Bridge => "dev.kalulu.app.Bridge",
    methods {
        static fn ask {
            name = "ask",
            sig = (what: JString, text: JString) -> JString,
        },
    },
    native_methods_export = false,
    native_methods {
        pub static fn tell {
            sig = (what: JString, text: JString) -> (),
            fn = told,
        },
    },
}

bind_java_type! {
    Context => "android.content.Context",
    methods {
        fn get_class_loader() -> JClassLoader,
    }
}

type Listener = Arc<dyn Fn(&str) + Send + Sync>;
static LISTENERS: LazyLock<Mutex<HashMap<&'static str, Listener>>> = LazyLock::new(Default::default);
/// Le classi dell'app si trovano solo da qui: i thread di Rust da soli vedono quelle di sistema.
static LOADER: OnceLock<Global<JClassLoader<'static>>> = OnceLock::new();

/// Da chiamare per prima cosa, con i puntatori che dà `AndroidApp`.
pub fn start(vm: *mut c_void, activity: *mut c_void) -> Result<(), String> {
    let work = || -> jni::errors::Result<()> {
        // SAFETY: è la macchina Java che ha caricato questa libreria.
        let vm = unsafe { JavaVM::from_raw(vm.cast()) };
        vm.attach_current_thread(|env| {
            let activity = activity.cast();
            // SAFETY: `AndroidApp` tiene viva l'attività finché gira `android_main`.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&activity)? };
            let activity = env.new_local_ref(activity.as_ref())?;
            let context = Context::cast_local(env, activity)?;
            let loader = context.get_class_loader(env)?;
            let loader = env.new_global_ref(loader)?;
            let loader = LOADER.get_or_init(|| loader);
            BridgeAPI::get(env, &LoaderContext::Loader(loader))?;
            Ok(())
        })
    };
    work().map_err(|e| e.to_string())?;
    ask("ready", "");
    Ok(())
}

/// Chiede qualcosa ad Android. Va bene da ogni thread; se non si può la risposta è vuota.
pub fn ask(what: &str, text: &str) -> String {
    let work = || -> jni::errors::Result<String> {
        JavaVM::singleton()?.attach_current_thread(|env| {
            let (what, text) = (JString::new(env, what)?, JString::new(env, text)?);
            Bridge::ask(env, &what, &text)?.try_to_string(env)
        })
    };
    work().unwrap_or_else(|e| {
        eprintln!("ponte, {what}: {e}");
        String::new()
    })
}

/// Chi ascolta `what`: uno solo, l'ultimo. Viene chiamato dal thread di Java, che non va fatto aspettare.
pub fn on(what: &'static str, listener: impl Fn(&str) + Send + Sync + 'static) {
    LISTENERS.lock().unwrap().insert(what, Arc::new(listener));
}

fn told<'local>(env: &mut Env<'local>, _: JClass<'local>, what: JString<'local>, text: JString<'local>) -> jni::errors::Result<()> {
    let (what, text) = (what.try_to_string(env)?, text.try_to_string(env)?);
    let listener = LISTENERS.lock().unwrap().get(what.as_str()).cloned();
    if let Some(listener) = listener {
        listener(&text);
    }
    Ok(())
}
