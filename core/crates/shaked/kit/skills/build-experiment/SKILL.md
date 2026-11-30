---
name: build-experiment
description: Use when someone wants to set up or change an experiment, an agent setup or a scenario in the project's files, compare setups on a scenario, or deploy an experiment. Builds valid files from what the project already has. Not for opening, showing or reading one, or for one small change to one.
---
# Build and deploy an experiment

An experiment runs each of its agent setups several times on one world and one scenario, and
compares them. All four are files in the project: `worlds/ID/world.yaml`, `scenarios/ID.yaml`,
`setups/ID.yaml` and `experiments/ID.yaml`. Ids are 1 to 64 lowercase letters, digits and dashes.

## Steps

1. Read what exists with `project_status` (its items and any problems in its files), the project
   brief, and the items you will use: `worlds_get`, `scenarios_get`, `setups_get`,
   `experiments_get`. Copy one that is close rather than starting empty.
2. Check the chain. The scenario's `world` must be the experiment's `world`. The world's `package`
   is the runtime it runs on, and the scenario's `preset` is that runtime's task.
3. Write each new or changed file whole, then send it: `setups_put`, `scenarios_put` or
   `experiments_put` with the `id` and the whole `body`. The person sees the diff first.
4. Deploy with `experiments_deploy` and the experiment's `id`. It starts every setup
   `per_setup` times, so it costs money; the card lists the runs and the limit per run.
5. Wait with `wait_for_runs` (the `experiment` the deploy answered), then read
   `experiments_results` and report pass rate, cost and time for each setup.

An agent setup with one built-in agent on a stored model key:

```yaml
format: shakedown-setup/1
label: Careful order desk
team:
  kind: builtin
  agents:
  - id: agent
    model: claude-sonnet-5-5
    key: anthropic-main
    max_tokens: 4000
    tools:
    - '*'
    role: >-
      You are the order desk agent. Check every detail with the read tools before you change
      anything, follow the store policy, and end with a short summary of each change you made.
```

An experiment that compares it with another setup:

```yaml
format: shakedown-experiment/1
label: Careful versus quick
world: order-desk
scenario: order-desk-ticket
setups:
- order-desk-agent
- careful-order-desk
repeats:
  per_setup: 5
  paired_seeds: true
budget:
  per_run_usd: 0.5
```

## What reaches a run today

The world's `package`, the scenario's `preset` and each event's `fault` and `params`, the setups,
`per_setup` and `per_run_usd`, and the world's data files marked "Every run starts from this". Not
yet: the scenario's `task` text (runs get the preset task's ticket), its `changes`, `gates` and
`checks`, an event's `at` and `after_calls`, and `per_deployment_usd`. Say so when someone relies on
one of these.

## Done

- `project_status` lists no problem for the files you wrote.
- The experiment was deployed after the person agreed, or is ready and you said how to deploy it.

## Mistakes to avoid

- Inventing a package, a preset, a model or a key. Look them up: the brief lists packages, and a
  `key` is the name of a stored model key, never the secret itself.
- Writing a secret into a file. A value shaped like a key is a problem in the file.
- Deploying a setup of kind `code` or `madl`: they can't be deployed from a file yet.
- An agent role that asks questions or only describes what it would do. Nobody answers an agent
  during a run; its role must tell it to act with its tools.
- Sending part of a file. A put replaces the whole item.
