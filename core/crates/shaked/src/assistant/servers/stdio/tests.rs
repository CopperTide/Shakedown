//! The client over a program's stdio, against `tests/fixtures/mcp_stdio.py`.

use serde_json::json;

use super::*;
use crate::assistant::servers::client::{Client, Connect};

fn fixture() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    format!("{dir}/tests/fixtures/mcp_stdio.py")
}

fn connect_with(env: Vec<(String, String)>) -> Connect {
    connect_in(Groups::default(), env)
}

fn connect_in(groups: Groups, env: Vec<(String, String)>) -> Connect {
    Box::new(move || {
        let (env, groups) = (env.clone(), groups.clone());
        async move {
            let started = Stdio::start("python3", &[fixture()], &env, &groups)?;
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

#[tokio::test]
async fn a_program_is_listed_and_called_one_line_at_a_time() {
    let mut client = Client::new(connect_with(vec![]));
    let listed = client.tools().await.unwrap();
    assert_eq!(listed.tools.len(), 8, "a log line on stdout is skipped");
    let echoed = client.call("echo", &json!({"q": "a\nb"})).await.unwrap();
    assert_eq!(text(&echoed), r#"{"q": "a\nb"}"#);
    let pinged = client.call("ping_first", &json!({})).await.unwrap();
    assert_eq!(text(&pinged), "pong seen");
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

#[tokio::test]
async fn a_line_over_the_limit_ends_the_connection() {
    let mut client = Client::new(connect_with(vec![]));
    let Err(Failure::Lost(why)) = client.call("long", &json!({})).await else {
        panic!("a huge line is refused");
    };
    assert!(why.contains("5 MB"), "{why}");
}

/// Waits until process `pid` is gone.
async fn dies(pid: i32) {
    for _ in 0..100 {
        if !alive(pid) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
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
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    groups.kill_all();
    let lost = hanging.await.unwrap();
    assert!(matches!(lost, Err(Failure::Lost(_))), "{lost:?}");
    dies(pid).await;
}

/// An error message keeps only the end of what the program said.
#[test]
fn the_tail_of_error_output_is_bounded() {
    let tail = Tail {
        kept: Arc::default(),
        hidden: Arc::new(vec!["hunter2-secret".into()]),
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

#[tokio::test]
async fn a_program_that_doesnt_exist_was_sent_nothing() {
    let connect: Connect = Box::new(|| {
        async {
            let none = Stdio::start("/no/such/program", &[], &[], &Groups::default())?;
            Ok(Box::new(none) as Box<dyn Transport>)
        }
        .boxed()
    });
    let Err(Failure::NotSent(why)) = Client::new(connect).call("x", &json!({})).await else {
        panic!("nothing was sent");
    };
    assert!(why.contains("could not be started"), "{why}");
}

#[tokio::test]
async fn a_line_is_read_whole_or_refused() {
    let mut input: &[u8] = b"{\"a\":1}\nlast";
    let mut reader = tokio::io::BufReader::with_capacity(4, &mut input);
    assert_eq!(
        bounded_line(&mut reader).await.unwrap().unwrap(),
        b"{\"a\":1}"
    );
    assert_eq!(bounded_line(&mut reader).await.unwrap().unwrap(), b"last");
    assert_eq!(bounded_line(&mut reader).await.unwrap(), None);
}
