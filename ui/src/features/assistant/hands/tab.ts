// This tab's id. Only the tab that asked does what an answer asks of a page. It is made when the
// page loads and never stored: a duplicated tab would copy a stored one, and a reload is a new page.

const made = () => (typeof crypto.randomUUID === 'function' ? crypto.randomUUID() : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`);

export const TAB = made();
