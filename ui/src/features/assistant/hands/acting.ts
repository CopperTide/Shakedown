// Whether the assistant is using the page now, and whether it opened the page that is shown.
// Opening a page must never cost money or change anything: on a page the assistant opened, nothing
// starts by itself (an AI review, say) until the person goes to another page.

let acting = false;
let opened = false;

export const isActing = () => acting;

/** Whether the assistant made `e`: a script's event (`isTrusted` false) while it uses the page. */
export const byAssistant = (e: Event) => !e.isTrusted && acting;

/** Runs `work` as the assistant's; a page it opens meanwhile counts as opened by it. */
export async function asAssistant<T>(work: () => Promise<T>): Promise<T> {
  acting = true;
  try {
    return await work();
  } finally {
    acting = false;
  }
}

/** The page moved to another path or query. Called before the new page's effects run. */
export function pathChanged(): void {
  opened = acting;
}

/** Whether the assistant opened the page shown: then nothing on it may start by itself. */
export const openedByAssistant = () => opened;
