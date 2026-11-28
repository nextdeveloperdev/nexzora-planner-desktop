//! Public, non-secret settings. Nothing in this binary is a secret: the
//! planner and LMS addresses are public, and the updater key in
//! tauri.conf.json is the *public* Ed25519 verification key.

use url::Url;

/// The only origin the main window may show (and the only remote origin
/// with IPC access, capabilities/default.json).
pub const PROD_PLANNER_URL: &str = "https://plan.nexzora.lk";
/// Default sign-in site; override at build time with `NEXZORA_LMS_URL`.
pub const DEFAULT_LMS_URL: &str = "https://beta.nexzora.lk";
/// Debug builds only: `NEXZORA_DEV_PLANNER_URL=http://localhost:3002`.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub const DEV_PLANNER_URL: &str = "http://localhost:3002";

pub const DEEP_LINK_SCHEME: &str = "nexzora-planner";

pub fn planner_url() -> Url {
    #[cfg(debug_assertions)]
    {
        if let Some(raw) = option_env!("NEXZORA_DEV_PLANNER_URL") {
            if raw.trim_end_matches('/') == DEV_PLANNER_URL {
                return Url::parse(DEV_PLANNER_URL).expect("static URL");
            }
        }
    }
    Url::parse(PROD_PLANNER_URL).expect("static URL")
}

pub fn lms_url() -> Url {
    lms_from(option_env!("NEXZORA_LMS_URL"), cfg!(debug_assertions))
}

/// The LMS origin from the build setting: https only (http://localhost in
/// debug builds), no credentials; anything else falls back to the default.
pub fn lms_from(raw: Option<&str>, allow_local_http: bool) -> Url {
    let fallback = || Url::parse(DEFAULT_LMS_URL).expect("static URL");
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return fallback();
    };
    let Ok(url) = Url::parse(raw) else {
        return fallback();
    };
    let local = matches!(url.host_str(), Some("localhost") | Some("127.0.0.1"));
    let scheme_ok = url.scheme() == "https" || (allow_local_http && url.scheme() == "http" && local);
    if !scheme_ok || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return fallback();
    }
    Url::parse(&url.origin().ascii_serialization()).unwrap_or_else(|_| fallback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_planner_is_production() {
        if !cfg!(debug_assertions) || option_env!("NEXZORA_DEV_PLANNER_URL").is_none() {
            assert_eq!(planner_url().as_str(), "https://plan.nexzora.lk/");
        }
    }

    #[test]
    fn lms_defaults_and_validation() {
        assert_eq!(lms_from(None, false).as_str(), "https://beta.nexzora.lk/");
        assert_eq!(lms_from(Some(""), false).as_str(), "https://beta.nexzora.lk/");
        assert_eq!(lms_from(Some("https://nexzora.lk/some/path?x=1"), false).as_str(), "https://nexzora.lk/");
        assert_eq!(lms_from(Some("http://nexzora.lk"), false).as_str(), "https://beta.nexzora.lk/");
        assert_eq!(lms_from(Some("javascript:alert(1)"), false).as_str(), "https://beta.nexzora.lk/");
        assert_eq!(lms_from(Some("https://user:pw@nexzora.lk"), false).as_str(), "https://beta.nexzora.lk/");
        assert_eq!(lms_from(Some("http://localhost:3000"), true).as_str(), "http://localhost:3000/");
        assert_eq!(lms_from(Some("http://localhost:3000"), false).as_str(), "https://beta.nexzora.lk/");
    }
}
