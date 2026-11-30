import * as TooltipPrimitive from '@radix-ui/react-tooltip';
import type { ReactNode } from 'react';
import { useSurfaceRoot } from '@/lib/surface';

export const TooltipProvider = TooltipPrimitive.Provider;

/** A short explanation on hover and focus; the trigger must say enough on its own. */
export function Tooltip({ content, children, side = 'top' }: { content: ReactNode; children: ReactNode; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  const root = useSurfaceRoot('z-50 max-w-xs rounded-md border border-line bg-raised px-2 py-1 text-xs whitespace-pre-line text-fg shadow-pop');
  if (!content) return <>{children}</>;
  return (
    <TooltipPrimitive.Root>
      <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
      <TooltipPrimitive.Portal>
        <TooltipPrimitive.Content side={side} sideOffset={4} {...root}>
          {content}
        </TooltipPrimitive.Content>
      </TooltipPrimitive.Portal>
    </TooltipPrimitive.Root>
  );
}
