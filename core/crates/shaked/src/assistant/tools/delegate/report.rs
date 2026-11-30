//! A subagent's report: its answer, the claims it rests on and what is still open. Each quote is
//! looked up in its step with the code that checks diagnoses. A report is never refused for a
//! quote that isn't there: the claim is marked unverified, so the parent knows what is proven.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::super::diagnosis::{list, quote_problem, step, strict, text};
use crate::{ops::OpCtx, trace::Trace};

pub const REPORT: &str = "report";

/// What a claim without evidence is told.
const NO_EVIDENCE: &str = "it has no evidence";

pub(super) fn spec() -> Value {
    let about =
        "Ends your work with your report to the assistant. Call it once, at the end, alone. \
Every quote is looked up in its step: copy the words exactly.";
    let properties = json!({
        "answer": text("The answer to your task, in a few sentences, with exact ids, numbers and step numbers."),
        "claims": list("Each fact the answer rests on.", json!({
            "claim": text("One fact, in one sentence."),
            "evidence": list("Quotes that prove it; none if you have none.", json!({
                "branch": text("The run's branch."),
                "step": step("The step's number."),
                "quote": text("Words copied exactly from that step, at least 8 characters.")})),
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
    /// True when it has evidence and every quote is in its step. Never the subagent's to say.
    #[serde(skip_deserializing)]
    pub verified: bool,
    /// Why it isn't verified, when it has no evidence at all.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub branch: String,
    pub step: i64,
    pub quote: String,
    /// Why it doesn't hold, when it doesn't.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The report in `input`, every claim marked; `Err` says what to fix in a report that doesn't
/// fit the tool.
pub(super) async fn checked(ctx: &OpCtx<'_>, input: Value) -> Result<Report, String> {
    let mut report: Report =
        serde_json::from_value(input).map_err(|e| format!("the report doesn't fit: {e}"))?;
    if report.answer.trim().is_empty() {
        return Err("the report has no answer; say what you found, even if it is little".into());
    }
    let traces = traces(ctx, &report).await;
    for claim in &mut report.claims {
        mark(claim, &traces);
    }
    Ok(report)
}

/// The run of each branch the report quotes, or why it can't be read.
async fn traces(ctx: &OpCtx<'_>, report: &Report) -> HashMap<String, Result<Trace, String>> {
    let mut out = HashMap::new();
    let quotes = report.claims.iter().flat_map(|c| &c.evidence);
    for quote in quotes {
        if !out.contains_key(&quote.branch) {
            let trace = Trace::load(ctx, &quote.branch).await;
            let trace = trace.map_err(|e| e.message().to_string());
            out.insert(quote.branch.clone(), trace);
        }
    }
    out
}

fn mark(claim: &mut Claim, traces: &HashMap<String, Result<Trace, String>>) {
    for quote in &mut claim.evidence {
        quote.problem = match &traces[&quote.branch] {
            Ok(trace) => quote_problem(trace, quote.step, &quote.quote),
            Err(why) => Some(why.clone()),
        };
    }
    let holds = claim.evidence.iter().all(|q| q.problem.is_none());
    claim.verified = holds && !claim.evidence.is_empty();
    claim.problem = claim.evidence.is_empty().then(|| NO_EVIDENCE.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BranchStatus, EventKind};
    use crate::testkit;

    fn traces() -> HashMap<String, Result<Trace, String>> {
        let call = json!({"name": "return_items", "result": "{\"status\": \"return requested\"}"});
        let trace = Trace {
            branch: testkit::branch(BranchStatus::Failed),
            events: vec![testkit::event(
                17,
                Some("resolver"),
                EventKind::ToolCall,
                call,
            )],
            ticket: None,
        };
        let gone = Err("there is no branch gone".to_string());
        HashMap::from([("b".into(), Ok(trace)), ("gone".into(), gone)])
    }

    fn claim(evidence: &[(&str, i64, &str)]) -> Claim {
        let quote = |(branch, step, quote): &(&str, i64, &str)| json!({"branch": branch, "step": step, "quote": quote});
        let written =
            json!({"claim": "c", "evidence": evidence.iter().map(quote).collect::<Vec<_>>()});
        let mut claim: Claim = serde_json::from_value(written).unwrap();
        mark(&mut claim, &traces());
        claim
    }

    /// A claim is verified only when it has evidence and every quote is in its step.
    #[test]
    fn a_claim_is_verified_only_by_quotes_that_are_there() {
        assert!(claim(&[("b", 17, "return requested")]).verified);
        let made_up = claim(&[("b", 17, "return requested"), ("b", 17, "exchange made")]);
        assert!(!made_up.verified);
        assert!(made_up.evidence[1]
            .problem
            .as_ref()
            .unwrap()
            .contains("doesn't contain"));
        assert_eq!(made_up.evidence[0].problem, None);
        let bare = claim(&[]);
        assert_eq!(
            (bare.verified, bare.problem.as_deref()),
            (false, Some(NO_EVIDENCE))
        );
        let gone = claim(&[("gone", 1, "return requested")]);
        assert!(!gone.verified && gone.evidence[0].problem.is_some());
    }

    /// Whether a claim holds is never the subagent's to say.
    #[test]
    fn a_report_can_not_mark_its_own_claims() {
        let said = json!({"answer": "a", "claims": [{"claim": "c", "evidence": [], "verified": true}],
            "open_questions": []});
        assert!(serde_json::from_value::<Report>(said).is_err());
    }

    #[test]
    fn the_report_tool_is_strict() {
        let spec = spec();
        assert_eq!(spec["strict"], true);
        let required = spec["input_schema"]["required"].to_string();
        for field in ["answer", "claims", "open_questions"] {
            assert!(required.contains(field), "{field}");
        }
    }
}
