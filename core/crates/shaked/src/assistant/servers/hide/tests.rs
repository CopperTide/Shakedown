use serde_json::json;

use super::*;

const TOKEN: &str = "sk-live-4f9a2b7c";

fn bearer() -> Hider {
    Hider::of([format!("Bearer {TOKEN}").as_str()])
}

#[test]
fn a_value_is_hidden_whole_and_word_by_word() {
    let said = bearer().text(&format!("invalid token \"Bearer {TOKEN}\"; got {TOKEN}"));
    assert_eq!(said, "invalid token \"[hidden]\"; got [hidden]");
}

#[test]
fn easy_encodings_are_hidden_too() {
    let h = Hider::of(["p@ss word+1/x?"]);
    let encoded = [
        "p%40ss%20word%2B1%2Fx%3F",
        "p%40ss%20word%2b1%2fx%3f",
        &STANDARD.encode("p@ss word+1/x?"),
        &URL_SAFE_NO_PAD.encode("p@ss word+1/x?"),
    ];
    for e in encoded {
        assert_eq!(h.text(&format!("got {e}.")), "got [hidden].", "{e}");
    }
    let quoted = Hider::of(["say \"hello\" now"]);
    assert_eq!(
        quoted.text(r#"{"v":"say \"hello\" now"}"#),
        r#"{"v":"[hidden]"}"#
    );
}

/// A server that echoes the user and password of a `Basic` header gives neither away.
#[test]
fn what_a_basic_header_holds_is_hidden() {
    let basic = format!("Basic {}", STANDARD.encode("alice:hunter2-pw"));
    let h = Hider::of([basic.as_str()]);
    assert_eq!(
        h.text("wrong password hunter2-pw"),
        "wrong password [hidden]"
    );
    assert_eq!(h.text("user alice:hunter2-pw"), "user [hidden]");
}

/// A URL's sign-in is hidden on its own too.
#[test]
fn a_urls_password_is_hidden() {
    let h = Hider::of(["postgres://app:hunter22x@db.example.com/app"]);
    assert_eq!(
        h.text("password hunter22x refused"),
        "password [hidden] refused"
    );
}

/// Short values and parts would mangle normal text: they stay.
#[test]
fn short_values_leave_text_as_it_is() {
    let h = Hider::of(["1", "true", "Bear x7"]);
    let text = "1 is true for Bear x7, and x7 too";
    assert_eq!(h.text(text), text);
}

#[test]
fn values_are_hidden_in_nested_texts_and_tokens_with_them() {
    let h = bearer();
    let own = format!("sd_{}", "ab12".repeat(16));
    let v = json!({"list": [{"text": format!("t={TOKEN}")}], "n": 3, "own": own});
    let hidden = h.value(v).to_string();
    assert!(
        !hidden.contains(TOKEN) && hidden.contains("t=[hidden]"),
        "{hidden}"
    );
    assert!(!hidden.contains(&own), "shaked's own token: {hidden}");
    assert!(hidden.contains("\"n\":3"));
}

/// A key is never changed: two keys could become one. One that holds a secret is left out
/// with its value, and counted; the rest stays as it was.
#[test]
fn keys_are_never_changed() {
    let h = bearer();
    let v = json!({"a": 1, "b-production": 2, format!("x{TOKEN}"): 3});
    let (hidden, left_out) = h.value_counted(v);
    assert_eq!(hidden.to_string(), r#"{"a":1,"b-production":2}"#);
    assert_eq!(left_out, 1);
}

/// Text that was cut before it could be hidden: the part of a value at the cut edge is
/// hidden too, at either end; a value whole inside is hidden as always.
#[test]
fn a_window_hides_the_part_of_a_value_at_its_cut_edge() {
    let h = Hider::of([TOKEN]);
    let start = h.window(&format!("{} and {TOKEN} end", &TOKEN[5..]), Cut::Start);
    assert_eq!(start, "[hidden] and [hidden] end");
    let end = h.window(&format!("start {TOKEN} and {}", &TOKEN[..5]), Cut::End);
    assert_eq!(end, "start [hidden] and [hidden]");
    let whole = "nothing of it here";
    assert_eq!(h.window(whole, Cut::End), whole);
}

/// Hidden, then cut: a value at the cut never shows in part.
#[test]
fn said_hides_before_it_cuts() {
    let h = Hider::of([TOKEN]);
    let long = format!("{}{TOKEN}", "x".repeat(95));
    let said = h.said(&long, 100);
    assert!(!said.contains("sk-") && !said.contains("4f9a"), "{said}");
}

/// The rule for a program's variables: by name, a sign-in, or a value that looks random.
#[test]
fn which_variables_are_secret() {
    for (name, value) in [
        ("GITHUB_TOKEN", "plain"),
        ("api_key", "x"),
        ("DB_PASSWORD", "x"),
        ("SESSION_COOKIE", "x"),
        ("AWS_CREDENTIALS_FILE", "x"),
        ("AUTH_HEADER", "x"),
        ("DATABASE_URL", "postgres://app:pw@db/app"),
        ("SEED", "q7Zp2Lx9Rk4mWv8T"),
        ("ID", "550e8400-e29b-41d4-a716-446655440000"),
        ("HOOK", "https://hooks.example.com/in?sig=a9F3kLm2Qx7Rt5Wz"),
        ("RAW", "dGhpc2lzYWxvbmdrZXl3aXRob3V0YW55ZGlnaXRz"),
    ] {
        assert!(secret_variable(name, value), "{name}={value}");
    }
    for (name, value) in [
        ("NODE_ENV", "production"),
        ("TZ", "Europe/Berlin"),
        ("ROOT", "/Users/x/Documents/projects/2024"),
        ("PYTHONPATH", "/opt/lib/python3.12:/opt/x/site-packages2"),
        ("API_URL", "https://api.example.com/v1/items?page=2"),
        ("LANG", "en_US.UTF-8"),
        ("LOG_LEVEL", "debug"),
        ("SERVICE", "ProductionServerName"),
        ("PORT", "8080"),
    ] {
        assert!(!secret_variable(name, value), "{name}={value}");
    }
}

/// A password, a PIN, a private value, a session or a DSN is secret by name, as a whole part of
/// the name: a word that only holds those letters isn't.
#[test]
fn a_password_or_a_session_is_secret_by_its_names_parts() {
    for name in [
        "MYSQL_PWD",
        "DB_PASS",
        "SMTP_PASS",
        "GPG_PASSPHRASE",
        "PGPASSWORD",
        "SESSION_SECRET",
        "SESSION_ID",
        "SIM_PIN",
        "PRIVATE_PEM",
        "SENTRY_DSN",
        "db.pass",
    ] {
        assert!(secret_variable(name, "Summer 2024!"), "{name}");
    }
    for name in [
        "COMPASS",
        "PINS",
        "SPIN_MODE",
        "BYPASS_CACHE",
        "PRIVATEER",
        "NODE_ENV",
        "TZ",
        "PATH",
    ] {
        assert!(!secret_variable(name, "Summer 2024!"), "{name}");
    }
}

/// A name that is secret only by a part (`PIN`, `PRIVATE`, `SESSION`, `DSN`) isn't when its value
/// is a path, or a host or URL without a sign-in; one by `PASS` or `PWD` only when it is an
/// absolute path (`/…/…`). Other secret names keep their rule: a path is hidden.
#[test]
fn a_path_or_a_host_is_not_secret_by_a_part_of_its_name() {
    for (name, value) in [
        ("PWD", "/Users/x/project"),
        ("DB_PASS_FILE", "/run/secrets/db_pass"),
        ("SESSION_DIR", "/var/lib/app/sessions"),
        ("PRIVATE_REGISTRY", "registry.internal.example"),
        ("PRIVATE_HOST", "db.internal:5432"),
        ("SESSION_STORE", "redis://cache.internal:6379/0"),
        ("SENTRY_DSN", "https://sentry.example.com/42"),
        ("PIN_SERVER", "10.0.0.5"),
    ] {
        assert!(!secret_variable(name, value), "{name}={value}");
    }
    for (name, value) in [
        ("DB_PASS", "hunter2hunter2"),
        ("MYSQL_PWD", "correct horse"),
        ("DB_PASS", "/hunter2hunter2"),
        ("SMTP_PASS", "mail.example.com"),
        ("PWD", "relative/dir/x"),
        ("SIM_PIN", "12345678"),
        ("SESSION_ID", "Summer 2024!"),
        ("SENTRY_DSN", "https://abc123@o1.ingest.sentry.io/42"),
        ("SESSION_SECRET", "/var/lib/app/secret"),
        ("DB_PASSWORD_FILE", "/run/secrets/db"),
    ] {
        assert!(secret_variable(name, value), "{name}={value}");
    }
}

/// A Go server writes `&` as `&` in JSON, and a PHP one `/` as `\/`: their echo of a value
/// is hidden too.
#[test]
fn other_json_escapes_are_hidden_too() {
    let h = Hider::of(["https://x.example/cb?a=1&b=2"]);
    for echoed in [
        r#"{"url":"https:\/\/x.example\/cb?a=1&b=2"}"#,
        r#"{"url":"https://x.example/cb?a=1&b=2"}"#,
    ] {
        assert!(!h.text(echoed).contains("x.example"), "{echoed}");
    }
    let h = Hider::of(["p<w>d&secret"]);
    let go = r#"{"error":"bad p<w>d&secret"}"#;
    assert_eq!(h.text(go), r#"{"error":"bad [hidden]"}"#);
}
