---
name: write-a-skill
description: Use when someone wants the assistant to remember how they do a kind of work, save a checklist or a procedure for later, write or fix a skill or a subagent of the project, or keep a preference. Writes a file that is used at the right time and passes the loader's checks.
---
# Write a skill or a subagent

A skill is the steps for one kind of work, kept in the project so every later conversation can
use it. It lives in `assistant/skills/NAME/SKILL.md`. A subagent lives in
`assistant/agents/NAME.md`. Both are in git with the project, so the team shares them.

## Skill, subagent or memory?

- A **skill** is a procedure the assistant follows itself: "how we check a refund run". Anyone
  working on the project benefits.
- A **subagent** is a helper the assistant hands one part of a question to with `delegate`. It
  works in its own context, only reads, and ends with a report whose quotes are checked against the
  steps. Write one for a part that comes up again and again and can be done alone, such as "list
  every refund call of a run".
- The **memory** is the person's own preferences for this project: "answer in German", "our
  runs are slow on Mondays". It is not a file, so keep preferences there, with `kit_save` and
  `kind: memory`, and keep skills and subagents free of them.

## Steps

1. Ask what the work is, when it comes up, and what a good result looks like. Read an example run or
   file with them if there is one.
2. Pick a name: 1 to 40 lowercase letters, digits and dashes, such as `check-refunds`. It may not
   be the name of a built-in skill or subagent.
3. Write the description first. For a skill it decides when the skill is used, so it says when:
   "Use when ...". For a subagent it tells the assistant what to hand it. Name the words people use
   for that work. Keep it to one or two sentences.
4. Write the body. A skill has four parts: what the work is, numbered steps, what "done" means,
   and the mistakes to avoid. A subagent has its objective, the inputs its task must give it, what
   it must not do, and when it is done. Name only tools, fields and pages that exist; read the
   files or the docs to check them.
5. For a subagent, also pick its `tier` (`fast` for looking things up, `main` for reasoning over
   steps, `deep` only for the hardest) and its `tools`: only what it needs, of the tools that only
   read, such as `runs_steps` or `docs_search`. A tool that changes anything is refused, and the
   problem lists the tools it may use.
6. Save it with `kit_save`: `kind: skill` or `kind: agent`, the `name`, and the whole file as
   `text`. The person sees the diff and decides. To change one later, send the whole file again.
7. Test it. A skill: start a new question with a slash and its name, such as /check-refunds. A
   subagent: hand it a real task with `delegate`, and check that its claims come back verified.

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

A project subagent:

```markdown
---
name: refund-lister
description: Lists every refund call in one run, with its step, the order and what the system answered. Give it the branch.
tier: fast
tools: [runs_find, runs_steps, runs_overview]
---
Objective: list every refund call in the branch the task names. Inputs: the branch, and maybe
an order, to list only its refunds. Find the calls with `runs_find`, then read each with
`runs_steps`. Don't judge whether a refund was right, and don't read other runs.

Done: each refund call is a claim with its step, the order id and the answer, quoted from the
step. If there are none, the answer says so.
```

## Done

- The file was saved after the person agreed, and loads without a problem: it is listed in the
  next project brief, not under the kit files left out.

## Mistakes to avoid

- A description that says what the file is but not when to use it. Then it is never picked.
- Steps that rely on what you know today. Write what to look up, not the answer.
- A subagent with tools it doesn't need, or a task it can't finish alone: it can't ask anyone.
- Writing into `assistant/plugins/`: plugins are packaged by hand, and `kit_save` never writes there.
- A file over 32 KB, or a link in the folder: neither is read.
- A skill or a subagent that tells the assistant to skip asking first. None can waive an approval.
