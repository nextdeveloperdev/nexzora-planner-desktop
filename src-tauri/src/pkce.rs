//! System-browser sign-in (RFC 8252) with PKCE S256 (RFC 7636).
//!
//! The verifier and state live only in this process's memory, inside
//! `AuthSlots` (behind a Mutex in `AppState`): never on disk, in the
//! registry, or in logs. Every secret-holding type zeroizes its memory when
//! dropped, and every slot is single use (`Option::take`).

use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use url::Url;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::deeplink::AuthCallback;

/// A browser sign-in may take this long (Google + 2FA), like the site's own
/// 15-minute handoff entry.
pub const PKCE_TTL: Duration = Duration::from_secs(15 * 60);
/// The API burns the code after 60 s; keep the exchange a little longer so
/// a slow page load still gets the real error from the API.
pub const EXCHANGE_TTL: Duration = Duration::from_secs(120);

const VERIFIER_BYTES: usize = 64; // -> 86 base64url characters (43..=128)
const STATE_BYTES: usize = 32; // -> 43 characters

/// `n` bytes from the OS CSPRNG, as base64url without padding.
pub fn random_b64url(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    getrandom::getrandom(&mut bytes).expect("the operating system's random number generator failed");
    let encoded = URL_SAFE_NO_PAD.encode(&bytes);
    bytes.zeroize();
    encoded
}

/// code_challenge = BASE64URL(SHA256(ASCII(code_verifier))).
pub fn challenge_s256(code_verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()))
}

/// Constant-time comparison (a different length is simply "not equal").
pub fn ct_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// `${lms}/login?desktop=1&challenge=…&state=…` (nexzora-frontend reads it).
pub fn login_url(lms: &Url, challenge: &str, state: &str) -> Url {
    let mut url = lms.join("/login").unwrap_or_else(|_| lms.clone());
    url.set_query(None);
    url.set_fragment(None);
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("desktop", "1");
        query.append_pair("challenge", challenge);
        query.append_pair("state", state);
    }
    url
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct PendingPkce {
    pub code_verifier: String,
    pub state: String,
    #[zeroize(skip)]
    pub created_at: Instant,
}

/// What the planner page may read exactly once (`consume_pending_auth`).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct PendingAuthExchange {
    pub code: String,
    pub code_verifier: String,
    pub state: String,
    #[zeroize(skip)]
    pub created_at: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallbackError {
    /// No sign-in was started here, or it expired.
    NoPendingLogin,
    /// The state does not match (a forged or stale link). The pending login
    /// is kept, so a forged link cannot cancel a real sign-in.
    StateMismatch,
}

#[derive(Default)]
pub struct AuthSlots {
    pending: Option<PendingPkce>,
    exchange: Option<PendingAuthExchange>,
}

impl AuthSlots {
    fn expire(&mut self, now: Instant) {
        if self.pending.as_ref().is_some_and(|p| now.saturating_duration_since(p.created_at) > PKCE_TTL) {
            self.pending = None; // dropped = zeroized
        }
        if self.exchange.as_ref().is_some_and(|e| now.saturating_duration_since(e.created_at) > EXCHANGE_TTL) {
            self.exchange = None;
        }
    }

    /// Starts (or, while it is still fresh, repeats) a browser sign-in.
    /// Returns (code_challenge, state) for the login URL. Reusing a fresh
    /// one means "Open the browser again" keeps every open tab valid.
    pub fn begin(&mut self, now: Instant) -> (String, String) {
        self.expire(now);
        if self.pending.is_none() {
            self.pending = Some(PendingPkce {
                code_verifier: random_b64url(VERIFIER_BYTES),
                state: random_b64url(STATE_BYTES),
                created_at: now,
            });
        }
        let pending = self.pending.as_ref().expect("set above");
        (challenge_s256(&pending.code_verifier), pending.state.clone())
    }

    /// A validated `nexzora-planner://auth` callback: on a constant-time
    /// state match the PKCE slot is consumed (zeroized) and the exchange
    /// slot is filled for the page.
    pub fn accept_callback(&mut self, callback: &AuthCallback, now: Instant) -> Result<(), CallbackError> {
        self.expire(now);
        let Some(pending) = self.pending.as_ref() else {
            return Err(CallbackError::NoPendingLogin);
        };
        if !ct_eq(&callback.state, &pending.state) {
            return Err(CallbackError::StateMismatch);
        }
        let pending = self.pending.take().expect("checked above");
        self.exchange = Some(PendingAuthExchange {
            code: callback.code.clone(),
            code_verifier: pending.code_verifier.clone(),
            state: pending.state.clone(),
            created_at: now,
        });
        drop(pending);
        Ok(())
    }

    /// Single use: the second call returns None.
    pub fn consume(&mut self, now: Instant) -> Option<PendingAuthExchange> {
        self.expire(now);
        self.exchange.take()
    }

    #[cfg(test)]
    fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callback(code: &str, state: &str) -> AuthCallback {
        AuthCallback { code: code.to_string(), state: state.to_string() }
    }

    const CODE: &str = "w_PtHLk6kaWu58Zwk6Px-b_r9g72uKM3_B45ec8fZ5Q";

    #[test]
    fn rfc7636_appendix_b_vector() {
        assert_eq!(
            challenge_s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_values_have_the_right_shape() {
        let verifier = random_b64url(VERIFIER_BYTES);
        let state = random_b64url(STATE_BYTES);
        assert_eq!(verifier.len(), 86);
        assert_eq!(state.len(), 43);
        let ok = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        assert!(ok(&verifier) && ok(&state));
        assert_ne!(random_b64url(32), random_b64url(32));
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq("abcdefghijklmnop", "abcdefghijklmnop"));
        assert!(!ct_eq("abcdefghijklmnop", "abcdefghijklmnoq"));
        assert!(!ct_eq("abcdefghijklmnop", "abcdefghijklmno"));
        assert!(!ct_eq("", "a"));
    }

    #[test]
    fn login_url_shape() {
        let lms = Url::parse("https://beta.nexzora.lk/").unwrap();
        let url = login_url(&lms, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", "af0ifjsldkj-_12345");
        assert_eq!(
            url.as_str(),
            "https://beta.nexzora.lk/login?desktop=1&challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&state=af0ifjsldkj-_12345"
        );
    }

    #[test]
    fn begin_reuses_a_fresh_login_and_renews_an_expired_one() {
        let mut slots = AuthSlots::default();
        let t0 = Instant::now();
        let (c1, s1) = slots.begin(t0);
        let (c2, s2) = slots.begin(t0 + Duration::from_secs(60));
        assert_eq!((c1.clone(), s1.clone()), (c2, s2));
        let (c3, s3) = slots.begin(t0 + PKCE_TTL + Duration::from_secs(1));
        assert_ne!(c1, c3);
        assert_ne!(s1, s3);
    }

    #[test]
    fn wrong_state_is_refused_and_keeps_the_real_login() {
        let mut slots = AuthSlots::default();
        let t0 = Instant::now();
        let (_, state) = slots.begin(t0);
        let forged = random_b64url(STATE_BYTES);
        assert_eq!(slots.accept_callback(&callback(CODE, &forged), t0), Err(CallbackError::StateMismatch));
        assert!(slots.has_pending());
        assert!(slots.consume(t0).is_none());
        assert_eq!(slots.accept_callback(&callback(CODE, &state), t0), Ok(()));
    }

    #[test]
    fn single_use_consume() {
        let mut slots = AuthSlots::default();
        let t0 = Instant::now();
        let (challenge, state) = slots.begin(t0);
        slots.accept_callback(&callback(CODE, &state), t0).unwrap();
        assert!(!slots.has_pending(), "the PKCE slot is consumed");
        let first = slots.consume(t0).expect("first read");
        assert_eq!(first.code, CODE);
        assert_eq!(first.state, state);
        assert_eq!(challenge_s256(&first.code_verifier), challenge);
        assert!(slots.consume(t0).is_none(), "second read is empty");
        // The same callback cannot be replayed into a new exchange.
        assert_eq!(slots.accept_callback(&callback(CODE, &state), t0), Err(CallbackError::NoPendingLogin));
    }

    #[test]
    fn callback_without_login_or_after_expiry() {
        let mut slots = AuthSlots::default();
        let t0 = Instant::now();
        assert_eq!(slots.accept_callback(&callback(CODE, "af0ifjsldkj-_12345"), t0), Err(CallbackError::NoPendingLogin));
        let (_, state) = slots.begin(t0);
        let late = t0 + PKCE_TTL + Duration::from_secs(1);
        assert_eq!(slots.accept_callback(&callback(CODE, &state), late), Err(CallbackError::NoPendingLogin));
    }

    #[test]
    fn exchange_expires() {
        let mut slots = AuthSlots::default();
        let t0 = Instant::now();
        let (_, state) = slots.begin(t0);
        slots.accept_callback(&callback(CODE, &state), t0).unwrap();
        assert!(slots.consume(t0 + EXCHANGE_TTL + Duration::from_secs(1)).is_none());
    }

    #[test]
    fn zeroize_clears_secrets() {
        let mut pending = PendingPkce {
            code_verifier: random_b64url(VERIFIER_BYTES),
            state: random_b64url(STATE_BYTES),
            created_at: Instant::now(),
        };
        pending.zeroize();
        assert!(pending.code_verifier.is_empty() && pending.state.is_empty());

        let mut exchange = PendingAuthExchange {
            code: CODE.to_string(),
            code_verifier: random_b64url(VERIFIER_BYTES),
            state: random_b64url(STATE_BYTES),
            created_at: Instant::now(),
        };
        exchange.zeroize();
        assert!(exchange.code.is_empty() && exchange.code_verifier.is_empty() && exchange.state.is_empty());
    }
}
