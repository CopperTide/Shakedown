// A call to a tool server as plain text: what it sends, and what came of it (the tools found, a
// tool's answer or its own error). A server's words are data: never HTML, Markdown or an image.
import type { ReactNode } from 'react';
import type { ToolItem } from '@/model/assistant';
import { Part } from './disclosure';
import { CALL, FIND, type Found, answerOf, argumentsOf, callOf, foundOf, strictArgumentsOf } from './external';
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

/** The heading of shaked's third fact, and why it is there. */
export const STRICT_TITLE = 'The same arguments with every right-to-left letter escaped';
const STRICT_WHY = 'Right-to-left letters can change the order in which the arguments above read. Here each one is shown as \\uXXXX, so nothing can hide in the order.';

/** The arguments as shaked's fact shows them: whole, left to right, isolated from the words around. */
export const SentBox = ({ sends }: { sends: string }) => <TextBox ltr text={sends} label="The arguments it sends" />;

/** shaked's third fact, under the arguments in the same kind of box, so the two compare line by line. */
export function StrictBox({ strict }: { strict: string }) {
  return (
    <>
      <p className="text-2xs text-faint">{STRICT_WHY}</p>
      <TextBox ltr text={strict} label="The arguments with every right-to-left letter escaped" />
    </>
  );
}

/**
 * What a call to a tool server sends: the server, the tool, and the arguments only as shaked's facts
 * show them, escaped. The raw arguments are never drawn: they could show other than what is sent.
 */
export function CallInput({ tool }: { tool: ToolItem }) {
  const { server, tool: name } = callOf(tool.input);
  const [sends, strict] = [argumentsOf(tool), strictArgumentsOf(tool)];
  return (
    <Part label="Input">
      <dl dir="ltr" className="grid gap-1.5 text-xs">
        <div className="grid gap-0.5"><dt className="text-2xs text-faint">Server</dt><dd className="font-mono break-all">{server}</dd></div>
        <div className="grid gap-0.5"><dt className="text-2xs text-faint">Tool</dt><dd className="font-mono break-all">{name}</dd></div>
        <div className="grid min-w-0 gap-0.5">
          <dt className="text-2xs text-faint">Arguments</dt>
          <dd className="min-w-0">
            {sends === null ? <span className="text-faint">Not shown: shaked gave no checked copy of them for this call.</span> : <SentBox sends={sends} />}
          </dd>
        </div>
        {strict !== null && (
          <div className="grid min-w-0 gap-0.5">
            <dt className="text-2xs text-faint">{STRICT_TITLE}</dt>
            <dd className="grid min-w-0 gap-1"><StrictBox strict={strict} /></dd>
          </div>
        )}
      </dl>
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

/** A tool's answer or its own error; null for an error shaked gave. */
function callResult(tool: ToolItem): ReactNode {
  const answer = answerOf(tool.result);
  if (!answer || (tool.state !== 'done' && tool.state !== 'failed')) return null;
  const failed = tool.state === 'failed';
  return (
    <Part label={failed ? `Error from ${answer.server || 'the server'}` : `Answer from ${answer.server || 'the server'}`}>
      <TextBox text={answer.text} label={failed ? 'The error' : 'The answer'} />
    </Part>
  );
}
