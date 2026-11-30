---
name: write-a-skill
description: Use when someone wants the assistant to remember how they do a kind of work, save a checklist or a procedure for later, write or fix a skill or a subagent of the project, or keep a preference. Writes a skill file that triggers at the right time and passes the loader's checks.
---
# Write a skill

A skill is the steps for one kind of work, kept in the project so every later conversation can
use it. It lives in `assistant/skills/NAME/SKILL.md`. A subagent lives in
`assistant/agents/NAME.md`. Both are in git with the project, so the team shares them.

## Skill, subagent or memory?

- A **skill** is a procedure: "how we check a refund run". Anyone working on the project benefits.
- A **subagent** is a helper that only reads, for one part of an investigation.
- The **memory** is the person's own preferences for this project: "answer in German", "our
  runs are slow on Mondays". It is not a file, so keep preferences there, with `kit_save` and
  `kind: memory`, and keep skills free of them.

## Steps

1. Ask what the work is, when it comes up, and what a good result looks like. Read an example run or
   file with them if there is one.
2. Pick a name: 1 to 40 lowercase letters, digits and dashes, such as `check-refunds`. It may not
   be the name of a built-in skill.
3. Write the description first. It decides when the skill is used, so it says when: "Use when ...".
   Name the words people use for that work. Keep it to one or two sentences.
4. Write the body in four parts: what the work is, numbered steps, what "done" means, and the
   mistakes to avoid. Name only tools, fields and pages that exist; read the files or the docs to
   check them.
5. Save it with `kit_save`: `kind: skill`, the `name`, and the whole file as `text`. The person
   sees the diff and decides. To change one later, send the whole file again.
6. Test it: start a new question with a slash and the skill's name, such as /check-refunds, and
   check that the steps work.

A project skill:

```markdown
---
name: check-refunds
description: Use when a refund run failed or someone asks whether refunds went out right. Compares each refund call with the order rows it should have changed.
---
# Check refunds

1. Read the run's overview and note every refund call and its step.
2. For each, read the order row after that step and compare the amount.
3. Report the refunds whose row didn't change, with their step numbers.

Done: every refund call is matched to its row, or named as lost.
```

A subagent that only reads, with its tier (`fast`, `main` or `deep`) and its tools:

```markdown
---
name: refund-reader
description: Reads one run and lists every refund call with its step and its result.
tier: fast
tools: [runs_overview, runs_find, runs_steps, read_run]
---
List every refund call in the branch you are given: its step, the order id and what it answered.
```

## Done

- The file was saved after the person agreed, and loads without a problem: it is listed in the
  next project brief, not under the kit files left out.

## Mistakes to avoid

- A description that says what the skill is but not when to use it. Then it is never picked.
- Steps that rely on what you know today. Write what to look up, not the answer.
- Writing into `assistant/plugins/`: plugins are packaged by hand, and `kit_save` never writes there.
- A file over 32 KB, or a link in the folder: neither is read.
- A skill that tells the assistant to skip asking first. No skill can waive an approval.
