//! Using the app, with a fake page over the real routes: a tab asks, follows what waits for it,
//! takes each request once and says how it went. Each request is done at most once, only by the
//! tab that asked, and only while the answer goes on.

use std::time::Duration;

use serde_json::{json, Value};
use shaked::assistant::{hands::Limits, options::Options, session::Session};

use super::{call, calls, of, text, Fx};
use crate::support::{records, run};

const TAB: &str = "tab-1";

fn control(id: &str, role: &str, kind: &str) -> Value {
    json!({"ref": id, "role": role, "name": format!("{role} {id}"), "value": null,
        "near": "Order desk", "kind": kind})
}

/// A look at `path` with `controls`, each on a line of its own.
fn page(path: &str, controls: &[Value], dirty: bool) -> Value {
    let at = |c: &Value, key: &str| c[key].as_str().unwrap().to_string();
    let line = |c: &Value| {
        json!(format!(
            "[{}] {} \"{}\"",
            at(c, "ref"),
            at(c, "role"),
            at(c, "name")
        ))
    };
    let mut lines = vec![json!("Runs of the order desk")];
    lines.extend(controls.iter().map(line));
    json!({"path": path, "title": "Runs", "lines": lines, "controls": controls,
        "dirty": dirty, "cut": false})
}

/// The runs page: a link that only changes what is shown, and a button that may change things.
fn runs(dirty: bool) -> Value {
    let controls = [
        control("e1", "link", "free"),
        control("e2", "button", "asks"),
    ];
    page("/runs", &controls, dirty)
}

/// A look at 30 links; with `button`, the eighth is a button instead.
fn links(button: bool) -> Value {
    let link = |i: usize| control(&format!("e{i}"), "link", "free");
    let mut many: Vec<Value> = (0..30).map(link).collect();
    if button {
        many[7] = control("e99", "button", "asks");
    }
    looked(page("/runs", &many, false))
}

fn looked(look: Value) -> Value {
    json!({ "look": look })
}

fn click(id: &str) -> (u16, Value) {
    call("app_act", json!({"steps": [{"do": "click", "ref": id}]}))
}

impl Fx {
    async fn ask_in(&self, tab: Option<&str>, shared: bool, said: &str) -> (u16, Value) {
        let body = json!({"text": said, "screen": {"path": "/runs", "title": "Runs"},
            "page": tab, "shared": shared});
        self.app.post(&self.path("/messages"), body).await
    }

    /// Asks from the tab, with the screen shared.
    async fn ask_here(&self, said: &str) {
        let (status, out) = self.ask_in(Some(TAB), true, said).await;
        assert_eq!(status, 200, "{out}");
    }

    /// The call that waits for a page, once there is one, as a page that reconnects sees it.
    async fn request(&self) -> String {
        let waits = |v: &Value| v["ui"].as_array().is_some_and(|l| !l.is_empty());
        let view = self.until("a request waited", waits).await;
        assert_eq!(view["ui"][0]["page"], TAB);
        view["ui"][0]["call"].as_str().unwrap().to_string()
    }

    async fn take(&self, call: &str, tab: &str) -> (u16, Value) {
        let path = self.path(&format!("/ui/{call}/take"));
        self.app.post(&path, json!({ "page": tab })).await
    }

    async fn report(&self, call: &str, tab: &str, result: Value) -> (u16, Value) {
        let body = json!({"page": tab, "result": result});
        self.app
            .post(&self.path(&format!("/ui/{call}")), body)
            .await
    }

    /// Takes the next request as the tab that asked and says it went as `result`: what the
    /// tab was to do.
    async fn serve(&self, result: Value) -> Value {
        let call = self.request().await;
        let (status, work) = self.take(&call, TAB).await;
        assert_eq!(status, 200, "{work}");
        let (status, out) = self.report(&call, TAB, result).await;
        assert_eq!(status, 200, "{out}");
        work
    }

    /// How long a page may take, in milliseconds.
    fn limits(&self, take: u64, result: u64, point: u64) {
        let ms = Duration::from_millis;
        let limits = Limits {
            take: ms(take),
            result: ms(result),
            point: ms(point),
        };
        self.app.state.assistant.set_app_limits(limits);
    }

    /// The same conversation's app, with a new conversation under `options`.
    async fn under(self, options: Options) -> Fx {
        let body = json!({ "options": options });
        let (_, made) = self.app.post("/api/assistant/sessions", body).await;
        Fx {
            id: made["id"].as_str().unwrap().into(),
            ..self
        }
    }
}

/// The conversation's events, as a page that follows it reads them.
struct Events {
    response: reqwest::Response,
    buffer: String,
}

impl Events {
    async fn open(fx: &Fx) -> Events {
        let url = format!("{}{}", fx.app.base, fx.path("/events"));
        let response = fx.app.http.get(url).send().await.unwrap();
        Events {
            response,
            buffer: String::new(),
        }
    }

    async fn next(&mut self) -> Value {
        loop {
            if let Some(at) = self.buffer.find("\n\n") {
                let event: String = self.buffer.drain(..at + 2).collect();
                if let Some(data) = event.lines().find_map(|l| l.strip_prefix("data:")) {
                    return serde_json::from_str(data.trim()).unwrap();
                }
                continue;
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), self.response.chunk());
            let chunk = chunk.await.unwrap().unwrap().expect("the stream goes on");
            self.buffer.push_str(std::str::from_utf8(&chunk).unwrap());
        }
    }

    /// Every call that was listed until the answer ended.
    async fn requests_until_the_end(&mut self) -> std::collections::HashSet<String> {
        let mut calls = std::collections::HashSet::new();
        loop {
            let event = self.next().await;
            let listed = event["requests"].as_array().into_iter().flatten();
            calls.extend(listed.filter_map(|r| r["call"].as_str().map(String::from)));
            if event["type"] == "state" && event["running"] == false {
                return calls;
            }
        }
    }

    /// The next list of what waits.
    async fn next_ui(&mut self) -> Value {
        loop {
            let event = self.next().await;
            if event["type"] == "ui" {
                return event["requests"].clone();
            }
        }
    }
}

/// The first look is whole, a later one of the same page only what changed, and a full one when
/// asked for. Each is done by the tab that asked, without asking the person.
#[test]
fn a_look_is_whole_then_only_what_changed() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            call("app_look", json!({})),
            call("app_look", json!({"full": true})),
            text("Done."),
        ];
        let fx = Fx::new("applook", answers).await;
        fx.ask_here("What's on this page?").await;
        let work = fx.serve(links(false)).await;
        assert_eq!(
            work,
            json!({"do": {"look": {}}, "agreed": false, "warned": false})
        );
        fx.serve(links(true)).await;
        fx.serve(links(true)).await;
        let view = fx.ended().await;
        assert!(of(&view, "tool").iter().all(|t| t["approval"].is_null()));
        let told = fx.told(3);
        let [first, changed, full] = [&told[0], &told[1], &told[2]];
        assert!(
            first.starts_with("Look 1 at /runs:\ntitle: Runs\n"),
            "{first}"
        );
        let since = "Look 2 at /runs, what changed since look 1:\n@@";
        assert!(changed.starts_with(since), "{changed}");
        assert!(changed.contains("-[e7] link") && changed.contains("+[e99] button"));
        assert!(!changed.contains("[e20]"), "one line of context: {changed}");
        assert!(full.starts_with("Look 3 at /runs:\n") && full.contains("[e20]"));
    });
}

/// The evaluation can have every look sent whole.
#[test]
fn full_looks_sends_every_look_whole() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            call("app_look", json!({})),
            text("Done."),
        ];
        let options = Options {
            full_looks: true,
            ..Options::default()
        };
        let fx = Fx::new("appfull", answers).await.under(options).await;
        fx.ask_here("Look twice").await;
        fx.serve(looked(runs(false))).await;
        fx.serve(looked(runs(false))).await;
        fx.ended().await;
        assert!(fx.told(2)[1].starts_with("Look 2 at /runs:\ntitle: Runs"));
    });
}

/// The network may drop at any time, so each request is taken once, by the tab that asked, and
/// its first result is the one that counts.
#[test]
fn a_request_is_done_at_most_once_by_the_tab_that_asked() {
    run(async {
        let fx = Fx::new("apponce", vec![call("app_look", json!({})), text("Ok.")]).await;
        fx.ask_here("Look").await;
        let call = fx.request().await;
        assert_eq!(fx.take(&call, "tab-2").await.0, 409, "another tab");
        assert_eq!(
            fx.report(&call, TAB, looked(runs(false))).await.0,
            409,
            "not taken"
        );
        assert_eq!(fx.take(&call, TAB).await.0, 200);
        let (status, again) = fx.take(&call, TAB).await;
        assert_eq!(status, 409, "taken once: {again}");
        assert!(
            again["error"].as_str().unwrap().contains("already taken"),
            "{again}"
        );
        assert_eq!(fx.report(&call, "tab-2", looked(runs(true))).await.0, 409);
        assert_eq!(fx.report(&call, TAB, looked(runs(false))).await.0, 200);
        assert_eq!(fx.report(&call, TAB, looked(runs(true))).await.0, 409);
        fx.ended().await;
        let told = &fx.told(1)[0];
        assert!(!told.contains("unsaved"), "the first result counts: {told}");
        assert_eq!(fx.take(&call, TAB).await.0, 409, "ever after");
    });
}

/// Once the page missed a request, the rest of the answer asks it nothing more: each later app
/// call fails at once with the same words. The next question tries the page again.
#[test]
fn after_a_missed_request_the_answer_asks_the_page_nothing_more() {
    run(async {
        let look = || call("app_look", json!({}));
        let answers = vec![
            look(),
            look(),
            text("The page is gone."),
            look(),
            text("Ok."),
        ];
        let fx = Fx::new("appmissed", answers).await;
        fx.limits(200, 200, 200);
        let mut events = Events::open(&fx).await;
        events.next().await;
        fx.ask_here("Look").await;
        let calls = events.requests_until_the_end().await;
        assert_eq!(calls.len(), 1, "one request in all: {calls:?}");
        let told = fx.told(2);
        assert!(told[0].contains("Nothing happened"), "{told:?}");
        assert_eq!(told[0], told[1], "the same words");
        fx.limits(5_000, 5_000, 5_000);
        fx.ask_here("Look again").await;
        fx.serve(looked(runs(false))).await;
        fx.ended().await;
        assert!(
            fx.told(4)[2].starts_with("Look 1 at /runs"),
            "{:?}",
            fx.told(4)
        );
    });
}

#[test]
fn a_request_nobody_takes_did_nothing() {
    run(async {
        let fx = Fx::new(
            "appnottaken",
            vec![call("app_look", json!({})), text("Ok.")],
        )
        .await;
        fx.limits(200, 200, 200);
        fx.ask_here("Look").await;
        let call = fx.request().await;
        let view = fx.ended().await;
        assert_eq!(view["ui"], json!([]));
        assert_eq!(of(&view, "tool")[0]["state"], "failed");
        assert!(
            fx.told(1)[0].contains("Nothing happened"),
            "{:?}",
            fx.told(1)
        );
        assert_eq!(fx.take(&call, TAB).await.0, 409, "too late");
    });
}

/// A page that took a request and never said how it went may have done it: the model must look
/// before it acts again, and a result that comes later is dropped.
#[test]
fn a_request_taken_but_never_answered_has_an_unknown_outcome() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            click("e1"),
            click("e1"),
            text("I'll look first."),
        ];
        let fx = Fx::new("appunknown", answers).await;
        fx.limits(5_000, 500, 500);
        fx.ask_here("Open the first run").await;
        fx.serve(looked(runs(false))).await;
        let call = fx.request().await;
        assert_eq!(fx.take(&call, TAB).await.0, 200);
        fx.ended().await;
        let told = fx.told(3);
        assert!(told[1].contains("outcome is unknown"), "{told:?}");
        assert!(told[2].contains("Look at it (app_look) first"), "{told:?}");
        assert_eq!(
            fx.report(&call, TAB, looked(runs(false))).await.0,
            409,
            "dropped"
        );
    });
}

/// Stopping takes back what waits: a page that took it stops before its next step.
#[test]
fn stopping_withdraws_what_waits() {
    run(async {
        let fx = Fx::new("appstop", vec![call("app_look", json!({})), text("Hi.")]).await;
        fx.ask_here("Look").await;
        let call = fx.request().await;
        assert_eq!(fx.take(&call, TAB).await.0, 200);
        assert_eq!(fx.app.post(&fx.path("/stop"), json!({})).await.0, 200);
        let view = fx.ended().await;
        assert_eq!(view["ui"], json!([]));
        assert_eq!(of(&view, "tool")[0]["state"], "stopped");
        assert_eq!(fx.report(&call, TAB, looked(runs(false))).await.0, 409);
    });
}

/// A look whose result never reached the model, because the answer was stopped first, is no
/// base for the next one: the next look at that page is sent whole.
#[test]
fn a_look_the_model_never_got_is_no_base_for_the_next() {
    run(async {
        let point = json!({"note": "Here", "wait": true});
        let reply = calls(&[("a", "app_look", json!({})), ("b", "app_point", point)]);
        let answers = vec![reply, call("app_look", json!({})), text("Ok.")];
        let fx = Fx::new("appunsent", answers).await;
        fx.ask_here("Show me").await;
        fx.serve(looked(runs(false))).await;
        fx.request().await;
        assert_eq!(fx.app.post(&fx.path("/stop"), json!({})).await.0, 200);
        fx.ended().await;
        fx.ask_here("Look again").await;
        fx.serve(looked(runs(false))).await;
        fx.ended().await;
        let told = fx.told(2);
        let last = told.last().unwrap();
        assert!(
            last.starts_with("Look 2 at /runs:\ntitle: Runs"),
            "{told:?}"
        );
    });
}

/// An act that ends in an error says what is sure: without `done` nothing is, and the model
/// must look first; with it, the steps before were done and the one that broke may have been.
#[test]
fn an_act_that_broke_says_only_what_is_sure() {
    run(async {
        let click = json!({"do": "click", "ref": "e1"});
        let two = || call("app_act", json!({ "steps": [click, click] }));
        let look = || call("app_look", json!({}));
        let answers = vec![look(), two(), two(), look(), two(), text("Ok.")];
        let fx = Fx::new("appbroke", answers).await;
        fx.ask_here("Open it twice").await;
        let closed = json!({"error": "The page was closed or reloaded while it worked."});
        let partly = json!({"done": 1, "error": "e1 is gone.", "look": runs(false)});
        for result in [looked(runs(false)), closed, looked(runs(false)), partly] {
            fx.serve(result).await;
        }
        fx.ended().await;
        let told = fx.told(5);
        let says = |n: usize, what: &str| assert!(told[n].contains(what), "{n}: {told:?}");
        says(1, "unknown how many of the 2 steps were done");
        says(1, "Look at the page (app_look)");
        says(2, "Look at it (app_look) first");
        says(4, "Did 1 of 2 steps for sure; step 2 didn't work");
        says(4, "may have been done");
    });
}

/// A page that reconnects gets the list with the whole conversation, then each change to it.
#[test]
fn a_page_that_reconnects_sees_what_waits() {
    run(async {
        let fx = Fx::new("appfollow", vec![call("app_look", json!({})), text("Ok.")]).await;
        fx.ask_here("Look").await;
        let call = fx.request().await;
        let mut events = Events::open(&fx).await;
        let first = events.next().await;
        assert_eq!(first["type"], "session");
        assert_eq!(first["ui"], json!([{"call": call, "page": TAB}]));
        fx.serve(looked(runs(false))).await;
        assert_eq!(events.next_ui().await, json!([]));
        fx.ended().await;
    });
}

/// That a call runs is saved before it does: if shaked stops meanwhile, nobody is told that it
/// still waited and never ran.
#[test]
fn a_call_that_runs_after_a_yes_is_saved_as_running() {
    run(async {
        let answers = vec![call("app_look", json!({})), click("e2"), text("Done.")];
        let fx = Fx::new("appsaved", answers).await;
        fx.ask_here("Press it").await;
        fx.serve(looked(runs(false))).await;
        let item = fx.waiting().await;
        let restarted = async || {
            let store = records(&fx.app.state.store);
            let saved = store.assistant_session(&fx.id).await.unwrap();
            let (title, doc) = saved.unwrap();
            let back = Session::open(&fx.id, &title, &doc).unwrap();
            let told = back.messages().pop().unwrap()["content"][0]["content"].clone();
            told.as_str().unwrap().to_string()
        };
        let waited = restarted().await;
        assert!(waited.contains("never ran"), "{waited}");
        fx.decide(&item, true, None).await;
        let call = fx.request().await;
        let running = restarted().await;
        assert!(running.contains("may have happened"), "{running}");
        assert_eq!(fx.take(&call, TAB).await.0, 200);
        fx.report(&call, TAB, looked(runs(false))).await;
        fx.ended().await;
    });
}

/// One step that may change something asks the person once for all, and runs once after a yes.
#[test]
fn a_step_that_asks_waits_for_a_yes_then_runs_once() {
    run(async {
        let answers = vec![call("app_look", json!({})), click("e2"), text("Done.")];
        let fx = Fx::new("appyes", answers).await;
        fx.ask_here("Press it").await;
        fx.serve(looked(runs(false))).await;
        let item = fx.waiting().await;
        let facts = [
            "On the page /runs:",
            r#"1. Click the button "button e2" in "Order desk""#,
        ];
        assert_eq!(item["approval"], json!({"access": "app", "facts": facts}));
        let before = fx.view().await["ui"].clone();
        assert_eq!(before, json!([]), "nothing waits before a yes");
        fx.decide(&item, true, None).await;
        let call = fx.request().await;
        let (_, work) = fx.take(&call, TAB).await;
        let step = json!({"do": "click", "control": control("e2", "button", "asks")});
        let act = json!({"path": "/runs", "steps": [step]});
        let agreed = json!({"do": {"act": act}, "agreed": true, "warned": false});
        assert_eq!(work, agreed);
        let done = json!({"done": 1, "look": runs(false)});
        assert_eq!(fx.report(&call, TAB, done).await.0, 200);
        fx.ended().await;
        let told = fx.told(2);
        assert!(told[1].starts_with("The person agreed") && told[1].contains("Did 1 step."));
        assert_eq!(fx.take(&call, TAB).await.0, 409, "once");
    });
}

/// A step that only changes what is shown runs at once, unless there is unsaved work: then it
/// asks, and the card and the request say that work may be lost.
#[test]
fn a_free_step_asks_only_when_there_is_unsaved_work() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            click("e1"),
            click("e1"),
            text("Done."),
        ];
        let fx = Fx::new("appdirty", answers).await;
        fx.ask_here("Open it").await;
        fx.serve(looked(runs(false))).await;
        let work = fx.serve(json!({"done": 1, "look": runs(true)})).await;
        assert_eq!(work["agreed"], false);
        let item = fx.waiting().await;
        let facts = item["approval"]["facts"].to_string();
        assert!(facts.contains("You have unsaved changes on this page. They may be lost."));
        fx.decide(&item, true, None).await;
        let work = fx.serve(json!({"done": 1, "look": runs(false)})).await;
        assert_eq!(
            (&work["agreed"], &work["warned"]),
            (&json!(true), &json!(true))
        );
        let view = fx.ended().await;
        let asked: Vec<&Value> = of(&view, "tool").iter().map(|t| &t["approval"]).collect();
        assert!(asked[1].is_null() && !asked[2].is_null(), "{asked:?}");
    });
}

/// The pages that hold keys and the assistant's own permissions can be opened and pointed at,
/// never acted on, not even with a free link.
#[test]
fn nothing_on_the_pages_that_hold_keys_is_acted_on() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            click("e1"),
            call(
                "app_point",
                json!({"ref": "e1", "note": "Add your key here"}),
            ),
            text("Over to you."),
        ];
        let fx = Fx::new("appkeys", answers).await;
        fx.ask_here("Add my key").await;
        let keys = page("/settings/keys", &[control("e1", "link", "free")], false);
        fx.serve(looked(keys)).await;
        let work = fx.serve(json!({})).await;
        assert_eq!(work["do"]["point"]["control"]["ref"], "e1");
        let view = fx.ended().await;
        let tools = of(&view, "tool");
        assert_eq!(tools[1]["state"], "failed");
        assert!(tools[1]["approval"].is_null(), "nobody is asked");
        let told = fx.told(3);
        assert!(
            told[1].contains("Nothing can be done on /settings/keys"),
            "{told:?}"
        );
        assert!(told[2].contains("Pointed it out"), "{told:?}");
    });
}

/// A ref from no look, or from an older one, is refused before anything reaches the page.
#[test]
fn an_unknown_or_outdated_ref_is_refused() {
    run(async {
        let answers = vec![
            click("e1"),
            call("app_look", json!({})),
            call("app_look", json!({})),
            click("e2"),
            text("Ok."),
        ];
        let fx = Fx::new("appref", answers).await;
        fx.ask_here("Press it").await;
        fx.serve(looked(runs(false))).await;
        let moved = page("/runs", &[control("e1", "link", "free")], false);
        fx.serve(looked(moved)).await;
        let view = fx.ended().await;
        assert!(of(&view, "tool").iter().all(|t| t["approval"].is_null()));
        let told = fx.told(4);
        assert!(told[0].contains("Look at it (app_look) first"), "{told:?}");
        assert!(
            told[3].contains("There is no e2 in your last look"),
            "{told:?}"
        );
    });
}

/// Two app calls in one reply act on one page in order, after the calls that only read, never
/// beside another; paths that aren't the app's never reach the page.
#[test]
fn app_calls_in_one_reply_run_one_after_the_other() {
    run(async {
        let worlds = json!({"name": "worlds_list", "arguments": {}});
        let reply = calls(&[
            ("a", "app_look", json!({})),
            ("b", "app_open", json!({"path": "//evil.example/x"})),
            ("c", "use_operation", worlds),
            ("d", "app_open", json!({"path": "/runs"})),
        ]);
        let fx = Fx::new("apptwo", vec![reply, text("Ok.")]).await;
        fx.ask_here("Look around").await;
        fx.request().await;
        let view = fx.view().await;
        assert_eq!(of(&view, "tool")[2]["state"], "done", "the read ran first");
        assert_eq!(view["ui"].as_array().unwrap().len(), 1);
        fx.serve(looked(runs(false))).await;
        let work = fx.serve(looked(runs(false))).await;
        assert_eq!(work["do"], json!({"open": {"path": "/runs"}}));
        fx.ended().await;
        let told = fx.told(1);
        assert!(told[0].starts_with("Look 1 at /runs:"), "{told:?}");
        assert!(told[1].contains("Give a path of this app"), "{told:?}");
        assert!(told[2].contains("larkspur-plant"));
        assert!(
            told[3].starts_with("Opened /runs.\n\nLook 2 at /runs: nothing changed"),
            "{told:?}"
        );
    });
}

/// Without a shared screen the page is never read: looking is refused, and opening says only
/// where it went. A question from elsewhere can't use the app at all.
#[test]
fn without_a_shared_screen_nothing_is_read() {
    run(async {
        let answers = vec![
            call("app_look", json!({})),
            call("app_open", json!({"path": "/runs"})),
            text("Opened."),
            call("app_look", json!({})),
            text("Can't."),
        ];
        let fx = Fx::new("appshared", answers).await;
        assert_eq!(fx.ask_in(Some(TAB), false, "Open the runs").await.0, 200);
        let work = fx.serve(looked(runs(false))).await;
        assert_eq!(work["do"], json!({"open": {"path": "/runs"}}));
        fx.ended().await;
        let told = fx.told(2);
        assert!(told[0].contains("doesn't share their screen"), "{told:?}");
        assert!(
            told[1].starts_with("Opened /runs. The person doesn't share"),
            "{told:?}"
        );
        assert!(!told[1].contains("Order desk"), "{told:?}");
        assert_eq!(fx.ask_in(None, true, "Look").await.0, 200);
        fx.ended().await;
        assert!(fx
            .told(4)
            .last()
            .unwrap()
            .contains("didn't come from a page"));
    });
}

/// A point that waits for the person may take much longer than any other request.
#[test]
fn a_point_that_waits_for_next_may_take_longer() {
    run(async {
        let point = json!({"note": "Press Next when you've read this.", "wait": true});
        let fx = Fx::new("apppoint", vec![call("app_point", point), text("Ok.")]).await;
        fx.limits(5_000, 100, 10_000);
        fx.ask_here("Show me").await;
        let call = fx.request().await;
        let (_, work) = fx.take(&call, TAB).await;
        assert_eq!(work["do"]["point"]["wait"], true);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(fx.report(&call, TAB, looked(runs(false))).await.0, 200);
        fx.ended().await;
        assert!(fx.told(1)[0].starts_with("The person pressed Next."));
    });
}

/// Whatever a page sends is bounded before the model reads it, and so is a tab id.
#[test]
fn what_a_page_sends_is_bounded() {
    run(async {
        let fx = Fx::new("appbounds", vec![call("app_look", json!({})), text("Ok.")]).await;
        let long = "x".repeat(100);
        assert_eq!(fx.ask_in(Some(&long), true, "Look").await.0, 400);
        fx.ask_here("Look").await;
        let mut huge = runs(false);
        huge["lines"] = json!(vec!["A line of the page."; 50_000]);
        huge["error_details"] = json!("ignored");
        fx.serve(looked(huge)).await;
        fx.ended().await;
        let told = &fx.told(1)[0];
        assert!(told.len() < 16_000, "{}", told.len());
        assert!(told.contains("more than fits"));
    });
}
