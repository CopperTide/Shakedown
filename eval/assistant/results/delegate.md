| Configuration | Facts right (95% range) | Answers all right | Used delegate | Subagents | Claims verified | Cost (95% range, by question) | Cached | Cached where warm applies (answers) | Median time |
|---|---|---|---|---|---|---|---|---|---|
| full | 90 of 90 (96% to 100%) | 12 of 12 | 5 of 12 | 15 | 13 of 58 | $0.088 ($0.020 to $0.157) | 75% | 71% (5) | 14 s |
| cold | 90 of 90 (96% to 100%) | 12 of 12 | 6 of 12 | 18 | 15 of 69 | $0.082 ($0.016 to $0.148) | 81% | 78% (6) | 24 s |
| no_delegate | 90 of 90 (96% to 100%) | 12 of 12 | 0 of 12 | 0 | 0 of 0 | $0.038 ($0.019 to $0.056) | 79% | - | 14 s |

Facts right on runs with a planted disruption: 0 of 0 (0% to 100%); without one: 270 of 270 (99% to 100%).
The range of facts treats every fact as independent; facts of one answer are not, so it is too narrow. The cost range draws whole questions. `cold` differs from `full` only in answers where warm applies: a delegate call with 3 or more tasks of one agent.
Not counted, asked again: none.
