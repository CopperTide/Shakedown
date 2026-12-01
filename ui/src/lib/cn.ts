import { type ClassValue, clsx } from 'clsx';
import { extendTailwindMerge } from 'tailwind-merge';

/** tailwind-merge told the theme's own text sizes (ui/DESIGN.md), so `text-label` is a size, not a colour. */
const twMerge = extendTailwindMerge({
  extend: { classGroups: { 'font-size': [{ text: ['xs', 'label', 'sm', 'lg', 'display'] }] } },
});

/** Class names joined, later Tailwind utilities winning over earlier ones. */
export const cn = (...values: ClassValue[]) => twMerge(clsx(values));
