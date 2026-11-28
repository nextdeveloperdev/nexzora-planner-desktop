//! Where the main window may go, and what may be handed to the system
//! browser. The main window shows exactly one origin (the planner); links
//! to Nexzora sites open in the default browser; everything else is
//! blocked.

use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub enum Navigation {
    Allow,
    OpenExternal(Url),
    Block,
}

fn no_credentials(url: &Url) -> bool {
    url.username().is_empty() && url.password().is_none()
}

fn is_nexzora_site(url: &Url, lms: &Url) -> bool {
    if url.origin() == lms.origin() {
        return true;
    }
    url.port().is_none() && matches!(url.host_str(), Some(host) if host == "nexzora.lk" || host.ends_with(".nexzora.lk"))
}

pub fn navigation_decision(target: &Url, planner: &Url, lms: &Url) -> Navigation {
    if target.origin() == planner.origin() && no_credentials(target) {
        return Navigation::Allow;
    }
    if target.scheme() == "https" && no_credentials(target) && is_nexzora_site(target, lms) {
        return Navigation::OpenExternal(target.clone());
    }
    Navigation::Block
}

const MAX_EXTERNAL_LEN: usize = 2048;

/// `openExternal(url)` from the page: https only, a host, no credentials,
/// no white space or control characters, at most 2048 characters.
pub fn external_url(raw: &str) -> Option<Url> {
    if raw.is_empty() || raw.len() > MAX_EXTERNAL_LEN || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https" || !no_credentials(&url) {
        return None;
    }
    match url.host_str() {
        Some(host) if !host.is_empty() => Some(url),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn planner() -> Url {
        u("https://plan.nexzora.lk")
    }

    fn lms() -> Url {
        u("https://beta.nexzora.lk")
    }

    #[test]
    fn planner_pages_are_allowed() {
        for s in ["https://plan.nexzora.lk/", "https://plan.nexzora.lk/week?view=month", "https://plan.nexzora.lk:443/focus#x"] {
            assert_eq!(navigation_decision(&u(s), &planner(), &lms()), Navigation::Allow, "{s}");
        }
    }

    #[test]
    fn nexzora_links_open_in_the_browser() {
        for s in ["https://nexzora.lk/student/exams/1", "https://beta.nexzora.lk/login", "https://api.nexzora.lk/health"] {
            assert_eq!(navigation_decision(&u(s), &planner(), &lms()), Navigation::OpenExternal(u(s)), "{s}");
        }
    }

    #[test]
    fn everything_else_is_blocked() {
        for s in [
            "https://plan.nexzora.lk.evil.com/",
            "https://evilnexzora.lk/",
            "https://nexzora.lk.evil.com/",
            "http://plan.nexzora.lk/",
            "http://nexzora.lk/",
            "https://user:pw@plan.nexzora.lk/",
            "https://user@nexzora.lk/",
            "https://plan.nexzora.lk:8443/",
            "https://google.com/",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "data:text/html,<script>alert(1)</script>",
            "about:blank",
            "http://tauri.localhost/offline.html",
            "tauri://localhost/mini-focus.html",
            "ms-settings:privacy",
        ] {
            assert_eq!(navigation_decision(&u(s), &planner(), &lms()), Navigation::Block, "{s}");
        }
    }

    #[test]
    fn open_external_accepts_https_only() {
        assert_eq!(external_url("https://nexzora.lk/a?b=1").map(|x| x.to_string()), Some("https://nexzora.lk/a?b=1".into()));
        assert!(external_url("https://www.youtube.com/watch?v=x").is_some());
        for s in [
            "",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "cmd:calc",
            "ms-settings:privacy",
            "http://nexzora.lk",
            "https://user:pass@nexzora.lk",
            "https://",
            "https:// nexzora.lk",
            "https://nexzora.lk/\r\nx",
            "\\\\server\\share",
            "nexzora-planner://auth?code=x",
        ] {
            assert!(external_url(s).is_none(), "should refuse: {s:?}");
        }
        assert!(external_url(&format!("https://nexzora.lk/{}", "a".repeat(2100))).is_none());
    }
}
