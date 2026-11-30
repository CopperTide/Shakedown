//! The control MCP server: every registry operation is a tool, over HTTP (`POST /mcp`) and over
//! stdio (`shaked mcp`), and a token can only call the tools its scope covers. `?tools=core` and
//! `--core` offer only the core operations, and the assistant's skills are prompts.

mod support;

use std::io::{BufRead, BufReader, Write};
use std::process::Command;

use serde_json::{json, Value};
use shaked::ops::{self, mcp};
use support::project::{project_app, project_copy};
use support::{run, AppFx};

async fn rpc(fx: &AppFx, token: Option<&str>, method: &str, params: Value) -> Value {
    rpc_at(fx, "/mcp", token, method, params).await
}

async fn rpc_at(fx: &AppFx, path: &str, token: Option<&str>, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let mut req = fx.http.post(format!("{}{path}", fx.base)).json(&body);
    if let Some(token) = token {
        req = req.bearer_auth(token);
    }
    let res = req.send().await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    res.json().await.unwrap()
}

#[test]
fn tools_list_matches_registry() {
    run(async {
        let fx = project_app("cmcp", "list").await;
        let init = rpc(&fx, None, "initialize", json!({})).await;
        assert_eq!(init["result"]["serverInfo"]["name"], "shakedown");
        let listed = rpc(&fx, None, "tools/list", json!({})).await;
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), shaked::ops::all().len());
        let put = tools
            .iter()
            .find(|t| t["name"] == "scenarios_put")
            .expect("scenarios_put");
        assert_eq!(put["inputSchema"]["type"], "object");
        let get = tools.iter().find(|t| t["name"] == "scenarios_get").unwrap();
        assert_eq!(get["annotations"]["readOnlyHint"], true);
    });
}

#[test]
fn call_worlds_list() {
    run(async {
        let fx = project_app("cmcp", "call").await;
        let params = json!({"name": "worlds_list", "arguments": {}});
        let out = rpc(&fx, None, "tools/call", params).await;
        assert_eq!(out["result"]["isError"], false, "{out}");
        assert_eq!(
            out["result"]["structuredContent"]["items"][0]["id"],
            "larkspur-plant"
        );
    });
}

#[test]
fn tool_failure_is_an_error_result() {
    run(async {
        let fx = project_app("cmcp", "fail").await;
        let params = json!({"name": "scenarios_get", "arguments": {"id": "nope"}});
        let out = rpc(&fx, None, "tools/call", params).await;
        assert_eq!(out["result"]["isError"], true, "{out}");
        let unknown = rpc(&fx, None, "tools/call", json!({"name": "no_such_tool"})).await;
        assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
    });
}

fn put_call(id: &str) -> Value {
    let body = json!({"format": "shakedown-scenario/1", "label": "X",
                      "world": "larkspur-plant", "task": "T"});
    json!({"name": "scenarios_put", "arguments": {"id": id, "body": body, "confirm": true}})
}

#[test]
fn read_token_cannot_put() {
    run(async {
        let fx = project_app("cmcp", "scope").await;
        let token = fx.mint_token(&["read"]).await;
        let list = json!({"name": "setups_list", "arguments": {}});
        let ok = rpc(&fx, Some(&token), "tools/call", list).await;
        assert_eq!(ok["result"]["isError"], false, "{ok}");
        let refused = rpc(&fx, Some(&token), "tools/call", put_call("x")).await;
        assert_eq!(refused["error"]["code"], -32001, "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("admin"), "{refused}");
        assert!(!fx.dir.path().join("scenarios/x.yaml").exists());
    });
}

#[test]
fn notifications_get_no_reply() {
    run(async {
        let fx = AppFx::idle("cmcp", "notify").start().await;
        let body = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        let res = fx
            .http
            .post(format!("{}/mcp", fx.base))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 202);
    });
}

/// `shaked mcp --project dir`, with a way to send one message and read its reply.
struct Stdio {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Stdio {
    fn start(dir: &std::path::Path, more: &[&str]) -> Stdio {
        let mut child = Command::new(env!("CARGO_BIN_EXE_shaked"))
            .env("SHAKEDOWN_TEST_GUARD", "1")
            .args(["mcp", "--project"])
            .arg(dir)
            .args(more)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("shaked starts");
        let stdin = child.stdin.take();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Stdio {
            child,
            stdin,
            lines,
        }
    }

    fn ask(&mut self, msg: Value) -> Value {
        writeln!(self.stdin.as_mut().unwrap(), "{msg}").unwrap();
        serde_json::from_str(&self.lines.next().unwrap().unwrap()).unwrap()
    }

    fn finish(mut self) -> bool {
        drop(self.stdin.take());
        self.child.wait().unwrap().success()
    }
}

fn tool_names(listed: &Value) -> Vec<String> {
    let tools = listed["result"]["tools"].as_array().unwrap();
    tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn stdio_round_trip() {
    let dir = project_copy();
    let mut mcp = Stdio::start(dir.path(), &[]);
    let init = mcp.ask(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    assert_eq!(init["result"]["serverInfo"]["name"], "shakedown");
    let listed = mcp.ask(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    assert!(tool_names(&listed).iter().any(|n| n == "worlds_list"));
    assert!(!tool_names(&listed)
        .iter()
        .any(|n| KIT_TOOLS.contains(&n.as_str())));
    let call = json!({"name": "setups_list", "arguments": {}});
    let called =
        mcp.ask(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": call}));
    let items = called["result"]["structuredContent"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 3);
    assert!(mcp.finish());
}

/// Saving or deleting a skill steers later conversations, so only the person's own chat may:
/// they are never operations, so neither HTTP nor MCP has them.
const KIT_TOOLS: [&str; 3] = ["kit_save", "kit_delete", "load_skill"];

fn core_names() -> Vec<String> {
    (ops::CORE.iter())
        .map(|name| mcp::tool_name(ops::find(name).unwrap()))
        .collect()
}

/// A project skill, so a listing shows whether the project's own are there.
fn with_own_skill(dir: &std::path::Path) {
    let skill = "---\nname: check-refunds\ndescription: Use for refunds.\n---\nRead the refunds.\n";
    let folder = dir.join("assistant/skills/check-refunds");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("SKILL.md"), skill).unwrap();
}

fn prompt_names(listed: &Value) -> Vec<String> {
    let prompts = listed["result"]["prompts"].as_array().unwrap();
    prompts
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_kit_tools_are_never_operations() {
    for name in KIT_TOOLS {
        assert!(mcp::by_tool(name).is_none(), "{name}");
        assert!(ops::find(&name.replace('_', ".")).is_none(), "{name}");
    }
    run(async {
        let fx = project_app("cmcp", "nokit").await;
        let listed = rpc(&fx, None, "tools/list", json!({})).await;
        assert!(!tool_names(&listed)
            .iter()
            .any(|n| KIT_TOOLS.contains(&n.as_str())));
        let save = json!({"name": "kit_save", "arguments": {"kind": "memory", "text": "x"}});
        let refused = rpc(&fx, None, "tools/call", save).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
    });
}

#[test]
fn core_lists_only_the_core_tools_over_http() {
    run(async {
        let fx = project_app("cmcp", "core").await;
        let listed = rpc_at(&fx, "/mcp?tools=core", None, "tools/list", json!({})).await;
        assert_eq!(tool_names(&listed), core_names());
        let other = json!({"name": "worlds_list", "arguments": {}});
        let refused = rpc_at(&fx, "/mcp?tools=core", None, "tools/call", other).await;
        assert_eq!(refused["error"]["code"], -32602, "not offered: {refused}");
        let read = json!({"name": "worlds_get", "arguments": {"id": "larkspur-plant"}});
        let got = rpc_at(&fx, "/mcp?tools=core", None, "tools/call", read).await;
        assert_eq!(got["result"]["isError"], false, "{got}");
    });
}

#[test]
fn stdio_core_lists_the_core_tools_and_every_skill() {
    let dir = project_copy();
    with_own_skill(dir.path());
    let mut mcp = Stdio::start(dir.path(), &["--core"]);
    let init = mcp.ask(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    assert!(
        init["result"]["capabilities"]["prompts"].is_object(),
        "{init}"
    );
    let listed = mcp.ask(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    assert_eq!(tool_names(&listed), core_names());
    let prompts = mcp.ask(json!({"jsonrpc": "2.0", "id": 3, "method": "prompts/list"}));
    let names = prompt_names(&prompts);
    assert!(names.contains(&"diagnose-run".into()) && names.contains(&"check-refunds".into()));
    let get = json!({"name": "check-refunds"});
    let got = mcp.ask(json!({"jsonrpc": "2.0", "id": 4, "method": "prompts/get", "params": get}));
    let text = got["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("Read the refunds.") && text.contains("guidance"),
        "{got}"
    );
    assert!(mcp.finish());
}

/// A project's skills are its files: a person reads them; an agent with a token gets the
/// built-in ones only.
#[test]
fn only_a_person_reads_the_project_skills_over_http() {
    run(async {
        let fx = project_app("cmcp", "prompts").await;
        with_own_skill(fx.dir.path());
        let person = prompt_names(&rpc(&fx, None, "prompts/list", json!({})).await);
        assert!(person.contains(&"check-refunds".into()), "{person:?}");
        let token = fx.mint_token(&["read", "run", "admin"]).await;
        let agent = prompt_names(&rpc(&fx, Some(&token), "prompts/list", json!({})).await);
        assert!(agent.contains(&"diagnose-run".into()), "{agent:?}");
        assert!(!agent.contains(&"check-refunds".into()), "{agent:?}");
        let get = json!({"name": "check-refunds"});
        let refused = rpc(&fx, Some(&token), "prompts/get", get).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
        let (status, _) = support::app::send(
            fx.http
                .get(format!("{}/api/assistant/kit", fx.base))
                .bearer_auth(&token),
        )
        .await;
        assert_eq!(
            status, 403,
            "the kit's route is the assistant's: people only"
        );
        let (status, kit) = fx.get("/api/assistant/kit").await;
        assert_eq!(status, 200, "{kit}");
        assert!(kit["skills"].to_string().contains("check-refunds"), "{kit}");
    });
}
