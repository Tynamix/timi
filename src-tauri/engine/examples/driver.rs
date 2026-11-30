//! Standalone test host for the portable engine, equivalent to the macOS
//! `engine-test-driver.m`: `driver <bundle.js> <database>` reads one JSON request
//! (`{"method": ..., "args": ...}`) per stdin line and prints each JSON response.
use std::io::{BufRead, Write};
use std::process::ExitCode;
use timi_engine::Engine;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, source, path] = args.as_slice() else {
        return ExitCode::from(2);
    };
    let Ok(source) = std::fs::read_to_string(source) else {
        return ExitCode::from(2);
    };
    let mut engine = match Engine::new(&source, path) {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
    };
    let stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<serde_json::Value>(&line) else {
            eprintln!("Invalid driver request");
            return ExitCode::from(1);
        };
        let method = request["method"].as_str().unwrap_or("");
        match engine.call(method, request["args"].clone()) {
            Ok(response) => {
                let mut out = stdout.lock();
                let _ = writeln!(out, "{response}");
                let _ = out.flush();
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
}
