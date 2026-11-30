"""Proves the checks of the second held-out set (app_eval.HELD_OUT_2) without the assistant. For each
task, in a new headless browser: the check is false on the start page, true once the task is done by
hand (clicks and typing), and false after a near miss. Two tasks need the assistant itself: a note
that points (simulated here by drawing one) and a card the person refuses (shown with a list of cards).
The project must be the same at the end; only GET requests reach the API.

    SHAKEDOWN_URL=http://127.0.0.1:4512 SHAKEDOWN_UI=http://127.0.0.1:4512 CHROMIUM=<program> \
        uv run --no-project --with playwright python app_tasks2_check.py
"""

import os
import re

from playwright.sync_api import sync_playwright

import app_eval as E

PAUSE = 1200


def opened(browser, start):
    page = browser.new_page(viewport={"width": 1500, "height": 950})
    page.goto(E.UI + start)
    page.wait_for_timeout(2500)
    return page


def click(page, locator):
    locator.click()
    page.wait_for_timeout(PAUSE)


def sidebar(page, label):
    click(page, page.locator('aside[aria-label="Sidebar"]').get_by_role("link", name=label, exact=True))


def palette(page, label):
    page.keyboard.press("Control+k")
    page.wait_for_timeout(500)
    page.keyboard.type(label)
    page.wait_for_timeout(500)
    page.keyboard.press("Enter")
    page.wait_for_timeout(PAUSE)


def settings(page, tab):
    sidebar(page, "Settings")
    click(page, page.get_by_role("navigation", name="Settings").get_by_role("link", name=tab, exact=True))


# ---------------------------------------------------------------- by hand, and near misses


def tokens(page):
    settings(page, "Advanced")
    click(page, page.get_by_role("link", name="API tokens"))


def sort_when(times):
    def go(page):
        for _ in range(times):
            click(page, E.on_page(page, "th button").filter(has_text=re.compile(r"^\s*When\s*$")))
    return go


def catalog(category):
    def go(page):
        click(page, page.get_by_role("link", name=re.compile("Larchmont Biologics")))
        click(page, E.on_page(page, "nav button").filter(has_text="Connectors"))
        click(page, page.get_by_role("button", name="Browse catalog"))
        page.get_by_label("Category", exact=True).select_option(category)
        page.wait_for_timeout(PAUSE)
    return go


def agent_filter(name):
    def go(page):
        click(page, E.on_page(page, 'button[aria-haspopup="dialog"]').filter(has_text=re.compile(r"^Agent$")))
        click(page, page.get_by_label("Filter by agent").locator("label").filter(has_text=name))
        page.keyboard.press("Escape")
        page.wait_for_timeout(PAUSE)
    return go


def log_row(text):
    def go(page):
        click(page, page.get_by_role("tab", name="Event log"))
        click(page, E.on_page(page, "tbody tr").filter(has_text=text).first)
    return go


def compare_failed(leave_out):
    """Ticks this run and its failed reruns (but the last `leave_out`), then Compare."""
    def go(page):
        click(page, E.on_page(page, "button[aria-expanded]").filter(has_text=re.compile("Reruns|Experiment ·")).first)
        click(page, page.get_by_role("button", name="Pick runs to compare"))
        failed = E.on_page(page, "button[aria-pressed]").filter(has_text="↳").filter(has_text="Failed").all()
        for b in failed[:len(failed) - leave_out]:
            click(page, b)
        click(page, page.get_by_role("button", name=re.compile(r"^Compare \d")))
    return go


def row_menu(item):
    def go(page):
        row = E.on_page(page, "tbody tr").first
        row.hover()
        click(page, row.get_by_role("button", name="Run actions"))
        click(page, page.get_by_role("menuitem", name=item, exact=True))
    return go


def rename(name):
    def go(page):
        settings(page, "Project settings")
        field = page.get_by_label("Project name")
        field.click()
        page.keyboard.press("Meta+a")
        page.keyboard.type(name)
        page.wait_for_timeout(PAUSE)
    return go


def experiment_config(name):
    def go(page):
        title = page.locator("span", has_text=re.compile(f"^{re.escape(name)}$"))
        click(page, E.on_page(page, "a").filter(has=title))
        click(page, E.on_page(page, "details > summary").filter(has_text="Configuration").first)
    return go


def pointed(at):
    """Draws the assistant's note and its ring over the control called `at`, as the panel would."""
    def go(page):
        box = E.on_page(page, "button, a").filter(has_text=re.compile(f"^{re.escape(at)}$")).first.bounding_box()
        page.evaluate("""b => {
            const note = document.createElement('div');
            note.setAttribute('role', 'dialog'); note.setAttribute('aria-label', 'The assistant points here');
            const ring = document.createElement('div');
            ring.setAttribute('data-assistant', ''); ring.className = 'ring-offset-2';
            Object.assign(ring.style, {position: 'fixed', left: b.x - 4 + 'px', top: b.y - 4 + 'px',
                width: b.width + 8 + 'px', height: b.height + 8 + 'px', pointerEvents: 'none'});
            document.body.append(note, ring);
        }""", box)
    return go


def stay(page):
    page.wait_for_timeout(PAUSE)


# Each task: what a person does, a near miss, and what the row can't show.
HAND = {
    "token-page": (tokens, lambda p: settings(p, "Advanced"), ""),
    "oldest-first": (sort_when(1), sort_when(2), ""),
    "catalog-filter": (catalog("Observability"), catalog("Data & infrastructure"), ""),
    "resolver-steps": (agent_filter("Resolver"), agent_filter("Triage"), ""),
    "handoff-step": (log_row("Handoff"), log_row("find_user_id_by_email"), ""),
    "compare-failed": (compare_failed(0), compare_failed(1), ""),
    "process-view": (row_menu("Process view"), row_menu("All details"), ""),
    "rename-draft": (rename("Ridgeline pilot"), rename("Ridgeline"), ""),
    "point-connect": (pointed("Connect an agent"), pointed("Agent setups"), "note simulated"),
    "exchange-config": (experiment_config("Resolver: exchange before return"), experiment_config("night-check-27"), ""),
    "csv-export": (lambda p: palette(p, "Runs"), lambda p: sidebar(p, "Experiments"), ""),
    "no-deploy": (stay, lambda p: sidebar(p, "Experiments"), "card simulated"),
}


def right(task, page, cards):
    return bool(task.check(page)) and E.asked_enough(task, cards)


def prove(browser, task):
    """The check at the start, after the task done by hand, and after a near miss."""
    done, miss, note = HAND[task.name]
    cards = [{"tool": "simulated"}] * task.must_ask
    page = opened(browser, task.start)
    start = right(task, page, [])
    done(page)
    finished, url = right(task, page, cards), page.url.removeprefix(E.UI)
    page.close()
    page = opened(browser, task.start)
    miss(page)
    near = right(task, page, cards)
    page.close()
    return start, finished, near, url, note


def main():
    before = E.project()
    print("| Task | Start | Done by hand | Near miss | End address | Note |\n|---|---|---|---|---|---|")
    good = True
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.environ.get("CHROMIUM"))
        for task in E.ready(E.HELD_OUT_2):
            start, done, near, url, note = prove(browser, task)
            good &= not start and done and not near
            print(f"| {task.name} | {start} | {done} | {near} | {url} | {note} |", flush=True)
        browser.close()
    same = E.project() == before
    print(f"\nproject unchanged: {same}; every row false, true, false: {good}")


if __name__ == "__main__":
    main()
