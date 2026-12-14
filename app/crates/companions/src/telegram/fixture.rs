//! Offline Bot API for the native smoke check. Only compiled for selftest, with a private core socket.
use super::api::Connection;
use companion_state::telegram_bot::Api;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) struct Fixture {
    home: PathBuf,
    message: i64,
}

impl Fixture {
    pub fn open(home: &Path) -> Option<Self> {
        let socket = PathBuf::from(std::env::var_os("HC_SOCKET")?);
        if socket.parent() != home.parent() || !home.join("telegram-updates.json").is_file() {
            return None;
        }
        Some(Self { home: home.into(), message: 100 })
    }
}

impl Connection for Fixture {
    fn token(&mut self, _: String) {}
    fn remember(&mut self, _: Option<i64>) -> Result<(), String> {
        Ok(())
    }
    fn restore(&mut self, _: Option<i64>) -> Result<(), String> {
        Ok(())
    }
    fn forget(&mut self) -> Result<(), String> {
        Ok(())
    }
}

impl Api for Fixture {
    fn call(&mut self, method: &str, body: Value) -> Result<Value, String> {
        match method {
            "getMe" => Ok(json!({"id":10, "username":"ade_test_bot"})),
            "getWebhookInfo" => Ok(json!({"url":""})),
            "getUpdates" => {
                let updates = std::fs::read(self.home.join("telegram-updates.json")).map_err(|e| e.to_string())?;
                let mut updates: Vec<Value> = serde_json::from_slice(&updates).map_err(|e| e.to_string())?;
                updates.retain(|u| u["update_id"].as_i64() >= body["offset"].as_i64());
                Ok(Value::Array(updates))
            }
            _ => {
                self.message += 1;
                let mut log = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(self.home.join("telegram-calls.jsonl"))
                    .map_err(|e| e.to_string())?;
                writeln!(log, "{}", json!({"method":method,"body":body,"id":self.message})).map_err(|e| e.to_string())?;
                Ok(json!({"message_id":self.message}))
            }
        }
    }
}
