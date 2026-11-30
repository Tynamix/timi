//! The unchanged tracking core in the portable embedded engine (Boa JavaScript
//! with bundled SQLite), with the same interface as the macOS JavaScriptCore engine.
use serde_json::Value;

pub struct Engine(timi_engine::Engine);

impl Engine {
    pub fn new(path: &str) -> Result<Self, String> {
        timi_engine::Engine::new(include_str!("../../dist-native/backend.js"), path).map(Self)
    }

    pub fn call(&mut self, method: &str, args: Value) -> Result<Value, String> {
        self.0.call(method, args)
    }
}
