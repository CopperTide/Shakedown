"""A generative model asked for a typed answer as JSON: the router model as a baseline
(baselines.py) and the main model of design D's cascade (decide.py). Same client, retry rule,
cost limit and pins as the decision models (client.py).
"""

import json

from client import CHAT_URL, cached_tokens, pin, provider_prefs, send
from common import tokens

# The assistant's router and the hosts it prefers (core/crates/shaked/src/assistant/models.rs).
ROUTER = {"slug": "openai/gpt-oss-120b", "hosts": ["cerebras", "groq"], "usd_in": 0.15, "usd_out": 0.60}
# Design D's main model: the assistant's default tier, through OpenRouter. Check the slug and
# price in OpenRouter's list before a run; the reported cost is what counts.
MAIN = {"slug": "anthropic/claude-sonnet-5.5", "hosts": ["anthropic"], "usd_in": 3.0, "usd_out": 15.0}
MAX_TOKENS = 4_000


def schema_for(ids, top=5):
    """The typed answer: the first cause, up to `top` steps with probabilities, and the steps
    that must be read. Enums keep every answer a step of the trace."""
    step = {"type": "string", "enum": list(ids)}
    return {
        "type": "object",
        "properties": {
            "first_cause": step,
            "probabilities": {"type": "array", "maxItems": top, "items": {
                "type": "object", "properties": {"step": step, "p": {"type": "number"}},
                "required": ["step", "p"], "additionalProperties": False}},
            "needed": {"type": "array", "items": step},
        },
        "required": ["first_cause", "probabilities", "needed"],
        "additionalProperties": False,
    }


def estimate(model, prompt_text):
    return (tokens(prompt_text) * model["usd_in"] + MAX_TOKENS * model["usd_out"]) / 1e6


def ask(model, prompt_text, ids, budget):
    """One typed answer. Returns the call record of client.send, with `answer` (the parsed
    JSON, or None) and the usage fields."""
    body = {
        "model": model["slug"],
        "messages": [{"role": "user", "content": prompt_text}],
        "response_format": {"type": "json_schema",
                            "json_schema": {"name": "steps", "strict": True, "schema": schema_for(ids)}},
        "provider": provider_prefs({"order": model["hosts"]}),
        "usage": {"include": True},
        "max_tokens": MAX_TOKENS,
    }
    got = send(CHAT_URL, body, budget, model["slug"], estimate(model, prompt_text), "choices")
    payload = got["payload"] or {}
    pin(model["slug"], payload.get("model"))
    usage = payload.get("usage") or {}
    content = ((payload.get("choices") or [{}])[0].get("message") or {}).get("content")
    try:
        answer = json.loads(content) if content else None
    except ValueError:
        answer = None
    return {**got, "answer": answer, "reported_model": payload.get("model"),
            "provider": payload.get("provider"), "input_tokens": usage.get("prompt_tokens"),
            "output_tokens": usage.get("completion_tokens"), "cached_tokens": cached_tokens(usage)}


def as_answers(answer, ids):
    """The typed JSON answer in the shape of a decision model's answers, so designs.read_a reads
    both alike. A step listed as needed reads as a `noul` of 1, any other as 0."""
    if not answer or answer.get("first_cause") not in ids:
        return {}
    probs = {p["step"]: float(p["p"]) for p in answer.get("probabilities", []) if p.get("step") in ids}
    probs.setdefault(answer["first_cause"], max(probs.values(), default=1.0))
    needed = set(answer.get("needed", []))
    out = {f"need_{sid}": {"type": "noul", "noul": float(sid in needed)} for sid in ids}
    out["first_cause"] = {"type": "choice", "choice": answer["first_cause"], "probabilities": probs}
    return out
