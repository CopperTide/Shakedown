//! What the assistant may do on a page, and what asks the person first. Deny by default: the
//! page sorts each control, shaked decides from that, and the page checks again before each step.

use super::page::{Action, Control, Kind, MAX_PATH};

/// The most steps of one act.
pub const MAX_STEPS: usize = 10;
/// The keys a step may press.
pub const KEYS: [&str; 6] = [
    "Enter",
    "Escape",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
];
/// Pages that hold keys and the assistant's own permissions: it may open them and point there,
/// but never act on them, not even after a yes.
const LOCKED: [&str; 3] = ["/settings", "/get-started", "/connect"];
/// What the person reads when there is unsaved work.
pub const UNSAVED: &str = "You have unsaved changes on this page. They may be lost.";

/// Why `path` isn't a page of this app; none when it is one.
pub fn app_path(path: &str) -> Option<&'static str> {
    let at = pathname(path);
    let checks = [
        (path.len() > MAX_PATH, "is too long"),
        (!path.starts_with('/'), "must start with /"),
        (
            path.contains("//") || path.contains('\\'),
            "may not hold // or \\",
        ),
        (
            path.chars().any(char::is_control),
            "may not hold control characters",
        ),
        (
            at.split('/').any(|p| p == "." || p == ".."),
            "may not hold . or ..",
        ),
        (under(&at, "/api"), "is the API, not a page"),
    ];
    checks.into_iter().find(|(bad, _)| *bad).map(|(_, why)| why)
}

/// True for a page nothing may be done on.
pub fn locked(path: &str) -> bool {
    let at = pathname(path);
    LOCKED.iter().any(|page| under(&at, page))
}

/// True for a step the person must agree to first.
pub fn asks(action: Action, value: Option<&str>, control: &Control) -> bool {
    let free = control.kind == Kind::Free;
    // A search field is free to fill only: the spec frees no click on it.
    let search = control.role == "searchbox";
    match action {
        Action::Click => !(free && !search),
        Action::Fill => !(free && search),
        Action::Choose => true,
        // Enter on a link or a tab only follows it, as a click would.
        Action::Press => {
            !(free && value == Some("Enter") && ["link", "tab"].contains(&&*control.role))
        }
    }
}

/// The path without its query or fragment, decoded and in lower case, as the router matches it.
fn pathname(path: &str) -> String {
    let end = path.find(['?', '#']).unwrap_or(path.len());
    decoded(&path[..end]).to_lowercase()
}

/// `text` with each `%XX` made the byte it stands for.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes.get(i + 1..i + 3))
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok());
        let byte = hex.and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], byte) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (other, _) => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// True for `page` itself and every page below it.
fn under(at: &str, page: &str) -> bool {
    let at = at.trim_end_matches('/');
    at == page || at.starts_with(&format!("{page}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_of_the_app_open() {
        for fine in [
            "/",
            "/runs",
            "/runs/r1/b1?step=3",
            "/experiments/x#top",
            "/apis",
        ] {
            assert_eq!(app_path(fine), None, "{fine}");
        }
        for bad in [
            "runs",
            "https://evil.example/",
            "//evil.example",
            "/runs//x",
            "/a\\b",
            "/a\nb",
            "/api",
            "/api/assistant/sessions",
            "/API/x",
            "/%61pi/x",
            "/runs/../api/x",
            "/runs/./x",
        ] {
            assert!(app_path(bad).is_some(), "{bad}");
        }
        assert!(app_path(&format!("/{}", "x".repeat(MAX_PATH))).is_some());
    }

    /// Keys and the assistant's own permissions live there, however the path is written.
    #[test]
    fn nothing_is_done_on_the_pages_that_hold_keys() {
        for path in [
            "/settings",
            "/settings/",
            "/settings/assistant?tab=1",
            "/Settings/keys",
            "/%73ettings",
            "/get-started",
            "/connect",
            "/connect/claude",
        ] {
            assert!(locked(path), "{path}");
        }
        for path in ["/", "/runs", "/settingsx", "/connected", "/runs/settings"] {
            assert!(!locked(path), "{path}");
        }
    }

    #[test]
    fn only_what_changes_what_is_shown_is_free() {
        let control = |role: &str, kind| Control {
            role: role.into(),
            kind,
            ..Control::default()
        };
        let free = |role| control(role, Kind::Free);
        for (action, value, role, asked) in [
            (Action::Click, None, free("link"), false),
            (Action::Click, None, control("button", Kind::Asks), true),
            (Action::Fill, Some("x"), free("searchbox"), false),
            (Action::Click, None, free("searchbox"), true),
            (Action::Fill, Some("x"), free("textbox"), true),
            (Action::Choose, Some("x"), free("combobox"), true),
            (Action::Press, Some("Enter"), free("tab"), false),
            (Action::Press, Some("Escape"), free("link"), true),
            (Action::Press, Some("Enter"), free("button"), true),
        ] {
            assert_eq!(asks(action, value, &role), asked, "{action:?} {role:?}");
        }
    }
}
