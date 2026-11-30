//! The portable timi tracking engine. The unchanged tracking core (`backend.js`)
//! runs in an embedded Boa JavaScript context with bundled SQLite. It provides
//! the same private bridge as the macOS JavaScriptCore engine: no networking,
//! no general filesystem access and no renderer code ever runs here.
//!
//! A dedicated thread owns the context and all database connections for their
//! whole life, exactly as on macOS.

mod clock;
mod storage;

use boa_engine::{
    js_string, object::FunctionObjectBuilder, property::Attribute, Context, JsError, JsResult,
    JsString, JsValue, NativeFunction, Source,
};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use storage::Storage;

thread_local! {
    // Boa contexts are single-threaded; each engine thread owns one storage.
    static STORAGE: RefCell<Option<Storage>> = const { RefCell::new(None) };
}

fn native(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let encoded = match args {
        [value] => value.to_string(context)?.to_std_string().ok(),
        _ => None,
    };
    let response = STORAGE.with_borrow_mut(|storage| match storage {
        Some(storage) => storage.handle(encoded.as_deref()),
        None => r#"{"ok":false,"error":"Database is closed"}"#.into(),
    });
    Ok(JsValue::from(JsString::from(response.as_str())))
}

/// One isolated JavaScript context. Not `Send`: create and use it on one thread.
pub struct Runtime {
    context: Context,
}

impl Drop for Runtime {
    fn drop(&mut self) {
        STORAGE.with_borrow_mut(|storage| storage.take());
    }
}

impl Runtime {
    /// Evaluate the backend bundle and initialize the tracking application.
    pub fn new(source: &str, path: &str) -> Result<Self, String> {
        if STORAGE.with_borrow(Option::is_some) {
            return Err("STORAGE_ERROR".into());
        }
        let context = Context::builder()
            .host_hooks(Rc::new(clock::SystemClock))
            .build()
            .map_err(|_| "JavaScript engine failure".to_owned())?;
        STORAGE.with_borrow_mut(|storage| *storage = Some(Storage::default()));
        // From here on, dropping the runtime closes every connection it opened.
        let mut runtime = Self { context };
        let bridge = FunctionObjectBuilder::new(
            runtime.context.realm(),
            NativeFunction::from_fn_ptr(native),
        )
        .name(js_string!("__timiNative"))
        .length(1)
        .constructor(false)
        .build();
        // Read-only and non-deletable, like the JavaScriptCore bridge.
        runtime
            .context
            .register_global_property(js_string!("__timiNative"), bridge, Attribute::ENUMERABLE)
            .map_err(|error| runtime.describe(error))?;
        runtime
            .context
            .eval(Source::from_bytes(source))
            .map_err(|error| runtime.describe(error))?;
        let response = runtime.call("__timiInitialize", &[path])?;
        let initialized =
            serde_json::from_str::<Value>(&response).is_ok_and(|value| value["ok"] == true);
        if !initialized {
            return Err(response);
        }
        Ok(runtime)
    }

    /// Dispatch one backend method and return its JSON response text.
    pub fn dispatch(&mut self, method: &str, args: &str) -> Result<String, String> {
        self.call("__timiDispatch", &[method, args])
    }

    fn describe(&mut self, error: JsError) -> String {
        error
            .into_opaque(&mut self.context)
            .and_then(|value| value.to_string(&mut self.context))
            .map(|text| text.to_std_string_escaped())
            .unwrap_or_else(|_| "JavaScript engine failure".into())
    }

    fn call(&mut self, name: &str, args: &[&str]) -> Result<String, String> {
        let global = self.context.global_object();
        let result = (|| {
            let function = global.get(JsString::from(name), &mut self.context)?;
            let Some(function) = function.as_callable() else {
                return Err(JsError::from_opaque(
                    js_string!("Missing engine entry point").into(),
                ));
            };
            let args: Vec<JsValue> = args
                .iter()
                .map(|value| JsValue::from(JsString::from(*value)))
                .collect();
            function
                .call(&JsValue::undefined(), &args, &mut self.context)?
                .to_string(&mut self.context)
        })();
        match result {
            Ok(text) => Ok(text.to_std_string_escaped()),
            Err(error) => Err(self.describe(error)),
        }
    }
}

enum Request {
    Call {
        method: String,
        args: Value,
        reply: Sender<Result<Value, String>>,
    },
    Shutdown,
}

pub struct Engine {
    sender: Sender<Request>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn new(source: &str, path: &str) -> Result<Self, String> {
        if path.contains('\0') {
            return Err("STORAGE_ERROR".into());
        }
        let (source, path) = (source.to_owned(), path.to_owned());
        let (sender, receiver) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("timi-tracking".into())
            // Parsing and running the bundle in an interpreter needs more than
            // the default 2 MiB secondary-thread stack on Windows.
            .stack_size(32 * 1024 * 1024)
            .spawn(move || {
                let mut runtime = match Runtime::new(&source, &path) {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                if ready_tx.send(Ok(())).is_err() {
                    return;
                }
                while let Ok(request) = receiver.recv() {
                    match request {
                        Request::Call {
                            method,
                            args,
                            reply,
                        } => {
                            let response =
                                runtime
                                    .dispatch(&method, &args.to_string())
                                    .and_then(|output| {
                                        serde_json::from_str(&output)
                                            .map_err(|_| "STORAGE_ERROR".to_owned())
                                    });
                            let _ = reply.send(response);
                        }
                        Request::Shutdown => break,
                    }
                }
                // Closing does not invent a clean exit: only an explicit successful
                // quit() checkpoint may mark the session clean in the database.
                drop(runtime);
            })
            .map_err(|_| "STORAGE_ERROR".to_owned())?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                sender,
                worker: Some(worker),
            }),
            result => {
                let _ = worker.join();
                Err(match result {
                    Ok(Err(error)) => error,
                    _ => "STORAGE_ERROR".into(),
                })
            }
        }
    }

    pub fn call(&mut self, method: &str, args: Value) -> Result<Value, String> {
        let (reply, receiver) = mpsc::channel();
        self.sender
            .send(Request::Call {
                method: method.into(),
                args,
                reply,
            })
            .map_err(|_| "STORAGE_ERROR".to_owned())?;
        receiver.recv().map_err(|_| "STORAGE_ERROR".to_owned())?
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.sender.send(Request::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
