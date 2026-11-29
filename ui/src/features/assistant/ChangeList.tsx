// The changes to a team, one a line; a new or added prompt in full under its line.
import type { ChangeLine } from './changes';
import { TextBox } from './Readable';

export default function ChangeList({ lines }: { lines: ChangeLine[] }) {
  return (
    <ul className="grid gap-1.5 text-xs">
      {lines.map((l) => (
        <li key={`${l.agent} ${l.what}`} className="grid min-w-0 gap-1">
          <span className="break-words"><span className="font-medium">{l.agent}</span>: {l.what}</span>
          {l.text !== undefined && <TextBox text={l.text} label={`${l.agent}: ${l.what}`} />}
        </li>
      ))}
    </ul>
  );
}
