//! The client over a program's stdio, against `tests/fixtures/mcp_stdio.py`.

use std::time::Duration;

use serde_json::json;

use super::*;
use crate::assistant::servers::{
    client::{Client, Connect},
    hide::HIDDEN,
    MAX_CALL,
};

fn fixture() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    format!("{dir}/tests/fixtures/mcp_stdio.py")
}

fn connect_with(env: Vec<(String, String)>) -> Connect {
    connect_in(Groups::default(), env)
}

/// Starts the fixture with `env`, its values hidden, its group one of `groups`.
fn connect_in(groups: Groups, env: Vec<(String, String)>) -> Connect {
    Box::new(move || {
        let (env, groups) = (env.clone(), groups.clone());
        async move {
            let hider = Hider::of(env.iter().map(|(_, v)| v.as_str()));
            let started = Stdio::start("python3", &[fixture()], &env, &hider, &groups)?;
            Ok(Box::new(started) as Box<dyn Transport>)
        }
        .boxed()
    })
}

fn secret_env() -> Vec<(String, String)> {
    vec![("SECRET_X".into(), "hunter2-secret".into())]
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap().to_string()
}

/// True while process `pid` exists.
fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// How far a starting program got is its last whole line: one it is still writing may hold
/// the start of a value, which can't be told from other text yet.
#[test]
fn progress_is_the_last_whole_line() {
    let tail = Tail {
        kept: Arc::default(),
        hider: Hider::of(["sk-abcdef123456"]),
    };
    assert_eq!(tail.last_line(), None);
    tail.take_in(b"starting\ntoken=sk-ab");
    assert_eq!(tail.last_line().as_deref(), Some("starting"));
    tail.take_in(b"cdef123456\n\n");
    assert_eq!(tail.last_line().as_deref(), Some("token=[hidden]"));
    tail.take_in(b"ready");
    assert_eq!(tail.last_line().as_deref(), Some("token=[hidden]"));
}

#[tokio::test]
async fn a_program_is_listed_and_called_one_line_at_a_time() {
    let mut client = Client::new(connect_with(vec![]));
    let listed = client.tools(MAX_CALL).await.unwrap();
    assert_eq!(listed.tools.len(), 11, "a log line on stdout is skipped");
    let echoed = client.call("echo", &json!({"q": "a\nb"})).await.unwrap();
    assert_eq!(text(&echoed), r#"{"q": "a\nb"}"#);
    let pinged = client.call("ping_first", &json!({})).await.unwrap();
    assert_eq!(text(&pinged), "pong seen");
}

/// A program that takes a while to start, as a cold `npx -y` does, gets its first start's own
/// limit; when it takes longer, the error says how far it got, from its error output.
#[tokio::test]
async fn a_slow_first_start_says_how_far_it_got() {
    // Three seconds to start, and half of that to fail in: a busy machine still has a second and
    // a half to start Python and write the first part.
    let slow = vec![("SLOW_START".to_string(), "3".to_string())];
    let mut client = Client::new(connect_with(slow.clone()));
    let listed = client.tools(Duration::from_secs(20)).await;
    assert_eq!(listed.unwrap().tools.len(), 11);
    let mut client = Client::new(connect_with(slow));
    let Err(Failure::NotSent(why)) = client.tools(Duration::from_millis(1_500)).await else {
        panic!("a start that takes too long sent nothing");
    };
    assert!(why.contains("fetching part"), "{why}");
}

/// Never shaked's own keys: only PATH, HOME and what the person set.
#[tokio::test]
async fn a_program_gets_a_clean_environment() {
    let mut client = Client::new(connect_with(secret_env()));
    let got = client.call("env", &json!({})).await.unwrap();
    let got: Value = serde_json::from_str(&text(&got)).unwrap();
    let names: Vec<&str> = got["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    // macOS adds `__CF_USER_TEXT_ENCODING` to every process, and Python its locale.
    let ours: Vec<&str> = names
        .into_iter()
        .filter(|n| !n.starts_with("__CF") && !n.starts_with("LC_"))
        .collect();
    assert_eq!(ours, ["HOME", "PATH", "SECRET_X"]);
}

/// A project's files must not change what a program runs: it starts in an empty, private
/// folder of its own, never in shaked's, and the folder goes with it.
#[tokio::test]
async fn a_program_starts_in_an_empty_folder_of_its_own() {
    let mut client = Client::new(connect_with(vec![]));
    let got = client.call("cwd", &json!({})).await.unwrap();
    let got: Value = serde_json::from_str(&text(&got)).unwrap();
    let folder = std::path::PathBuf::from(got["cwd"].as_str().unwrap());
    let ours = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_ne!(folder.canonicalize().unwrap(), ours);
    assert_eq!(got["files"], json!([]));
    let mode = std::fs::metadata(&folder).unwrap().permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
        0o700
    );
    drop(client);
    assert!(!folder.exists(), "{folder:?} is removed");
}

/// Only absolute folders of `PATH` are passed: a relative one would be found in the program's
/// folder.
#[test]
fn only_absolute_folders_of_path_are_passed() {
    let path = std::ffi::OsString::from("/usr/bin:bin:.::/opt/x/bin");
    assert_eq!(absolute_only(&path), Some("/usr/bin:/opt/x/bin".into()));
    assert_eq!(absolute_only(&"relative".into()), None);
}

/// A program that dies mid-call: the outcome is unknown, and the error shows the end of its
/// output with the person's values hidden.
#[tokio::test]
async fn a_program_that_ends_mid_call_is_an_unknown_outcome_without_its_secrets() {
    let mut client = Client::new(connect_with(secret_env()));
    let Err(Failure::Lost(why)) = client.call("crash", &json!({})).await else {
        panic!("a crash mid-call is lost");
    };
    assert!(
        why.contains("program ended") && why.contains("failed with"),
        "{why}"
    );
    assert!(
        !why.contains("hunter2-secret") && why.contains(HIDDEN),
        "{why}"
    );
    let again = client.call("echo", &json!({})).await;
    assert!(
        again.is_ok(),
        "the next call starts the program again: {again:?}"
    );
}

/// The group of a program that ended is killed before the program is reaped, so a later kill
/// never hits a group that took its id meanwhile.
#[tokio::test]
async fn a_program_that_ended_is_no_group_of_ours_anymore() {
    let groups = Groups::default();
    let mut client = Client::new(connect_in(groups.clone(), vec![]));
    let lost = client.call("crash", &json!({})).await;
    assert!(matches!(lost, Err(Failure::Lost(_))), "{lost:?}");
    assert!(groups.registry().live.is_empty(), "nothing left to kill");
}

#[tokio::test]
async fn a_line_over_the_limit_ends_the_connection() {
    let mut client = Client::new(connect_with(vec![]));
    let Err(Failure::Lost(why)) = client.call("long", &json!({})).await else {
        panic!("a huge line is refused");
    };
    assert!(why.contains("5 MB"), "{why}");
}

/// A program that writes before it reads again never holds a call: what it writes is read
/// while the call is written.
#[tokio::test]
async fn a_program_that_writes_before_it_reads_never_blocks_a_call() {
    let mut client = Client::new(connect_with(vec![]));
    assert_eq!(
        text(&client.call("chatty", &json!({})).await.unwrap()),
        "chatty"
    );
    let big = json!({"x": "y".repeat(300_000)});
    let echoed = tokio::time::timeout(Duration::from_secs(10), client.call("echo", &big));
    let echoed = echoed.await.expect("no deadlock").unwrap();
    assert_eq!(text(&echoed).len(), 300_000 + 9);
}

/// Waits until process `pid` is gone.
async fn dies(pid: i32) {
    for _ in 0..100 {
        if !alive(pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the program's child {pid} still runs");
}

/// The pid of a child the program started.
async fn child_of(client: &mut Client) -> i32 {
    let spawned = client.call("spawn", &json!({})).await.unwrap();
    let pid: i32 = text(&spawned).parse().unwrap();
    assert!(alive(pid));
    pid
}

/// Whatever the program started dies with it.
#[tokio::test]
async fn dropping_a_connection_kills_the_whole_process_group() {
    let mut client = Client::new(connect_with(vec![]));
    let pid = child_of(&mut client).await;
    drop(client);
    dies(pid).await;
}

/// When shaked stops, a program in the middle of a call dies too, with what it started.
#[tokio::test]
async fn killing_all_groups_stops_a_program_in_the_middle_of_a_call() {
    let groups = Groups::default();
    let mut client = Client::new(connect_in(groups.clone(), vec![]));
    let pid = child_of(&mut client).await;
    let hanging = tokio::spawn(async move { client.call("hang", &json!({})).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    groups.kill_all();
    let lost = hanging.await.unwrap();
    assert!(matches!(lost, Err(Failure::Lost(_))), "{lost:?}");
    dies(pid).await;
}

/// Once shaked is stopping, no program starts.
#[tokio::test]
async fn no_program_starts_once_stopping_began() {
    let groups = Groups::default();
    groups.kill_all();
    let mut client = Client::new(connect_in(groups.clone(), vec![]));
    let Err(Failure::NotSent(why)) = client.call("echo", &json!({})).await else {
        panic!("nothing starts");
    };
    assert!(why.contains("stopping"), "{why}");
}

/// An error message keeps only the end of what the program said, its values hidden.
#[test]
fn the_tail_of_error_output_is_bounded() {
    let tail = Tail {
        kept: Arc::default(),
        hider: Hider::of(["hunter2-secret"]),
    };
    tail.take_in(b"short, hunter2-secret\nnot cut");
    assert_eq!(
        tail.said(),
        "short, [hidden]\nnot cut",
        "nothing cut, nothing more hidden"
    );
    let tail = Tail {
        kept: Arc::default(),
        hider: Hider::of(["hunter2-secret"]),
    };
    tail.take_in(format!("start hunter2-secret {}", "x".repeat(3 * MAX_STDERR)).as_bytes());
    tail.take_in(b" end hunter2-secret");
    let said = tail.said();
    assert!(said.len() <= MAX_STDERR, "{}", said.len());
    assert!(
        said.ends_with("end [hidden]") && !said.contains("start"),
        "{said}"
    );
}

/// The kept output may start in the middle of a secret: that part of it never shows, however
/// short the rest becomes once hidden.
#[test]
fn a_secret_cut_at_the_start_of_the_kept_output_never_shows() {
    let secret = "hunter2-secret-value-that-is-long-0123456789";
    let tail = Tail {
        kept: Arc::default(),
        hider: Hider::of([secret]),
    };
    let rest = format!(" {secret}").repeat(2 * MAX_STDERR / (secret.len() + 1));
    let before = 2 * MAX_STDERR - rest.len() + 20;
    tail.take_in(format!("{}{secret}{rest}", "a".repeat(before)).as_bytes());
    let said = tail.said();
    assert!(!said.contains("0123456789"), "{said}");
    assert!(said.ends_with(HIDDEN), "{said}");
}

#[tokio::test]
async fn a_program_that_isnt_found_says_where_it_is_looked_for() {
    let connect: Connect = Box::new(|| {
        async {
            let none = Stdio::start(
                "/no/such/program",
                &[],
                &[],
                &Hider::default(),
                &Groups::default(),
            )?;
            Ok(Box::new(none) as Box<dyn Transport>)
        }
        .boxed()
    });
    let Err(Failure::NotSent(why)) = Client::new(connect).call("x", &json!({})).await else {
        panic!("nothing was sent");
    };
    assert!(
        why.contains("wasn't found") && why.contains("PATH") && why.contains("absolute path"),
        "{why}"
    );
}

#[tokio::test]
async fn a_line_is_read_whole_or_refused() {
    let input: &[u8] = b"{\"a\":1}\nlast";
    let mut lines = Lines::new(tokio::io::BufReader::with_capacity(4, input));
    assert_eq!(lines.next().await.unwrap().unwrap(), b"{\"a\":1}");
    assert_eq!(lines.next().await.unwrap().unwrap(), b"last");
    assert_eq!(lines.next().await.unwrap(), None);
}
