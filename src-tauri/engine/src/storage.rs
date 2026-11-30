//! The private SQLite bridge behind `__timiNative`. This mirrors the macOS
//! implementation in `native/engine.m` operation for operation: the same request
//! and response shapes, exclusive locking, binding rules and error handling.
//! Only the bundled SQLite is reachable; there is no filesystem or network API.

use libsqlite3_sys as ffi;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_int;
use std::ptr;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn failure(message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": message.into() })
}

fn success(value: Value) -> Value {
    json!({ "ok": true, "value": value })
}

fn database_error(db: *mut ffi::sqlite3) -> Value {
    if db.is_null() {
        return failure("Database is closed");
    }
    let message = unsafe { CStr::from_ptr(ffi::sqlite3_errmsg(db)) };
    failure(message.to_string_lossy())
}

#[derive(Default)]
pub struct Storage {
    databases: HashMap<u64, *mut ffi::sqlite3>,
    next_database: u64,
}

impl Drop for Storage {
    fn drop(&mut self) {
        // Closing never invents a clean exit; only quit() records one durably.
        // Every statement is finalized after each query, so close cannot be busy.
        for (_, db) in self.databases.drain() {
            unsafe { ffi::sqlite3_close(db) };
        }
    }
}

impl Storage {
    /// Handle one JSON request and return the JSON response text.
    pub fn handle(&mut self, encoded: Option<&str>) -> String {
        let response = match encoded.and_then(|text| serde_json::from_str::<Value>(text).ok()) {
            Some(Value::Object(request)) => self.request(&request),
            _ => failure("Invalid native request"),
        };
        serde_json::to_string(&response)
            .unwrap_or_else(|_| r#"{"ok":false,"error":"Native encoding failure"}"#.into())
    }

    fn request(&mut self, request: &Map<String, Value>) -> Value {
        let operation = request.get("op").and_then(Value::as_str).unwrap_or("");
        match operation {
            "uuid" => return success(json!(uuid::Uuid::new_v4().to_string())),
            "open" => return self.open(request),
            _ => (),
        }
        let Some(identifier) = request.get("id").and_then(handle_id) else {
            return failure("Invalid database handle");
        };
        let Some(&db) = self.databases.get(&identifier) else {
            return failure("Database is closed");
        };
        match operation {
            "close" => {
                if unsafe { ffi::sqlite3_close(db) } != ffi::SQLITE_OK {
                    return database_error(db);
                }
                self.databases.remove(&identifier);
                success(Value::Null)
            }
            "exec" => {
                let Some(sql) = request.get("sql").and_then(Value::as_str) else {
                    return failure("Invalid SQL");
                };
                let Ok(sql) = CString::new(sql) else {
                    return failure("Invalid SQL");
                };
                let code = unsafe {
                    ffi::sqlite3_exec(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut())
                };
                if code != ffi::SQLITE_OK {
                    return database_error(db);
                }
                success(Value::Null)
            }
            "query" => query(db, request),
            _ => failure("Unknown native operation"),
        }
    }

    fn open(&mut self, request: &Map<String, Value>) -> Value {
        let Some(path) = request
            .get("path")
            .and_then(Value::as_str)
            .and_then(|path| CString::new(path).ok())
        else {
            return failure("Invalid database path");
        };
        let mut db = ptr::null_mut();
        let flags =
            ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE | ffi::SQLITE_OPEN_FULLMUTEX;
        let code = unsafe { ffi::sqlite3_open_v2(path.as_ptr(), &mut db, flags, ptr::null()) };
        if code != ffi::SQLITE_OK {
            let error = database_error(db);
            if !db.is_null() {
                unsafe { ffi::sqlite3_close(db) };
            }
            return error;
        }
        if request.get("exclusive").and_then(Value::as_bool) == Some(true) {
            // Exclusive locking lasts as long as the connection: a second timi
            // process is refused even while this one is idle between checkpoints.
            let sql = c"PRAGMA busy_timeout=3000; PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;";
            let code = unsafe {
                ffi::sqlite3_exec(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut())
            };
            if code != ffi::SQLITE_OK {
                let error = database_error(db);
                unsafe { ffi::sqlite3_close(db) };
                return error;
            }
        }
        self.next_database += 1;
        self.databases.insert(self.next_database, db);
        success(json!(self.next_database))
    }
}

fn handle_id(value: &Value) -> Option<u64> {
    let number = value.as_f64()?;
    (number.fract() == 0.0 && number >= 0.0 && number <= MAX_SAFE_INTEGER).then_some(number as u64)
}

/// Finalizes the statement on every path. No failed bind or step can leave a
/// live statement, and therefore no open read or write lock, behind.
struct Statement(*mut ffi::sqlite3_stmt);

impl Drop for Statement {
    fn drop(&mut self) {
        unsafe { ffi::sqlite3_finalize(self.0) };
    }
}

fn query(db: *mut ffi::sqlite3, request: &Map<String, Value>) -> Value {
    let (Some(sql), Some(mode), Some(Value::Array(params))) = (
        request.get("sql").and_then(Value::as_str),
        request.get("mode").and_then(Value::as_str),
        request.get("params"),
    ) else {
        return failure("Invalid query");
    };
    if !["all", "get", "run"].contains(&mode) {
        return failure("Invalid query");
    }
    let Ok(sql) = CString::new(sql) else {
        return failure("Invalid query");
    };
    let mut raw = ptr::null_mut();
    if unsafe { ffi::sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw, ptr::null_mut()) }
        != ffi::SQLITE_OK
    {
        return database_error(db);
    }
    if raw.is_null() {
        return failure("Empty statement");
    }
    let statement = Statement(raw);
    let mut result = execute(db, &statement, mode, params);
    // Mirror sqlite3_finalize reporting: a deferred failure turns success into an error.
    let finalized = unsafe { ffi::sqlite3_finalize(statement.0) };
    std::mem::forget(statement);
    if finalized != ffi::SQLITE_OK && result["ok"] == true {
        result = database_error(db);
    }
    result
}

fn bind(db: *mut ffi::sqlite3, statement: &Statement, params: &[Value]) -> Option<Value> {
    if unsafe { ffi::sqlite3_bind_parameter_count(statement.0) } as usize != params.len() {
        return Some(failure("Incorrect parameter count"));
    }
    for (index, value) in params.iter().enumerate() {
        let position = index as c_int + 1;
        let code = unsafe {
            match value {
                Value::Null => ffi::sqlite3_bind_null(statement.0, position),
                // Explicit lengths preserve empty strings and embedded NUL characters.
                Value::String(text) => ffi::sqlite3_bind_text(
                    statement.0,
                    position,
                    text.as_ptr().cast(),
                    text.len() as c_int,
                    ffi::SQLITE_TRANSIENT(),
                ),
                Value::Bool(flag) => {
                    ffi::sqlite3_bind_int64(statement.0, position, i64::from(*flag))
                }
                Value::Number(number) => {
                    let Some(number) = number.as_f64().filter(|value| value.is_finite()) else {
                        return Some(failure("Invalid numeric parameter"));
                    };
                    if number.floor() == number && number.abs() <= MAX_SAFE_INTEGER {
                        ffi::sqlite3_bind_int64(statement.0, position, number as i64)
                    } else {
                        ffi::sqlite3_bind_double(statement.0, position, number)
                    }
                }
                _ => return Some(failure("Invalid query parameter")),
            }
        };
        if code != ffi::SQLITE_OK {
            return Some(database_error(db));
        }
    }
    None
}

fn column(statement: &Statement, index: c_int) -> Result<Value, Value> {
    unsafe {
        match ffi::sqlite3_column_type(statement.0, index) {
            ffi::SQLITE_NULL => Ok(Value::Null),
            ffi::SQLITE_INTEGER => {
                let integer = ffi::sqlite3_column_int64(statement.0, index);
                if (integer as f64).abs() > MAX_SAFE_INTEGER {
                    Err(failure("Integer exceeds JavaScript safe range"))
                } else {
                    Ok(json!(integer))
                }
            }
            ffi::SQLITE_FLOAT => {
                let number = ffi::sqlite3_column_double(statement.0, index);
                serde_json::Number::from_f64(number)
                    .map(Value::Number)
                    .ok_or_else(|| failure("Invalid database number"))
            }
            ffi::SQLITE_TEXT => {
                let text = ffi::sqlite3_column_text(statement.0, index);
                let length = ffi::sqlite3_column_bytes(statement.0, index) as usize;
                let bytes = if text.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(text, length)
                };
                std::str::from_utf8(bytes)
                    .map(|text| json!(text))
                    .map_err(|_| failure("Invalid database text"))
            }
            _ => Err(failure("Unsupported database value")),
        }
    }
}

fn execute(db: *mut ffi::sqlite3, statement: &Statement, mode: &str, params: &[Value]) -> Value {
    if let Some(problem) = bind(db, statement, params) {
        return problem;
    }
    let mut rows = Vec::new();
    let mut code;
    loop {
        code = unsafe { ffi::sqlite3_step(statement.0) };
        if code != ffi::SQLITE_ROW {
            break;
        }
        if mode == "run" {
            continue;
        }
        let mut row = Map::new();
        for index in 0..unsafe { ffi::sqlite3_column_count(statement.0) } {
            let name = unsafe { ffi::sqlite3_column_name(statement.0, index) };
            if name.is_null() {
                return failure("Native storage failure");
            }
            let name = unsafe { CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned();
            match column(statement, index) {
                Ok(value) => row.insert(name, value),
                Err(problem) => return problem,
            };
        }
        rows.push(Value::Object(row));
        if mode == "get" {
            break;
        }
    }
    if code != ffi::SQLITE_DONE && !(code == ffi::SQLITE_ROW && mode == "get") {
        return database_error(db);
    }
    match mode {
        "run" => success(json!({
            "changes": unsafe { ffi::sqlite3_changes(db) },
            "lastInsertRowid": unsafe { ffi::sqlite3_last_insert_rowid(db) },
        })),
        "get" => success(rows.into_iter().next().unwrap_or(Value::Null)),
        _ => success(Value::Array(rows)),
    }
}
