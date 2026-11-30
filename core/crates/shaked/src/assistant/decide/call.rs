//! One call to the decisions API: its questions, its exact bytes, and how its answers are read.
//!
//! The order of the keys is the order the model reads steps, options and questions in, so a
//! body is made from lists, never from a JSON value, which sorts its keys.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use super::MODEL;

/// The most questions of one call: a host refused 65.
pub const MAX_QUESTIONS: usize = 64;

/// A typed question, as it is sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Question {
    /// How likely something is. The answer is the probability of `true`.
    Noul {
        instructions: String,
        criteria: YesNo,
    },
    /// Which one of some options, each with what it means.
    Choice {
        #[serde(serialize_with = "in_order")]
        criteria: Vec<(String, String)>,
        instructions: String,
    },
}

/// What the two answers of a [`Question::Noul`] mean.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct YesNo {
    #[serde(rename = "true")]
    pub yes: &'static str,
    #[serde(rename = "false")]
    pub no: &'static str,
}

/// An answer as the API gives it, and nothing else: a field more or less makes it no answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Answer {
    Noul {
        noul: f64,
    },
    Choice {
        choice: String,
        probabilities: BTreeMap<String, f64>,
        confidence: f64,
    },
}

/// The answer to each question of a call, by its name.
pub type Answers = BTreeMap<String, Answer>;

#[derive(Serialize)]
struct Body<'a, S> {
    model: &'a str,
    state: &'a S,
    #[serde(serialize_with = "in_order")]
    questions: &'a [(String, Question)],
    provider: Hosts,
}

/// Only hosts that don't keep or train on what they are sent.
#[derive(Serialize)]
struct Hosts {
    data_collection: &'static str,
}

/// `pairs` as a JSON object with its keys in this order.
pub fn in_order<V: Serialize, S: Serializer>(
    pairs: &[(String, V)],
    to: S,
) -> Result<S::Ok, S::Error> {
    to.collect_map(pairs.iter().map(|(k, v)| (k, v)))
}

/// A call that can be made, and the only answers that count for it.
#[derive(Debug)]
pub struct Call {
    questions: Vec<(String, Question)>,
    body: String,
}

impl Call {
    /// `questions` about `state`; `None` when there are none, more than one call takes, or two
    /// names (of questions, or of a question's options) the answers couldn't tell apart.
    pub fn new(state: &impl Serialize, questions: Vec<(String, Question)>) -> Option<Call> {
        let fits = (1..=MAX_QUESTIONS).contains(&questions.len());
        let options = |q: &Question| match q {
            Question::Choice { criteria, .. } => !criteria.is_empty() && distinct(criteria),
            Question::Noul { .. } => true,
        };
        if !fits || !distinct(&questions) || !questions.iter().all(|(_, q)| options(q)) {
            return None;
        }
        let body = Body {
            model: MODEL,
            state,
            questions: &questions,
            provider: Hosts {
                data_collection: "deny",
            },
        };
        let body = serde_json::to_string(&body).ok()?;
        Some(Call { questions, body })
    }

    /// Exactly what is sent: the model, the state, the questions and what hosts may do.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// `given` as the answers to this call; `None` when anything in it is unexpected.
    pub fn answers(&self, given: Value) -> Option<Answers> {
        let answers: Answers = serde_json::from_value(given).ok()?;
        self.accepts(&answers).then_some(answers)
    }

    /// True when `answers` has one right kind of answer to each question, and no other.
    pub fn accepts(&self, answers: &Answers) -> bool {
        let answered = |(name, q): &(String, Question)| {
            let answer = answers.get(name);
            answer.is_some_and(|a| fits(q, a))
        };
        answers.len() == self.questions.len() && self.questions.iter().all(answered)
    }
}

/// True when each name in `pairs` is there once.
fn distinct<V>(pairs: &[(String, V)]) -> bool {
    let names: HashSet<&String> = pairs.iter().map(|(name, _)| name).collect();
    names.len() == pairs.len()
}

/// True when `answer` is of the question's kind, its numbers are probabilities, and a choice is
/// between exactly the options that were offered and is the likeliest of them.
fn fits(question: &Question, answer: &Answer) -> bool {
    match (question, answer) {
        (Question::Noul { .. }, Answer::Noul { noul }) => is_probability(*noul),
        (
            Question::Choice { criteria, .. },
            Answer::Choice {
                choice,
                probabilities,
                confidence,
            },
        ) => {
            let offered = criteria.iter().all(|(o, _)| probabilities.contains_key(o));
            let numbers = probabilities.values().all(|p| is_probability(*p));
            let best = (probabilities.get(choice))
                .is_some_and(|best| probabilities.values().all(|p| p <= best));
            let sizes = criteria.len() == probabilities.len();
            offered && sizes && numbers && best && is_probability(*confidence)
        }
        _ => false,
    }
}

fn is_probability(p: f64) -> bool {
    (0.0..=1.0).contains(&p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn noul() -> Question {
        Question::Noul {
            instructions: "Is it?".into(),
            criteria: YesNo {
                yes: "Yes.",
                no: "No.",
            },
        }
    }

    fn choice() -> Question {
        let option = |o: &str| (o.to_string(), format!("It is {o}."));
        Question::Choice {
            criteria: ["z", "a"].map(option).to_vec(),
            instructions: "Which?".into(),
        }
    }

    fn named(name: &str, question: Question) -> (String, Question) {
        (name.to_string(), question)
    }

    #[derive(Serialize)]
    struct State {
        #[serde(serialize_with = "in_order")]
        steps: Vec<(String, &'static str)>,
    }

    fn state() -> State {
        let step = |name: &str, text| (name.to_string(), text);
        State {
            steps: vec![step("s9", "first"), step("s10", "second")],
        }
    }

    /// The body is exactly this: steps, options and questions stay in the order given.
    #[test]
    fn a_body_keeps_every_order() {
        let asked = vec![named("z", noul()), named("a", choice())];
        let call = Call::new(&state(), asked).unwrap();
        assert_eq!(
            call.body(),
            "{\"model\":\"typesafe/jev-1.14\",\"state\":{\"steps\":{\"s9\":\"first\",\
             \"s10\":\"second\"}},\"questions\":{\"z\":{\"type\":\"noul\",\"instructions\":\
             \"Is it?\",\"criteria\":{\"true\":\"Yes.\",\"false\":\"No.\"}},\"a\":{\"type\":\
             \"choice\",\"criteria\":{\"z\":\"It is z.\",\"a\":\"It is a.\"},\"instructions\":\
             \"Which?\"}},\"provider\":{\"data_collection\":\"deny\"}}"
        );
    }

    /// One call takes 64 questions: a host refused 65.
    #[test]
    fn a_call_has_1_to_64_questions_with_names_of_their_own() {
        let ask = |n: usize| {
            let asked = (0..n).map(|i| named(&format!("q{i}"), noul())).collect();
            Call::new(&state(), asked)
        };
        assert!(ask(MAX_QUESTIONS).is_some() && MAX_QUESTIONS == 64);
        assert!(ask(0).is_none() && ask(65).is_none());
        let twice = vec![named("q", noul()), named("q", noul())];
        assert!(Call::new(&state(), twice).is_none());
        let options = ["none", "none"].map(|o| (o.to_string(), String::new()));
        let same = Question::Choice {
            criteria: options.to_vec(),
            instructions: String::new(),
        };
        assert!(Call::new(&state(), vec![named("q", same)]).is_none());
    }

    fn call() -> Call {
        Call::new(&state(), vec![named("n", noul()), named("c", choice())]).unwrap()
    }

    fn good() -> Value {
        json!({"n": {"type": "noul", "noul": 0.25},
            "c": {"type": "choice", "choice": "a", "probabilities": {"a": 0.75, "z": 0.25},
                "confidence": 0.5}})
    }

    /// Each part of `good` changed to something the API never said it would give.
    #[test]
    fn anything_unexpected_is_no_answer() {
        assert_eq!(call().answers(good()).unwrap().len(), 2);
        for (at, to) in [
            ("/n/noul", json!(1.01)),
            ("/n/noul", json!(-0.01)),
            ("/n/noul", json!("0.5")),
            ("/n/noul", json!(null)),
            ("/n/type", json!("choice")),
            ("/n/type", json!("score")),
            ("/n", json!({"type": "noul"})),
            ("/n", json!({"type": "noul", "noul": 0.5, "more": 1})),
            ("/n", json!(0.5)),
            ("/c/choice", json!("made-up")),
            ("/c/choice", json!("z")),
            ("/c/probabilities", json!({"a": 0.75, "made-up": 0.25})),
            ("/c/probabilities", json!({"a": 0.75, "z": 0.2, "x": 0.05})),
            ("/c/probabilities", json!({"a": 0.75})),
            ("/c/probabilities/z", json!(-0.1)),
            ("/c/probabilities/a", json!(1.5)),
            ("/c/confidence", json!(2)),
            ("/c", json!({"type": "noul", "noul": 0.5})),
        ] {
            let mut given = good();
            *given.pointer_mut(at).unwrap() = to.clone();
            assert!(call().answers(given).is_none(), "{at}: {to}");
        }
    }

    /// A question without an answer, or an answer to none, makes it no answer too.
    #[test]
    fn a_missing_or_extra_answer_is_no_answer() {
        let mut missing = good();
        missing.as_object_mut().unwrap().remove("n");
        let mut extra = good();
        extra["x"] = json!({"type": "noul", "noul": 0.5});
        for given in [
            missing,
            extra,
            json!({}),
            json!([]),
            json!("ok"),
            Value::Null,
        ] {
            assert!(call().answers(given.clone()).is_none(), "{given}");
        }
    }

    /// JSON has no NaN, but a kept or made answer could hold one.
    #[test]
    fn a_number_that_is_none_is_no_probability() {
        for p in [f64::NAN, f64::INFINITY, -0.0001, 1.0001] {
            assert!(!is_probability(p), "{p}");
        }
        assert!(is_probability(0.0) && is_probability(1.0));
    }
}
