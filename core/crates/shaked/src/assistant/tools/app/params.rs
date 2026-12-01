//! The parameters that pages keep in their address, read from the UI's code, against those the
//! instructions on using the app name. A parameter renamed or removed in the UI fails here, and so
//! does a new one that the instructions neither name nor leave out on purpose.

use std::collections::BTreeSet;
use std::path::Path;

use crate::assistant::prompt::SYSTEM;

/// Parameters the instructions leave out, each with why.
const LEFT_OUT: [(&str, &str); 8] = [
    ("core", "it points the UI at another Shakedown core"),
    (
        "run",
        "with `branch`, the live run on /run; /runs/RUN/BRANCH shows more",
    ),
    ("branch", "see `run`"),
    (
        "change",
        "the tab the rerun panel opens on, which the panel shows",
    ),
    (
        "rows",
        "it opens a step's rows, which a click on the step does too",
    ),
    ("view", "the world page's view, which its own picker sets"),
    ("screen", "the world page's screen, which its own tabs set"),
    (
        "select",
        "in a vendor's own address that connection help shows, not a page here",
    ),
];

/// Every parameter the UI reads from or writes to a page's address.
fn in_the_ui() -> BTreeSet<String> {
    let ui = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../ui/src");
    let mut out = BTreeSet::new();
    for file in sources(Path::new(ui)) {
        let text = std::fs::read_to_string(&file).expect("the UI is next to the core");
        out.extend(params_in(&code(&text)));
    }
    out
}

/// The UI's own code: no tests, no dev fixtures and no API client, whose queries go to shaked.
fn sources(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for entry in std::fs::read_dir(dir).expect("the UI's sources").flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() && !["dev", "api"].contains(&name.as_str()) {
            out.extend(sources(&path));
        } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.") {
            out.push(path);
        }
    }
    out
}

/// `text` without its comments, which may name parameters the code no longer has.
fn code(text: &str) -> String {
    let lines = text.lines().filter(|l| {
        let l = l.trim_start();
        !(l.starts_with("//") || l.starts_with("/*") || l.starts_with('*'))
    });
    let kept = lines.map(|l| l.split_once(" // ").map_or(l, |(code, _)| code));
    kept.collect::<Vec<_>>().join("\n")
}

/// The parameters of one file's code: read or set by name where it uses search params, kept by
/// a loop over a list of names, written into a link (`?step=`, `&fork=`), or put in a link to a
/// page with `qs({ … })`.
fn params_in(code: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if code.contains("SearchParams") {
        for call in [".get('", ".set('", ".delete('", ".has('", "useParam('"] {
            out.extend(after(code, call).map(|rest| word(rest).to_string()));
        }
        out.extend(looped(code));
    }
    for line in code.lines().filter(|l| !l.contains("/api")) {
        for mark in ['?', '&'] {
            let written = line.split(mark).skip(1).map(word);
            out.extend(
                written
                    .filter(|w| line.contains(&format!("{mark}{w}=")))
                    .map(String::from),
            );
        }
        for keys in after(line, "qs({").filter_map(|rest| rest.split_once('}')) {
            let names = keys.0.split(',').map(|k| word(k.trim()));
            out.extend(names.filter(|n| !n.is_empty()).map(String::from));
        }
    }
    out.remove("");
    out
}

/// What follows each `mark` in `text`.
fn after<'a>(text: &'a str, mark: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(mark).skip(1)
}

/// The name `text` starts with.
fn word(text: &str) -> &str {
    let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    &text[..end.unwrap_or(text.len())]
}

/// The names in a list `for (const k of LIST)` goes through, when `k` is read or set as a
/// parameter: `const KEYS = ['setup', 'scenario'] as const` with `sp.get(k)`.
fn looped(code: &str) -> Vec<String> {
    let mut out = vec![];
    for rest in after(code, "for (const ") {
        let (k, list) = (word(rest), rest.split(" of ").nth(1).map(word));
        let used = [".get({k})", ".set({k},", ".delete({k})"];
        let used = used.iter().any(|c| code.contains(&c.replace("{k}", k)));
        let Some(list) = list.filter(|_| used && !k.is_empty()) else {
            continue;
        };
        let declared = code.split_once(&format!("const {list}")).map(|(_, d)| d);
        let items = declared.and_then(|d| d.split_once("= [")?.1.split_once(']'));
        let quoted = items.map_or("", |(i, _)| i).split('\'').skip(1).step_by(2);
        out.extend(quoted.map(String::from));
    }
    out
}

/// The parameters in the addresses the instructions on using the app give, in backticks.
fn in_the_instructions() -> BTreeSet<String> {
    let (_, part) = SYSTEM.split_once("# Using the app").unwrap();
    let (part, _) = part.split_once("\n# ").unwrap();
    let addresses = part.split('`').skip(1).step_by(2);
    let queries = addresses.filter_map(|a| a.split_once('?').map(|(_, q)| q));
    let pairs = queries.flat_map(|q| q.split('&'));
    pairs.map(|p| word(p).to_string()).collect()
}

#[test]
fn each_parameter_the_instructions_name_is_one_the_ui_keeps() {
    let (ui, named) = (in_the_ui(), in_the_instructions());
    let unknown: Vec<_> = named.difference(&ui).collect();
    assert!(unknown.is_empty(), "named but not in the UI: {unknown:?}");
    for page in [
        "scenario", "setup", "model", "from", "to", "step", "fork", "outcome", "q",
    ] {
        assert!(named.contains(page), "{page}");
    }
}

#[test]
fn each_parameter_the_ui_keeps_is_named_or_left_out_on_purpose() {
    let (ui, named) = (in_the_ui(), in_the_instructions());
    let left: BTreeSet<String> = LEFT_OUT.iter().map(|(p, _)| p.to_string()).collect();
    let missing: Vec<_> = ui
        .difference(&named)
        .filter(|p| !left.contains(*p))
        .collect();
    assert!(
        missing.is_empty(),
        "name these in the prompt, or leave them out: {missing:?}"
    );
    let stale: Vec<_> = left.difference(&ui).collect();
    assert!(
        stale.is_empty(),
        "left out but no longer in the UI: {stale:?}"
    );
    let both: Vec<_> = left.intersection(&named).collect();
    assert!(both.is_empty(), "named and left out: {both:?}");
}

/// Each way the UI keeps a parameter is found, and comments and the API's queries are not.
#[test]
fn the_scan_finds_each_way_a_page_keeps_a_parameter() {
    let file = "\
// The list at `/runs?old=1`.
const KEYS = ['setup', 'scenario'] as const;
for (const k of KEYS) { const v = sp.get(k); }
for (const x of OTHER) { y(x); }
const OTHER = ['nope'];
const [sp] = useSearchParams(); sp.get('step'); out.delete('fork'); useParam('view');
nav(`/runs/${at}?step=${s}&change=1`); const open = `/run${qs({ run: r.id, branch })}`;
get(`/api/runs?seq=${n}` + qs({ lean: 1 })); go(x); // `?gone=1`";
    let found: Vec<_> = params_in(&code(file)).into_iter().collect();
    let want = [
        "branch", "change", "fork", "run", "scenario", "setup", "step", "view",
    ];
    assert_eq!(found, want);
}
