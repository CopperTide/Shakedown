# Claims that subagents' reports verified, before and after the quote fix

The same 12 questions as `delegate.jsonl` (setting `full`, blind, Claude through OpenRouter), asked again:

| Build | What a quote of a step as shown counts for | Claims verified | Facts right |
|---|---|---|---|
| `2fc4aa23` (`delegate.jsonl`) | nothing: only a value that the step recorded | 13 of 58 | 90 of 90 |
| `638bb794` (`delegate_quotes_638bb794.jsonl`) | its words that the display can't add | 23 of 35 | 90 of 90 |
| `c802466d` (`delegate_quotes.jsonl`) | what the step recorded of it | 35 of 46 | 90 of 90 |

**This only describes what happened.** It wasn't a planned comparison. The subagents write their own claims, so each row
has other claims, and they write none when the assistant answers alone. The rule was changed after the answers of
`638bb794` were read, for example so that a whole call (`called exchange_order_items({…})`) says something. So
the last row isn't held out. The claims cover only two groups of three runs. The last change, `e3a44978` (control characters in a model's
name, Greek capitals), came after the last row and changes none of its kinds of quotes. Nobody checked whether each verified claim
is true, only that its quotes hold. What is still refused is mostly meant to be: a label alone ("handed off to the next
agent"), a status that the step doesn't record, and a field with only an id.
