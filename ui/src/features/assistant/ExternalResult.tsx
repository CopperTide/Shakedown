// What came of a call to a tool server, as plain text: the tools found, a tool's answer, its own
// error, or that whether it was done is unknown. A server's words are data: never HTML, Markdown
// or an image.
import type { ReactNode } from 'react';
import type { ToolItem } from '@/model/assistant';
import { Part } from './disclosure';
import { CALL, FIND, type Found, answerOf, callOf, foundOf, outcomeUnknown } from './external';
import { TextBox } from './Readable';

function FoundTools({ found }: { found: Found }) {
  return (
    <Part label="Found">
      {found.tools.length ? (
        <ul tabIndex={0} aria-label="Tools found" className="grid max-h-80 gap-2 overflow-auto text-xs">
          {found.tools.map((t, i) => (
            <li key={i} className="grid min-w-0 gap-0.5">
              <span className="font-mono font-medium break-all">{t.tool} <span className="font-sans font-normal text-faint">on {t.server}</span></span>
              {t.description && <span className="break-words whitespace-pre-wrap text-muted">{t.description}</span>}
            </li>
          ))}
        </ul>
      ) : <p className="text-xs text-faint">{found.none || 'No tools found'}</p>}
      {found.more.length > 0 && <p className="text-2xs break-words text-faint">Also: {found.more.join(', ')}</p>}
      {found.problems.map((p, i) => (
        <p key={i} className="text-xs break-words whitespace-pre-wrap text-warn">{p.server}: {p.text}</p>
      ))}
    </Part>
  );
}

/** That a call may have been done: not a plain failure, and nothing here sends it again. */
function Unknown({ tool }: { tool: ToolItem }) {
  const { server } = callOf(tool.input);
  return (
    <Part label="Outcome unknown">
      <p role="status" className="rounded-md bg-warn-soft px-2 py-1.5 text-xs break-words whitespace-pre-wrap text-warn">{String(tool.result)}</p>
      <p className="text-xs text-muted">It may have been done. Check on {server || 'the server'} before you ask for it again.</p>
    </Part>
  );
}

/** The result of `tools_find` or `tools_call` drawn as text; null for any other call, or a result that isn't theirs. */
export function externalResult(tool: ToolItem): ReactNode {
  if (tool.name === FIND && tool.state === 'done') {
    const found = foundOf(tool.result);
    return found ? <FoundTools found={found} /> : null;
  }
  return tool.name === CALL ? callResult(tool) : null;
}

/** A tool's answer, its own error, or that its outcome is unknown; null for an error shaked gave. */
function callResult(tool: ToolItem): ReactNode {
  if (outcomeUnknown(tool)) return <Unknown tool={tool} />;
  const answer = answerOf(tool.result);
  if (!answer || (tool.state !== 'done' && tool.state !== 'failed')) return null;
  const failed = tool.state === 'failed';
  return (
    <Part label={failed ? `Error from ${answer.server || 'the server'}` : `Answer from ${answer.server || 'the server'}`}>
      <TextBox text={answer.text} label={failed ? 'The error' : 'The answer'} />
    </Part>
  );
}
