---
name: import-world
description: Use when someone wants to bring something new into the project - their own systems, a git repo, a runtime, a new world, or the ready-made example. Picks the right way in and shows each plan before anything is installed. Not for opening, showing, reading or changing a world that is already in the project.
---
# Bring a world into the project

A world is a copy of a company's systems that agents work against. It runs on a runtime: an
installed package with parts (the systems), tasks and scoring. A world file names its runtime in
`package`. There are three ways in.

| They have | Way in | Tool |
|---|---|---|
| Nothing yet, and want to see it work | The example: a world, a scenario, a setup and an experiment on the built-in retail runtime | `project_example` |
| A git repo with a `shakedown.yaml` or packages | Import from git: packages installed, items copied | `project_import_git` |
| A runtime package, but no project files | Install the runtime, then a new world on it | `runtimes_install` through `use_operation` |

## Steps

1. Find out what they have. Read the project brief and `project_status`. Ask for the repo's URL
   only if they mean a repo and didn't give one.
2. For the example, call `project_example`. The card lists the items it adds. It never overwrites
   an item: an id that is taken stops it.
3. For a repo, call `project_import_git` with `url` (and `ref` if they named a branch or tag)
   without `confirm`. That only fetches and answers the plan: packages to install, items to copy,
   ids it would keep or replace, and the full `commit`. Tell them what you found in a few lines.
   Then call it again with `confirm: true` and that commit as `ref`: no other ref is accepted.
   The person is asked before anything is installed. Of a local folder, only what is committed
   is imported; one without a commit must be committed first.
4. For a runtime alone, find the operation with `find_operations` ("install a runtime"), then call
   `runtimes_install` through `use_operation`, first without `confirm` for the plan. Afterwards
   the conformance check is on the Runtimes page, `/runtimes`.
5. For a new world on an installed runtime, read one world with `worlds_get` for its shape, then
   send a new one with `worlds_put`, its `package` set to the runtime's package.
6. Check the result with `project_status`: the new items, and no problems. Then offer the next
   step: a scenario on the world, or deploying the example's experiment.

A world file on a runtime package:

```yaml
format: shakedown-world/3
label: Order desk
group: Examples
package: retail
connectors:
- id: retail
  label: The store's customers, orders and products
  mode: stand-in
```

## Done

- The world, and anything imported with it, is in the project with no problems.
- The person knows what was installed, and that its code runs on this machine.

## Mistakes to avoid

- Installing without showing the plan. An import and a runtime run the repo's code on this
  machine with the person's access; say so before they agree.
- Guessing a package name. Use the names the brief or the plan gives.
- Expecting this on hosted Shakedown: it refuses imports and runtime installs.
- Re-importing to undo a change. A re-import keeps items the project changed since; to remove one,
  delete it.
- Leaving the person without a next step. A world alone runs nothing; it needs a scenario and an
  experiment.
