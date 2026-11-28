//! `nexzora-planner://auth?code=…&state=…` (sent by nexzora.lk's
//! /auth/desktop-return page). Anything that is not exactly this shape is
//! dropped: other hosts or paths, user info, ports, fragments, extra or
//! repeated parameters, values outside the API's character set and length.

use url::Url;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::config::DEEP_LINK_SCHEME;

const MAX_URL_LEN: usize = 1024;

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct AuthCallback {
    pub code: String,
    pub state: String,
}

fn token_ok(value: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn parse_auth_callback(raw: &str) -> Option<AuthCallback> {
    if raw.len() > MAX_URL_LEN || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if url.scheme() != DEEP_LINK_SCHEME
        || url.host_str() != Some("auth")
        || !(url.path().is_empty() || url.path() == "/")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() {
            "code" => &mut code,
            "state" => &mut state,
            _ => return None,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(value.into_owned());
    }
    let mut code = code?;
    let mut state = state?;
    if !token_ok(&code, 32, 128) || !token_ok(&state, 16, 128) {
        code.zeroize();
        state.zeroize();
        return None;
    }
    Some(AuthCallback { code, state })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "w_PtHLk6kaWu58Zwk6Px-b_r9g72uKM3_B45ec8fZ5Q";
    const STATE: &str = "af0ifjsldkj-_12345";

    fn link(query: &str) -> String {
        format!("nexzora-planner://auth?{query}")
    }

    #[test]
    fn accepts_the_real_callback() {
        let cb = parse_auth_callback(&link(&format!("code={CODE}&state={STATE}"))).expect("valid");
        assert_eq!(cb.code, CODE);
        assert_eq!(cb.state, STATE);
        assert!(parse_auth_callback(&format!("nexzora-planner://auth/?state={STATE}&code={CODE}")).is_some());
    }

    #[test]
    fn rejects_injection_and_lookalikes() {
        let ok = format!("code={CODE}&state={STATE}");
        let bad = [
            format!("javascript:alert(1)//{ok}"),
            format!("https://plan.nexzora.lk/auth?{ok}"),
            format!("nexzora-planner://evil?{ok}"),
            format!("nexzora-planner://auth.evil.com?{ok}"),
            format!("nexzora-planner://auth/x?{ok}"),
            format!("nexzora-planner://user@auth?{ok}"),
            format!("nexzora-planner://auth:8080?{ok}"),
            format!("nexzora-planner://auth?{ok}#frag"),
            link(&format!("{ok}&next=https://evil.com")),
            link(&format!("{ok}&code={CODE}")),
            link(&format!("code={CODE}")),
            link(&format!("state={STATE}")),
            link(&format!("code=short&state={STATE}")),
            link(&format!("code={CODE}%3Cscript%3E&state={STATE}")),
            link(&format!("code={CODE}+x&state={STATE}")),
            link(&format!("code={CODE}&state=tooshort")),
            link(&format!("code={CODE}&state={STATE}%0D%0Ainjected")),
            format!("{} ", link(&ok)),
            format!("nexzora-planner://auth?code={CODE}\n&state={STATE}"),
            link(&format!("code={}&state={STATE}", "a".repeat(129))),
            format!("{}&x={}", link(&ok), "a".repeat(1100)),
        ];
        for raw in bad {
            assert!(parse_auth_callback(&raw).is_none(), "should refuse: {raw}");
        }
    }
}
