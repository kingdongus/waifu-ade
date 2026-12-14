//! A dedicated bot. Keep its token out of command lines, settings, network errors and diagnostics.
use super::Epoch;
use companion_state::telegram_bot::Api;
use serde_json::Value;
use std::time::{Duration, Instant};

pub(super) trait Connection: Api {
    fn version(&mut self, _: u64) {}
    fn retry_after(&mut self) -> u64 {
        0
    }
    fn token(&mut self, value: String);
    fn remember(&mut self, account: Option<i64>) -> Result<(), String>;
    fn restore(&mut self, account: Option<i64>) -> Result<(), String>;
    fn forget(&mut self) -> Result<(), String>;
}

pub(super) struct Client {
    agent: ureq::Agent,
    token: String,
    key: String,
    pub epoch: Epoch,
    retry_after: u64,
    retryable: bool,
    next_send: Instant,
}

impl Client {
    pub fn new(home: &std::path::Path, epoch: Epoch) -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(12)))
            .timeout_connect(Some(Duration::from_secs(5)))
            .build();
        Self {
            agent: config.into(),
            token: String::new(),
            key: home.to_string_lossy().into_owned(),
            epoch,
            retry_after: 0,
            retryable: false,
            next_send: Instant::now(),
        }
    }
}

impl Api for Client {
    fn retryable(&self) -> bool {
        self.retryable
    }
    fn call(&mut self, method: &str, body: Value) -> Result<Value, String> {
        self.retryable = true;
        if matches!(method, "sendMessage" | "editMessageText") {
            std::thread::sleep(self.next_send.saturating_duration_since(Instant::now()));
            self.next_send = Instant::now() + Duration::from_secs(1);
        }
        if self.epoch.cancelled() || self.token.is_empty() || self.retry_after > 0 {
            return Err("Telegram request paused.".into());
        }
        let url = format!("https://api.telegram.org/bot{}/{method}", self.token);
        let mut response = self
            .agent
            .post(url)
            .content_type("application/json")
            .send(body.to_string().as_bytes())
            .map_err(|_| "Cannot reach Telegram. Check your connection.")?;
        let data = response.body_mut().read_to_vec().map_err(|_| "Telegram did not finish responding.")?;
        let mut envelope: Value = serde_json::from_slice(&data).map_err(|_| "Unexpected Telegram response.")?;
        self.retryable = matches!(envelope["error_code"].as_u64(), Some(429 | 500..=599));
        if envelope["ok"] == true {
            return Ok(envelope["result"].take());
        }
        Err(match envelope["error_code"].as_u64() {
            Some(401 | 404) => "Telegram rejected this token. Check it with @BotFather.",
            Some(409) => "Another app is using this bot. Use a dedicated bot for Waifu ADE.",
            Some(403) => "Telegram blocked delivery. Check the bot in your private chat.",
            Some(429) => {
                self.retry_after = envelope["parameters"]["retry_after"].as_u64().unwrap_or(30);
                "Telegram requested a delay. Retrying shortly."
            }
            _ => "Telegram rejected a request. Check the bot connection.",
        }
        .into())
    }
}

#[cfg(target_os = "macos")]
mod keychain {
    use super::*;
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
    const SERVICE: &str = "com.waifu.ade.telegram";
    const LOCKED: &str = "Cannot access the Telegram credential in Keychain. Check Keychain access.";

    impl Connection for Client {
        fn version(&mut self, version: u64) {
            self.epoch.version = version;
        }

        fn retry_after(&mut self) -> u64 {
            std::mem::take(&mut self.retry_after)
        }

        fn token(&mut self, value: String) {
            self.token = value;
        }

        // Bind the owner to the credential too. Editing the settings cannot redirect an existing pairing.
        fn remember(&mut self, account: Option<i64>) -> Result<(), String> {
            let bytes = serde_json::to_vec(&(account, &self.token)).map_err(|_| LOCKED)?;
            set_generic_password(SERVICE, &self.key, &bytes).map_err(|_| LOCKED.into())
        }

        fn restore(&mut self, account: Option<i64>) -> Result<(), String> {
            let bytes = get_generic_password(SERVICE, &self.key).map_err(|_| LOCKED)?;
            let (owner, token): (Option<i64>, String) = serde_json::from_slice(&bytes).map_err(|_| LOCKED)?;
            if owner != account {
                return Err("The paired account has changed. Disconnect and pair again.".into());
            }
            self.token = token;
            Ok(())
        }

        fn forget(&mut self) -> Result<(), String> {
            self.token.clear();
            match delete_generic_password(SERVICE, &self.key) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == -25300 => Ok(()), // errSecItemNotFound
                Err(_) => Err(LOCKED.into()),
            }
        }
    }
}
