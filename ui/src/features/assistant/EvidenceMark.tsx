// A small label on a quote or a claim, as shaked marks it: a quote that recurs, or a text that was
// shortened. The word shows; its hint is the title for a pointer, and is read with the word by a
// screen reader. Nothing else about the claim changes: a verified one stays verified.
import { Tag } from '@/components/ui/status';
import { cn } from '@/lib/cn';

const MARKS = {
  common: { word: 'Recurs', hint: 'This quote is also in many other steps or rows. It counts only for a claim about what recurs, such as a repeated error.' },
  shortened: { word: 'Shortened', hint: 'Cut to fit what the page gets, after it was checked whole. Only part of it is shown.' },
} as const;

export default function EvidenceMark({ kind, className }: { kind: keyof typeof MARKS; className?: string }) {
  const { word, hint } = MARKS[kind];
  return <Tag title={hint} className={cn('cursor-help', className)}>{word}<span className="sr-only">: {hint}</span></Tag>;
}
