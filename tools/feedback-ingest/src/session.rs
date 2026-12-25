use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::http::Request;

const COOKIE: &str = "deviceout_session";
const TTL: Duration = Duration::from_secs(30 * 86_400);

#[derive(Debug, Default)]
pub struct Sessions(HashMap<String, Instant>);

impl Sessions {
    pub fn open(&mut self) -> Option<String> {
        self.0.retain(|_, opened| opened.elapsed() < TTL);
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).ok()?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.0.insert(token.clone(), Instant::now());
        Some(token)
    }

    pub fn holds(&self, req: &Request) -> bool {
        token_of(req)
            .and_then(|token| self.0.get(token))
            .is_some_and(|opened| opened.elapsed() < TTL)
    }

    pub fn close(&mut self, req: &Request) {
        if let Some(token) = token_of(req) {
            self.0.remove(token);
        }
    }
}

pub fn cookie(token: &str, path: &str) -> String {
    format!(
        "{COOKIE}={token}; Path={path}; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
        TTL.as_secs()
    )
}

pub fn expired_cookie(path: &str) -> String {
    format!("{COOKIE}=; Path={path}; Max-Age=0; HttpOnly; Secure; SameSite=Lax")
}

fn token_of(req: &Request) -> Option<&str> {
    req.header("Cookie")?
        .split(';')
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}
