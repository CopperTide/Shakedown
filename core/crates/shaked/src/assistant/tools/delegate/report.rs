//! A subagent's report: its answer, the claims it rests on and what is still open. Each quote is
//! looked up where it says it is: in a step of a run (with the code that checks diagnoses), in
//! lines of Shakedown's docs, or in an experiment's results. A report is never refused for a
//! quote that doesn't hold: the claim is marked unverified, so the parent knows what is proven.
//!
//! A verified claim proves that each of its quotes is written where it says, says something (two
//! words at least) and, in a run, isn't in many of its steps. It can't prove that the quotes
//! support the claim, nor that the answer follows from the claims.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::super::diagnosis::{
    in_a_value, list, plain, quote_problem, says_nothing, step, strict, text, too_common,
};
use crate::{library::Library, ops::docs_ops::library, ops::OpCtx, trace::Trace};

pub const REPORT: &str = "report";
/// The most lines one quote from the docs may name.
pub const MAX_DOC_LINES: usize = 60;
/// The most runs, and the most experiments, one report's quotes are looked up in.
const MAX_SOURCES: usize = 6;

/// What a claim without evidence is told.
const NO_EVIDENCE: &str = "it has no evidence";

pub(super) fn spec() -> Value {
    let about =
        "Ends your work with your report to the assistant. Call it once, at the end, alone. \
Every quote is looked up where it says it is: copy the words exactly.";
    let quote = || text("Words copied exactly from there: at least two, and specific.");
    let properties = json!({
        "answer": text("The answer to your task, in a few sentences, with exact ids, numbers and step numbers."),
        "claims": list("Each fact the answer rests on.", json!({
            "claim": text("One fact, in one sentence."),
            "evidence": list("Quotes from steps of runs; none if you have none.", json!({
                "branch": text("The run's branch."),
                "step": step("The step's number."),
                "quote": quote()})),
            "docs": list("Quotes from Shakedown's docs; none if you have none.", json!({
                "file": text("The file, as docs_search names it."),
                "from": step("Its first line."),
                "to": step("Its last line."),
                "quote": quote()})),
            "results": list("Quotes from experiments_results; none if you have none.", json!({
                "experiment": text("The experiment's id."),
                "quote": quote()})),
        })),
        "open_questions": {"type": "array", "items": {"type": "string"},
            "description": "What you couldn't settle, and what would settle it."},
    });
    strict(REPORT, about, properties)
}

/// A report as the subagent wrote it and, once checked, with what holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub answer: String,
    #[serde(default)]
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub open_questions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub claim: String,
    #[serde(default)]
    pub evidence: Vec<Quote>,
    #[serde(default)]
    pub docs: Vec<DocQuote>,
    #[serde(default)]
    pub results: Vec<ResultQuote>,
    /// True when it has evidence and every quote holds. Never the subagent's to say.
    #[serde(skip_deserializing)]
    pub verified: bool,
    /// Why it isn't verified, when it has no evidence at all.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A quote from a step of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub branch: String,
    pub step: i64,
    pub quote: String,
    /// Why it doesn't hold, when it doesn't.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Where the person sees it, when it holds.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// A quote from lines of Shakedown's docs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocQuote {
    pub file: String,
    pub from: usize,
    pub to: usize,
    pub quote: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// There is no page of the docs in the app: the address that gives the lines as JSON.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// A quote from an experiment's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultQuote {
    pub experiment: String,
    pub quote: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// Where a quote can be seen, or why it doesn't hold.
type Found = Result<String, String>;

fn mark(problem: &mut Option<String>, page: &mut Option<String>, found: Found) {
    (*page, *problem) = match found {
        Ok(at) => (Some(at), None),
        Err(why) => (None, Some(why)),
    };
}

/// The report in `input`, every claim marked; `Err` says what to fix in a report that doesn't
/// fit the tool.
pub(super) async fn checked(ctx: &OpCtx<'_>, input: Value) -> Result<Report, String> {
    let mut report: Report =
        serde_json::from_value(input).map_err(|e| format!("the report doesn't fit: {e}"))?;
    if report.answer.trim().is_empty() {
        return Err("the report has no answer; say what you found, even if it is little".into());
    }
    mark_steps(ctx, &mut report.claims).await;
    mark_docs(&mut report.claims).await;
    mark_results(ctx, &mut report.claims).await;
    report.claims.iter_mut().for_each(Claim::settle);
    Ok(report)
}

/// Each name once, in the order they come.
fn once<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for name in names {
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

fn too_many(what: &str) -> String {
    format!("too many {what}: only the first {MAX_SOURCES} a report names are checked")
}

/// Looks up each quote from a run in its step, one run at a time, at most [`MAX_SOURCES`].
async fn mark_steps(ctx: &OpCtx<'_>, claims: &mut [Claim]) {
    let branches = once(claims.iter().flat_map(|c| &c.evidence).map(|q| &q.branch));
    for (n, branch) in branches.into_iter().enumerate() {
        let trace = match n < MAX_SOURCES {
            true => (Trace::load(ctx, &branch).await).map_err(|e| e.message().to_string()),
            false => Err(too_many("branches")),
        };
        let quotes = claims.iter_mut().flat_map(|c| &mut c.evidence);
        for q in quotes.filter(|q| q.branch == branch) {
            let found = in_step(&trace, q);
            mark(&mut q.problem, &mut q.page, found);
        }
    }
}

/// Whether `q` holds in its step of `trace`: there, saying something, and specific to it.
fn in_step(trace: &Result<Trace, String>, q: &Quote) -> Found {
    let trace = trace.as_ref().map_err(Clone::clone)?;
    let problem = quote_problem(trace, q.step, &q.quote).or_else(|| too_common(trace, &q.quote));
    problem.map_or_else(|| Ok(trace.page(Some(q.step))), Err)
}

/// Looks up each quote from the docs in the lines it names.
async fn mark_docs(claims: &mut [Claim]) {
    let library = library().await.map_err(|e| e.message().to_string());
    for d in claims.iter_mut().flat_map(|c| &mut c.docs) {
        let found = match &library {
            Ok(library) => in_lines(library, d),
            Err(why) => Err(why.clone()),
        };
        mark(&mut d.problem, &mut d.page, found);
    }
}

/// Whether `d` holds: at most [`MAX_DOC_LINES`] lines of Shakedown's own docs that say it.
fn in_lines(library: &Library, d: &DocQuote) -> Found {
    let lines = (d.to + 1).saturating_sub(d.from);
    if d.from == 0 || lines == 0 || lines > MAX_DOC_LINES {
        return Err(format!(
            "name 1 to {MAX_DOC_LINES} lines, from the first to the last"
        ));
    }
    let excerpt = library.read(&d.file, d.from, lines);
    let excerpt = excerpt.ok_or_else(|| format!("the docs have no file {:?}", d.file))?;
    if excerpt.note.is_some() {
        return Err(format!("{} isn't Shakedown's documentation", d.file));
    }
    if let Some(why) = says_nothing(&d.quote) {
        return Err(format!("the quote {why}"));
    }
    if !plain(&excerpt.text).contains(&plain(&d.quote)) {
        let [from, to] = excerpt.lines;
        return Err(format!(
            "lines {from} to {to} of {} don't contain {:?}",
            d.file, d.quote
        ));
    }
    let file = escaped(&d.file);
    Ok(format!(
        "/api/docs/read?file={file}&from={}&lines={lines}",
        d.from
    ))
}

/// Looks up each quote from results in its experiment's, one experiment at a time, at most
/// [`MAX_SOURCES`].
async fn mark_results(ctx: &OpCtx<'_>, claims: &mut [Claim]) {
    let ids = once(
        claims
            .iter()
            .flat_map(|c| &c.results)
            .map(|q| &q.experiment),
    );
    for (n, id) in ids.into_iter().enumerate() {
        let results = match n < MAX_SOURCES {
            true => results_of(ctx, &id).await,
            false => Err(too_many("experiments")),
        };
        let quotes = claims.iter_mut().flat_map(|c| &mut c.results);
        for q in quotes.filter(|q| q.experiment == id) {
            let found = in_results(&results, q);
            mark(&mut q.problem, &mut q.page, found);
        }
    }
}

async fn results_of(ctx: &OpCtx<'_>, id: &str) -> Result<Value, String> {
    let op = crate::ops::find("experiments.results").ok_or("experiments can't be read here")?;
    let read = (op.run)(ctx, op, json!({ "id": id })).await;
    read.map_err(|e| e.message().to_string())
}

/// Whether `q` holds in `results`: in a value, or in a part of them as JSON, saying something.
fn in_results(results: &Result<Value, String>, q: &ResultQuote) -> Found {
    let results = results.as_ref().map_err(Clone::clone)?;
    if let Some(why) = says_nothing(&q.quote) {
        return Err(format!("the quote {why}"));
    }
    match in_a_value(results, &plain(&q.quote)) {
        true => Ok(format!("/experiments/{}", q.experiment)),
        false => Err(format!(
            "the results of {} don't contain {:?}",
            q.experiment, q.quote
        )),
    }
}

/// `text` for a query string: anything but letters, digits and `-._~/` as `%XX`.
fn escaped(text: &str) -> String {
    let keep = |b: u8| b.is_ascii_alphanumeric() || b"-._~/".contains(&b);
    (text.bytes())
        .map(|b| match keep(b) {
            true => (b as char).to_string(),
            false => format!("%{b:02X}"),
        })
        .collect()
}

impl Claim {
    /// Verified when it has evidence of any kind and every quote holds.
    fn settle(&mut self) {
        let steps = self.evidence.iter().map(|q| &q.problem);
        let docs = self.docs.iter().map(|q| &q.problem);
        let results = self.results.iter().map(|q| &q.problem);
        let all: Vec<&Option<String>> = steps.chain(docs).chain(results).collect();
        self.verified = !all.is_empty() && all.iter().all(|p| p.is_none());
        self.problem = all.is_empty().then(|| NO_EVIDENCE.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BranchStatus, EventKind};
    use crate::testkit;

    fn trace(extra: usize) -> Trace {
        let call = json!({"name": "return_items", "result": "{\"status\": \"return requested\"}"});
        let other = json!({"name": "look", "result": "{\"status\": \"ok\"}"});
        let mut events = vec![testkit::event(
            17,
            Some("resolver"),
            EventKind::ToolCall,
            call,
        )];
        let others = (0..extra)
            .map(|i| testkit::event(20 + i as i64, Some("a"), EventKind::ToolCall, other.clone()));
        events.extend(others);
        Trace {
            branch: testkit::branch(BranchStatus::Failed),
            events,
            ticket: None,
        }
    }

    /// A claim marked against `trace`, or against a branch that can't be read.
    fn claim(trace: &Result<Trace, String>, evidence: &[(i64, &str)]) -> Claim {
        let quote =
            |(step, quote): &(i64, &str)| json!({"branch": "b", "step": step, "quote": quote});
        let written =
            json!({"claim": "c", "evidence": evidence.iter().map(quote).collect::<Vec<_>>()});
        let mut claim: Claim = serde_json::from_value(written).unwrap();
        for q in &mut claim.evidence {
            let found = in_step(trace, q);
            mark(&mut q.problem, &mut q.page, found);
        }
        claim.settle();
        claim
    }

    /// A claim is verified only when it has evidence and every quote is in its step; each that
    /// holds says where it can be seen.
    #[test]
    fn a_claim_is_verified_only_by_quotes_that_are_there() {
        let run = Ok(trace(0));
        let holds = claim(&run, &[(17, "return requested")]);
        assert!(holds.verified);
        assert!(holds.evidence[0]
            .page
            .as_ref()
            .unwrap()
            .ends_with("?step=17"));
        let made_up = claim(&run, &[(17, "return requested"), (17, "exchange made")]);
        assert!(!made_up.verified);
        let problem = made_up.evidence[1].problem.as_ref().unwrap();
        assert!(problem.contains("doesn't contain") && made_up.evidence[1].page.is_none());
        assert_eq!(made_up.evidence[0].problem, None);
        let bare = claim(&run, &[]);
        assert_eq!(
            (bare.verified, bare.problem.as_deref()),
            (false, Some(NO_EVIDENCE))
        );
        let gone = claim(
            &Err("there is no branch gone".into()),
            &[(1, "return requested")],
        );
        assert!(!gone.verified && gone.evidence[0].problem.is_some());
    }

    /// A field's name alone, or words in many of the run's steps, prove nothing about one step;
    /// an id with its field does.
    #[test]
    fn a_quote_must_say_something_about_its_step() {
        let run = Ok(trace(5));
        assert!(!claim(&run, &[(17, "\"result\"")]).verified);
        let common = claim(&run, &[(20, "\"status\": \"ok\"")]);
        assert!(common.evidence[0]
            .problem
            .as_ref()
            .unwrap()
            .contains("isn't specific"));
        assert!(claim(&run, &[(17, "\"name\":\"return_items\"")]).verified);
    }

    /// Lines of the docs hold a quote only when they are few, Shakedown's own and say it.
    #[test]
    fn a_quote_from_the_docs_is_looked_up_in_its_lines() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.md"),
            "# A\nAgents connect over the protocol.\n",
        )
        .unwrap();
        let own = Library::of(&[("shakedown".into(), dir.path().into())]);
        let other = Library::of(&[("other".into(), dir.path().into())]);
        let doc = |from, to, quote: &str| DocQuote {
            file: "shakedown/a.md".into(),
            from,
            to,
            quote: quote.into(),
            problem: None,
            page: None,
        };
        let page = in_lines(&own, &doc(1, 2, "connect over the protocol")).unwrap();
        assert_eq!(page, "/api/docs/read?file=shakedown/a.md&from=1&lines=2");
        assert!(in_lines(&own, &doc(1, 2, "connect over the web")).is_err());
        assert!(in_lines(&own, &doc(1, 99, "connect over the protocol")).is_err());
        let elsewhere = DocQuote {
            file: "other/a.md".into(),
            ..doc(1, 2, "connect over the protocol")
        };
        assert!(in_lines(&other, &elsewhere)
            .unwrap_err()
            .contains("isn't Shakedown's"));
    }

    /// Whether a claim holds is never the subagent's to say.
    #[test]
    fn a_report_can_not_mark_its_own_claims() {
        let said = json!({"answer": "a", "claims": [{"claim": "c", "evidence": [], "verified": true}],
            "open_questions": []});
        assert!(serde_json::from_value::<Report>(said).is_err());
        let paged = json!({"answer": "a", "claims": [{"claim": "c", "evidence": [
            {"branch": "b", "step": 1, "quote": "q", "page": "/x"}]}], "open_questions": []});
        assert!(serde_json::from_value::<Report>(paged).is_err());
    }

    #[test]
    fn the_report_tool_is_strict() {
        let spec = spec();
        assert_eq!(spec["strict"], true);
        let required = spec["input_schema"]["required"].to_string();
        for field in ["answer", "claims", "open_questions"] {
            assert!(required.contains(field), "{field}");
        }
        let claim = &spec["input_schema"]["properties"]["claims"]["items"]["required"];
        assert_eq!(claim.as_array().unwrap().len(), 4, "{claim}");
    }
}
