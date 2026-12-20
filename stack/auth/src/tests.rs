use crate::bearer::{self, Error, Refused as BearerRefused};
use crate::password::{self, Refused, MIN_ITERATIONS};
use crate::token::{self, Failure, IssueError, KeyError, Keys, Policy};
use crypto::hmac_sha256;
use http::request::Request;
use json::Value;
use session::base64url;

// ---- password ----

const SALT: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// From Python: `hashlib.pbkdf2_hmac("sha256", b"correct horse", bytes(range(16)), 10000, 32)`.
const STORED: &str = "$pbkdf2-sha256$i=10000$AAECAwQFBgcICQoLDA0ODw$5RUHDgNTp9sBOWGYS4e6u57cz_Sq3_TQgaDP_8MW6L8";

#[test]
fn a_hash_is_the_text_python_writes_for_the_same_inputs() {
    assert_eq!(password::hash(b"correct horse", &SALT, MIN_ITERATIONS).unwrap(), STORED);
}

#[test]
fn the_right_password_verifies_and_any_other_does_not() {
    assert_eq!(password::verify(b"correct horse", STORED, 1_000_000), Ok(true));
    for wrong in [&b"correct hors"[..], b"correct horsf", b"Correct horse", b"", b"correct horse "] {
        assert_eq!(password::verify(wrong, STORED, 1_000_000), Ok(false), "{wrong:?}");
    }
}

#[test]
fn changing_any_bit_of_the_stored_hash_fails_the_password() {
    let hash = base64url::decode(STORED.rsplit('$').next().unwrap()).unwrap();
    for i in 0..hash.len() * 8 {
        let mut bad = hash.clone();
        bad[i / 8] ^= 1 << (i % 8);
        let stored = format!("{}${}", STORED.rsplit_once('$').unwrap().0, base64url::encode(&bad));
        assert_eq!(password::verify(b"correct horse", &stored, 1_000_000), Ok(false), "bit {i}");
    }
}

#[test]
fn hash_refuses_weak_iterations_bad_salts_and_huge_passwords() {
    assert_eq!(password::hash(b"pw", &SALT, MIN_ITERATIONS - 1), Err(Refused::Iterations));
    assert_eq!(password::hash(b"pw", &SALT[..15], MIN_ITERATIONS), Err(Refused::Salt));
    assert_eq!(password::hash(b"pw", &[0u8; 65], MIN_ITERATIONS), Err(Refused::Salt));
    assert!(password::hash(b"pw", &[0u8; 64], MIN_ITERATIONS).is_ok());
    assert_eq!(password::hash(&[b'a'; 4097], &SALT, MIN_ITERATIONS), Err(Refused::Password));
    // A password too long to hash is never one that matches.
    assert_eq!(password::verify(&[b'a'; 4097], STORED, 1_000_000), Ok(false));
}

#[test]
fn verify_refuses_any_text_hash_did_not_write() {
    let (head, hash) = STORED.rsplit_once('$').unwrap();
    let bad = [
        "".to_string(),
        "correct horse".to_string(),
        STORED.replace("pbkdf2-sha256", "pbkdf2-sha512"),
        STORED.replace("i=10000", "i=010000"),
        STORED.replace("i=10000", "i=+10000"),
        STORED.replace("i=10000", "i="),
        STORED.replace("i=10000", "i=9999"),
        STORED.replace("i=10000", "i=99999999999"),
        format!("{STORED}$"),
        format!("{head}${hash}="),
        format!("{head}${}", &hash[..hash.len() - 1]),
        STORED.replace("AAECAwQFBgcICQoLDA0ODw", "AAECAwQFBgcICQoLDA0O"),
        STORED.replace("AAECAwQFBgcICQoLDA0ODw", "AAECAwQFBgcICQoLDA0ODx"),
    ];
    for stored in &bad {
        assert_eq!(password::verify(b"correct horse", stored, 1_000_000), Err(Refused::Malformed), "{stored}");
    }
}

#[test]
fn a_stored_count_above_the_limit_is_refused_not_computed() {
    assert_eq!(password::verify(b"correct horse", STORED, 9_999), Err(Refused::Iterations));
    let huge = STORED.replace("i=10000", "i=4000000000");
    assert_eq!(password::verify(b"correct horse", &huge, 1_000_000), Err(Refused::Iterations));
}

#[test]
fn needs_rehash_when_the_count_is_below_the_wanted_one() {
    assert_eq!(password::needs_rehash(STORED, 10_000), Ok(false));
    assert_eq!(password::needs_rehash(STORED, 10_001), Ok(true));
    assert_eq!(password::needs_rehash("x", 10_001), Err(Refused::Malformed));
}

// ---- bearer ----

fn request(fields: &[(&str, &str)]) -> Request {
    Request {
        method: "GET".to_string(),
        path: "/".to_string(),
        query: None,
        version: (1, 1),
        headers: fields.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
    }
}

#[test]
fn a_bearer_token_is_read_in_any_case_of_the_scheme() {
    for (value, token) in [
        ("Bearer mF_9.B5f-4.1JqM", "mF_9.B5f-4.1JqM"),
        ("bearer abc", "abc"),
        ("BEARER   a+b/c~d==", "a+b/c~d=="),
    ] {
        assert_eq!(bearer::token(&request(&[("Host", "x"), ("authorization", value)])), Ok(token), "{value}");
    }
}

#[test]
fn anything_but_one_bearer_token_is_missing_or_malformed() {
    assert_eq!(bearer::token(&request(&[("Host", "x")])), Err(BearerRefused::Missing));
    let malformed = [
        "Basic dXNlcjpwYXNz",
        "Bearer",
        "Bearer ",
        "Bearer ==",
        "Bearer a=b",
        "Bearer a b",
        "Bearer a,b",
        "Bearer\ta",
        "Bearer \"a\"",
        "Bearerabc",
    ];
    for value in malformed {
        assert_eq!(bearer::token(&request(&[("Authorization", value)])), Err(BearerRefused::Malformed), "{value}");
    }
    let long = format!("Bearer {}", "a".repeat(8193));
    assert_eq!(bearer::token(&request(&[("Authorization", &long)])), Err(BearerRefused::Malformed));
    let two = request(&[("Authorization", "Bearer a"), ("AUTHORIZATION", "Bearer b")]);
    assert_eq!(bearer::token(&two), Err(BearerRefused::Malformed));
}

#[test]
fn the_challenge_names_the_realm_and_the_error_with_its_status() {
    let challenge = |r: &http::response::Response| {
        r.headers().iter().find(|(n, _)| n.eq_ignore_ascii_case("www-authenticate")).map(|(_, v)| v.clone())
    };
    let plain = bearer::unauthorized("api", None).unwrap();
    assert_eq!(plain.status, 401);
    assert_eq!(challenge(&plain).as_deref(), Some("Bearer realm=\"api\""));
    for (error, status, code) in [
        (Error::InvalidRequest, 400, "invalid_request"),
        (Error::InvalidToken, 401, "invalid_token"),
        (Error::InsufficientScope, 403, "insufficient_scope"),
    ] {
        let r = bearer::unauthorized("my api", Some(error)).unwrap();
        assert_eq!(r.status, status);
        assert_eq!(challenge(&r), Some(format!("Bearer realm=\"my api\", error=\"{code}\"")));
    }
    for realm in ["a\"b", "a\\b", "a\r\nX: y", "caf\u{e9}"] {
        assert!(bearer::unauthorized(realm, None).is_none(), "{realm:?}");
    }
}

// ---- token ----

const KEY_A: &[u8] = b"0123456789abcdef0123456789abcdef";
const KEY_B: &[u8] = b"fedcba9876543210fedcba9876543210";

fn keys(list: &[&[u8]]) -> Keys {
    Keys::new(list).unwrap()
}

/// A token with any header and claims, signed with `key`.
fn forge(key: &[u8], header: &str, claims: &str) -> String {
    let signed = format!("{}.{}", base64url::encode(header.as_bytes()), base64url::encode(claims.as_bytes()));
    format!("{signed}.{}", base64url::encode(&hmac_sha256(key, signed.as_bytes())))
}

#[test]
fn the_hs256_example_of_rfc_7515_verifies() {
    // RFC 7515, appendix A.1: the header and claims hold CR LF and spaces.
    let key = base64url::decode("AyM1SysPpbyDfgZld3umj1qzKObwVMkoqQ-EstJQLr_T-1qS0gZH75aKtMN3Yj0iPS4hcgUuTwjAzZr1Z9CAow").unwrap();
    let jws = "eyJ0eXAiOiJKV1QiLA0KICJhbGciOiJIUzI1NiJ9.\
               eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ.\
               dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let keys = keys(&[&key]);
    let claims = token::verify(&keys, jws, 1_300_000_000, &Policy::new()).unwrap();
    assert_eq!(claims.get("iss").and_then(Value::as_str), Some("joe"));
    assert_eq!(claims.get("http://example.com/is_root"), Some(&Value::Bool(true)));
    // exp is 1300819380; 30 s of leeway.
    assert!(token::verify(&keys, jws, 1_300_819_409, &Policy::new()).is_ok());
    assert_eq!(token::verify(&keys, jws, 1_300_819_410, &Policy::new()), Err(Failure::Expired));
}

#[test]
fn an_issued_token_carries_its_claims_iat_and_exp() {
    let keys = keys(&[KEY_A]);
    let jwt = token::issue(&keys, &[("sub", Value::String("42".into()))], 1000, 3600).unwrap();
    assert!(jwt.starts_with("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9."), "{jwt}");
    let claims = token::verify(&keys, &jwt, 1000, &Policy::new()).unwrap();
    assert_eq!(
        claims,
        Value::Object(vec![
            ("sub".into(), Value::String("42".into())),
            ("iat".into(), Value::Number(1000.0)),
            ("exp".into(), Value::Number(4600.0)),
        ])
    );
    let strict = Policy { leeway: 0, audience: None };
    assert!(token::verify(&keys, &jwt, 4599, &strict).is_ok());
    assert_eq!(token::verify(&keys, &jwt, 4600, &strict), Err(Failure::Expired));
}

#[test]
fn an_old_key_still_verifies_and_an_unknown_key_does_not() {
    let old = token::issue(&keys(&[KEY_B]), &[], 0, 60).unwrap();
    assert!(token::verify(&keys(&[KEY_A, KEY_B]), &old, 0, &Policy::new()).is_ok());
    assert_eq!(token::verify(&keys(&[KEY_A]), &old, 0, &Policy::new()), Err(Failure::Invalid));
    // A new token is signed with the first key only.
    let new = token::issue(&keys(&[KEY_A, KEY_B]), &[], 0, 60).unwrap();
    assert_eq!(token::verify(&keys(&[KEY_B]), &new, 0, &Policy::new()), Err(Failure::Invalid));
}

#[test]
fn changing_any_character_of_a_token_makes_it_invalid() {
    let keys = keys(&[KEY_A]);
    let jwt = token::issue(&keys, &[("sub", Value::String("u".into()))], 0, 60).unwrap();
    for i in 0..jwt.len() {
        let mut bytes = jwt.clone().into_bytes();
        bytes[i] = if bytes[i] == b'A' { b'B' } else { b'A' };
        let bad = String::from_utf8(bytes).unwrap();
        assert_eq!(token::verify(&keys, &bad, 0, &Policy::new()), Err(Failure::Invalid), "at {i}");
    }
}

#[test]
fn only_hs256_is_taken_even_with_a_good_mac() {
    let keys = keys(&[KEY_A]);
    let claims = r#"{"sub":"u"}"#;
    assert!(token::verify(&keys, &forge(KEY_A, r#"{"alg":"HS256"}"#, claims), 0, &Policy::new()).is_ok());
    assert!(token::verify(&keys, &forge(KEY_A, r#"{"alg":"HS256","typ":"jwt"}"#, claims), 0, &Policy::new()).is_ok());
    for header in [
        r#"{"alg":"none"}"#,
        r#"{"alg":"HS512"}"#,
        r#"{"alg":"hs256"}"#,
        r#"{"typ":"JWT"}"#,
        r#"{"alg":"HS256","typ":"JOSE+JSON"}"#,
        r#"{"alg":"HS256","crit":["exp"]}"#,
        r#"["HS256"]"#,
        "not json",
    ] {
        assert_eq!(token::verify(&keys, &forge(KEY_A, header, claims), 0, &Policy::new()), Err(Failure::Invalid), "{header}");
    }
    // An unsigned token in the form of RFC 7519, section 6.1.
    let unsigned = format!("{}.{}.", base64url::encode(br#"{"alg":"none"}"#), base64url::encode(claims.as_bytes()));
    assert_eq!(token::verify(&keys, &unsigned, 0, &Policy::new()), Err(Failure::Invalid));
}

#[test]
fn expired_is_told_only_when_the_signature_is_good() {
    let expired = forge(KEY_B, r#"{"alg":"HS256"}"#, r#"{"exp":10}"#);
    assert_eq!(token::verify(&keys(&[KEY_B]), &expired, 100, &Policy::new()), Err(Failure::Expired));
    assert_eq!(token::verify(&keys(&[KEY_A]), &expired, 100, &Policy::new()), Err(Failure::Invalid));
}

#[test]
fn claims_are_objects_and_times_are_whole_seconds() {
    let keys = keys(&[KEY_A]);
    let header = r#"{"alg":"HS256"}"#;
    for claims in [r#"[1]"#, r#""s""#, r#"{"exp":1.5}"#, r#"{"exp":-1}"#, r#"{"exp":"9"}"#, r#"{"nbf":null}"#, r#"{"exp":9007199254740992}"#] {
        assert_eq!(token::verify(&keys, &forge(KEY_A, header, claims), 0, &Policy::new()), Err(Failure::Invalid), "{claims}");
    }
    assert!(token::verify(&keys, &forge(KEY_A, header, r#"{"exp":9007199254740991}"#), 0, &Policy::new()).is_ok());
}

#[test]
fn not_before_waits_for_the_leeway() {
    let keys = keys(&[KEY_A]);
    let jwt = forge(KEY_A, r#"{"alg":"HS256"}"#, r#"{"nbf":1000}"#);
    assert_eq!(token::verify(&keys, &jwt, 969, &Policy::new()), Err(Failure::Invalid));
    assert!(token::verify(&keys, &jwt, 970, &Policy::new()).is_ok());
    let strict = Policy { leeway: 0, audience: None };
    assert_eq!(token::verify(&keys, &jwt, 999, &strict), Err(Failure::Invalid));
    assert!(token::verify(&keys, &jwt, 1000, &strict).is_ok());
}

#[test]
fn a_named_audience_must_be_in_aud() {
    let keys = keys(&[KEY_A]);
    let header = r#"{"alg":"HS256"}"#;
    let want = Policy { leeway: 30, audience: Some("api") };
    assert!(token::verify(&keys, &forge(KEY_A, header, r#"{"aud":"api"}"#), 0, &want).is_ok());
    assert!(token::verify(&keys, &forge(KEY_A, header, r#"{"aud":["web","api"]}"#), 0, &want).is_ok());
    for claims in [r#"{}"#, r#"{"aud":"web"}"#, r#"{"aud":["web"]}"#, r#"{"aud":"API"}"#] {
        assert_eq!(token::verify(&keys, &forge(KEY_A, header, claims), 0, &want), Err(Failure::Invalid), "{claims}");
    }
    // With no audience named, aud is not looked at.
    assert!(token::verify(&keys, &forge(KEY_A, header, r#"{"aud":"web"}"#), 0, &Policy::new()).is_ok());
}

#[test]
fn every_token_issue_gives_is_one_verify_and_bearer_take() {
    let keys = keys(&[KEY_A]);
    let (mut fitted, mut refused) = (0, 0);
    // Claims around the size where the token reaches MAX_TOKEN bytes.
    for n in 6_000..6_100 {
        match token::issue(&keys, &[("data", Value::String("x".repeat(n)))], 0, 60) {
            Ok(jwt) => {
                fitted += 1;
                assert!(jwt.len() <= token::MAX_TOKEN, "{n}: {} bytes", jwt.len());
                assert!(token::verify(&keys, &jwt, 0, &Policy::new()).is_ok(), "{n}: {} bytes", jwt.len());
                let value = format!("Bearer {jwt}");
                assert_eq!(bearer::token(&request(&[("Host", "x"), ("Authorization", &value)])), Ok(jwt.as_str()), "{n}");
            }
            Err(e) => {
                refused += 1;
                assert_eq!(e, IssueError::TooLong, "{n}");
            }
        }
    }
    assert!(fitted > 0 && refused > 0, "the sizes tried must straddle the limit: {fitted} fitted, {refused} refused");
}

#[test]
fn issue_refuses_its_own_claims_twice_names_and_times_past_the_limit() {
    let keys = keys(&[KEY_A]);
    assert_eq!(token::issue(&keys, &[("exp", Value::Null)], 0, 1), Err(IssueError::Claim));
    assert_eq!(token::issue(&keys, &[("iat", Value::Null)], 0, 1), Err(IssueError::Claim));
    assert_eq!(token::issue(&keys, &[("a", Value::Null), ("a", Value::Null)], 0, 1), Err(IssueError::Claim));
    assert_eq!(token::issue(&keys, &[], token::MAX_TIME, 1), Err(IssueError::Time));
    assert_eq!(token::issue(&keys, &[], u64::MAX, 1), Err(IssueError::Time));
    assert!(token::issue(&keys, &[], token::MAX_TIME - 1, 1).is_ok());
}

#[test]
fn keys_are_long_enough_few_enough_and_never_printed() {
    assert_eq!(Keys::new(&[]).unwrap_err(), KeyError::Count);
    assert_eq!(Keys::new(&[KEY_A; 9]).unwrap_err(), KeyError::Count);
    assert_eq!(Keys::new(&[KEY_A, &KEY_B[..31]]).unwrap_err(), KeyError::TooShort(1));
    let printed = format!("{:?}", keys(&[KEY_A]));
    assert_eq!(printed, "Keys(1 keys, hidden)");
    assert!(!printed.contains("0123"));
}

#[test]
fn a_token_longer_than_the_limit_or_without_three_parts_is_invalid() {
    let keys = keys(&[KEY_A]);
    let long = forge(KEY_A, r#"{"alg":"HS256"}"#, &format!(r#"{{"pad":"{}"}}"#, "x".repeat(7000)));
    assert!(long.len() > token::MAX_TOKEN);
    assert_eq!(token::verify(&keys, &long, 0, &Policy::new()), Err(Failure::Invalid));
    let good = forge(KEY_A, r#"{"alg":"HS256"}"#, "{}");
    for bad in [String::new(), good.replace('.', ""), format!("{good}."), format!("{good}.x")] {
        assert_eq!(token::verify(&keys, &bad, 0, &Policy::new()), Err(Failure::Invalid), "{bad}");
    }
}
