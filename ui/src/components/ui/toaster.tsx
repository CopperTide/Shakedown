import { Toaster as Sonner } from 'sonner';

/** Toasts in the token colours, bottom right of the page: clear of the assistant when it is docked (`--dock` wide). */
export function Toaster() {
  return (
    <Sonner position="bottom-right" offset={{ right: 'calc(var(--dock, 0px) + 24px)' }} toastOptions={{
      classNames: { toast: '!rounded-lg !border !border-line !bg-raised !text-fg !shadow-pop !text-sm', description: '!text-muted' },
    }} />
  );
}
