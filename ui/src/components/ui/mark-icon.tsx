import { Check, Circle, CircleDashed, CircleDollarSign, CircleDot, Diamond, LoaderCircle, Pause, Square, TriangleAlert, X } from 'lucide-react';
import { cn } from '@/lib/cn';

/** Each status glyph's Lucide icon (ui/DESIGN.md: status marks are icons, never characters). */
const ICONS: Record<string, typeof Check> = {
  '○': Circle,
  '◔': CircleDashed,
  '●': CircleDot,
  '◐': LoaderCircle,
  '✓': Check,
  '✕': X,
  '✗': X,
  '■': Square,
  '‖': Pause,
  '⚠': TriangleAlert,
  $: CircleDollarSign,
  '◇': Diamond,
  '◆': Diamond,
};

/** Glyphs drawn filled: a solid mark keeps its weight as an icon. */
const FILLED = new Set(['◆']);

/** A mark's glyph drawn as its icon (16px, or `className`'s size); an unknown glyph as itself. */
export function MarkIcon({ glyph, className }: { glyph: string; className?: string }) {
  const Icon = ICONS[glyph];
  if (!Icon) return <span aria-hidden="true" className={cn('font-mono', className)}>{glyph}</span>;
  return <Icon aria-hidden="true" className={cn('size-4 shrink-0', FILLED.has(glyph) && 'fill-current', className)} strokeWidth={2} />;
}
