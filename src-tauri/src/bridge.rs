//! Builds the initialization script that defines the frozen
//! `window.__NEXZORA_DESKTOP__` (src/bridge.js) for the main window.

use url::Url;

const TEMPLATE: &str = include_str!("bridge.js");

/// Every member the planner's `asDesktopBridge` requires
/// (nexzora-planner/src/lib/desktop-bridge.ts); one missing = the whole
/// bridge is ignored there.
pub const BRIDGE_MEMBERS: &[&str] = &[
    "version",
    "platform",
    "startDesktopLogin",
    "consumePendingAuth",
    "onAuthReady",
    "onQuickAdd",
    "onOpenFocus",
    "syncFocusState",
    "setMiniFocusVisible",
    "onMiniFocusAction",
    "notify",
    "getAutostart",
    "setAutostart",
    "checkForUpdate",
    "installUpdate",
    "openExternal",
];

fn js_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

pub fn script(planner: &Url, version: &str, block_devtools: bool) -> String {
    TEMPLATE
        .replace("__NZ_PLANNER_ORIGIN__", &js_string(&planner.origin().ascii_serialization()))
        .replace("__NZ_VERSION__", &js_string(version))
        .replace("__NZ_BLOCK_DEVTOOLS__", if block_devtools { "true" } else { "false" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_has_every_member_and_no_placeholder() {
        let js = script(&Url::parse("https://plan.nexzora.lk").unwrap(), "1.0.0", true);
        for member in BRIDGE_MEMBERS {
            assert!(js.contains(&format!("{member}:")), "missing {member}");
        }
        assert!(!js.contains("__NZ_"), "placeholder left");
        assert!(js.contains(r#"const PLANNER_ORIGIN = "https://plan.nexzora.lk";"#));
        assert!(js.contains("const BLOCK_DEVTOOLS = true;"));
        assert!(js.contains("Object.freeze(bridge)"));
    }

    #[test]
    fn version_is_escaped() {
        let js = script(&Url::parse("https://plan.nexzora.lk").unwrap(), "1.0.0\";alert(1);//", false);
        assert!(js.contains(r#"const VERSION = "1.0.0\";alert(1);//";"#));
    }
}
