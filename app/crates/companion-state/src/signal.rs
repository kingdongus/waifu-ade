//! Dedicated Signal linked device. The owner is a Signal account identifier (ACI),
//! never a profile name or a phone number. Only this device's own quotes can route.
use crate::telegram::Filters;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub device: String,
    /// Local generation, distinct from the owner's actual Signal identity.
    pub pairing: Option<i64>,
    pub enabled: bool,
    pub since: u64,
    pub filters: Filters,
}

impl Settings {
    pub fn load(root: &Path) -> Result<Self, String> {
        match std::fs::read(root.join("bridge.json")) {
            Ok(raw) => serde_json::from_slice(&raw).map_err(|_| "Cannot read Signal settings.".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err("Cannot open Signal settings.".into()),
        }
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::replace_atomic(&root.join("bridge.json"), &bytes).map_err(|_| "Cannot save Signal settings.".into())
    }
}

#[derive(Clone, Debug)]
pub struct Device {
    pub account: String,
    pub aci: String,
}

fn aci(value: &Value) -> Option<&str> {
    let s = value.as_str()?;
    (s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() }))
        .then_some(s)
}

impl Device {
    pub fn parse(account: &Value) -> Result<Self, String> {
        let id = aci(&account["aci"]).ok_or("Signal did not provide an account ID. Update signal-cli.")?;
        let account = account["number"].as_str().unwrap_or(id);
        Ok(Self { account: account.into(), aci: id.into() })
    }

    /// Only accept a direct data message on this account. Ignore sync (including
    /// our own sends), groups, stories, edits, events, attachments and old traffic.
    pub fn direct<'a>(&self, update: &'a Value, since: u64, now: u64) -> Option<Direct<'a>> {
        if update["method"] != "receive" {
            return None;
        }
        let params = &update["params"];
        if params["account"] != self.account || !params["exception"].is_null() {
            return None;
        }
        let env = &params["envelope"];
        let sender = aci(&env["sourceUuid"])?;
        let data = &env["dataMessage"];
        let timestamp = data["timestamp"].as_i64()?;
        let at = u64::try_from(timestamp).ok()?;
        if sender == self.aci
            || env["timestamp"] != timestamp
            || !env["syncMessage"].is_null()
            || !env["editMessage"].is_null()
            || at < since.max(now.saturating_sub(30 * 60_000))
            || at > now + 60_000
            || ["groupInfo", "storyContext", "reaction", "remoteDelete", "sticker", "payment", "pollCreate", "pollVote", "pinMessage"]
                .iter()
                .any(|k| !data[k].is_null())
            || ["contacts", "attachments"].iter().any(|k| data[k].as_array().is_some_and(|v| !v.is_empty()))
            || ["viewOnce", "isEndSession", "isExpirationUpdate", "isProfileKeyUpdate"].iter().any(|k| data[k] == true)
        {
            return None;
        }
        let text = data["message"].as_str()?.trim();
        if text.is_empty() {
            return None;
        }
        let quote = &data["quote"];
        let quoted = if quote.is_null() {
            None
        } else {
            if quote["authorUuid"] != self.aci || !quote["groupId"].is_null() {
                return None;
            }
            Some(quote["id"].as_i64()?)
        };
        Some(Direct { sender, text, timestamp, quoted })
    }
}

pub struct Direct<'a> {
    pub sender: &'a str,
    pub text: &'a str,
    pub timestamp: i64,
    pub quoted: Option<i64>,
}

impl Direct<'_> {
    pub fn pairs(&self, code: &str) -> bool {
        self.quoted.is_none() && self.text.strip_prefix("/pair ") == Some(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pairing_requires_the_current_command_in_an_unquoted_dm() {
        let mut m = Direct { sender: "alice", text: "/pair ABC123", timestamp: 1000, quoted: None };
        assert!(m.pairs("ABC123"));
        assert!(!m.pairs("ABC124"));
        m.quoted = Some(999);
        assert!(!m.pairs("ABC123"));
        m.quoted = None;
        m.text = "please /pair ABC123";
        assert!(!m.pairs("ABC123"));
    }

    #[test]
    fn only_a_fresh_direct_reply_to_this_device_routes() {
        let sender = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let device = Device::parse(&json!({"number":"+123","aci":"bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"})).unwrap();
        let event = json!({"method":"receive","params":{"account":"+123","envelope":{"sourceUuid":sender,"timestamp":1000,
            "dataMessage":{"timestamp":1000,"message":"  how? ","quote":{"id":995,"authorUuid":device.aci}}}}});
        let m = device.direct(&event, 900, 1100).unwrap();
        assert_eq!((m.sender, m.text, m.quoted), (sender, "how?", Some(995)));
        assert!(device.direct(&event, 1001, 1100).is_none());
        assert!(device.direct(&event, 0, 2_000_000).is_none());
        for (key, value) in [
            ("groupInfo", json!({"groupId":"group"})),
            ("attachments", json!([{}])),
            ("storyContext", json!({})),
            ("quote", json!({"authorUuid":sender,"id":995})),
        ] {
            let mut u = event.clone();
            u["params"]["envelope"]["dataMessage"][key] = value;
            assert!(device.direct(&u, 0, 1100).is_none());
        }
        for (key, value) in [
            ("sourceUuid", json!(device.aci)),
            ("editMessage", json!({})),
            ("syncMessage", json!({})),
            ("sourceUuid", json!("display name")),
        ] {
            let mut u = event.clone();
            u["params"]["envelope"][key] = value;
            assert!(device.direct(&u, 0, 1100).is_none());
        }
        let mut u = event;
        u["params"]["account"] = json!("another");
        assert!(device.direct(&u, 0, 1100).is_none());
    }
}
