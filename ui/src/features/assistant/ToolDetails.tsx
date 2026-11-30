// An opened call: its error, or its input and what came of it.
import Markdown from '@/components/Markdown';
import { asRecord } from '@/lib/record';
import type { ToolItem } from '@/model/assistant';
import { changeLines } from './changes';
import ChangeList from './ChangeList';
import { Part } from './disclosure';
import { CALL, callOf, outcomeUnknown } from './external';
import { CallInput, externalResult } from './ExternalResult';
import Readable from './Readable';
import { type DocSection, asDocSections } from './results';

function Sections({ sections }: { sections: DocSection[] }) {
  if (!sections.length) return <p className="text-xs text-faint">Nothing found</p>;
  return (
    <ul tabIndex={0} aria-label="Sections found" className="grid max-h-80 gap-3 overflow-auto">
      {sections.map((s, i) => (
        <li key={i} className="grid min-w-0 gap-1">
          <span className="text-xs font-medium">{s.heading}</span>
          <span className="font-mono text-2xs break-all text-faint">{s.where}</span>
          <Markdown text={s.text} className="text-xs text-muted" />
        </li>
      ))}
    </ul>
  );
}

function Input({ input }: { input: unknown }) {
  const { changes, ...rest } = asRecord(input);
  const lines = changeLines(changes);
  if (!lines.length) return <Part label="Input"><Readable value={input} label="Input" /></Part>;
  return (
    <>
      <Part label="Input"><Readable value={rest} label="Input" /></Part>
      <Part label="Changes"><ChangeList lines={lines} /></Part>
    </>
  );
}

/** That a call may have done something: not a plain failure, and nothing here makes it again. */
function Unknown({ tool }: { tool: ToolItem }) {
  const { server } = tool.name === CALL ? callOf(tool.input) : { server: '' };
  return (
    <Part label="Outcome unknown">
      {typeof tool.result === 'string' && (
        <p role="status" className="rounded-md bg-warn-soft px-2 py-1.5 text-xs break-words whitespace-pre-wrap text-warn">{tool.result}</p>
      )}
      <p className="text-xs text-muted">It may have been done, in full or in part. Check {server ? `on ${server}` : 'what it did'} before you ask for it again.</p>
    </Part>
  );
}

export default function ToolDetails({ tool }: { tool: ToolItem }) {
  const sections = asDocSections(tool.result);
  const outcome = outcomeUnknown(tool) ? <Unknown tool={tool} /> : externalResult(tool);
  return (
    <div className="my-1 ml-1.5 grid gap-3 border-l border-line py-1 pl-3.5">
      {tool.name === CALL ? <CallInput tool={tool} /> : <Input input={tool.input} />}
      {outcome ?? <Outcome tool={tool} sections={sections} />}
    </div>
  );
}

function Outcome({ tool, sections }: { tool: ToolItem; sections: DocSection[] | null }) {
  return (
    <>
      {tool.state === 'failed' && <Part label="Error"><p className="text-xs break-words whitespace-pre-wrap text-alarm">{typeof tool.result === 'string' ? tool.result : 'It failed without saying why.'}</p></Part>}
      {tool.state === 'done' && tool.result !== undefined && (
        <Part label="Result">{sections ? <Sections sections={sections} /> : <Readable value={tool.result} label="Result" />}</Part>
      )}
    </>
  );
}
