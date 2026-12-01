// The top bar: where you are, search (⌘K), Ask (the assistant), and the account and tools menus.
import { Search } from 'lucide-react';
import { Fragment } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { AccountMenu, useMe } from '@/app/AccountMenu';
import type { Mode } from '@/app/palette';
import { Kbd } from '@/components/ui/kbd';
import AskButton from '@/features/assistant/AskButton';
import { type Crumb, usePageCrumbs } from './crumbs';
import { sectionOf } from './nav';
import { ToolsMenu } from './ToolsMenu';

/** Section › page › …: every step but the last a link; on a phone only the last two show. */
function Breadcrumb({ crumbs }: { crumbs: Crumb[] }) {
  return (
    <nav aria-label="Breadcrumb" className="flex min-w-0 flex-1 items-center gap-2 text-sm">
      {crumbs.map((c, i) => {
        const last = i === crumbs.length - 1;
        const hide = i < crumbs.length - 2 ? 'hidden sm:contents' : 'contents';
        return (
          <Fragment key={`${i}${c.label}`}>
            <span className={hide}>
              {i > 0 && <span aria-hidden="true" className={i === crumbs.length - 2 ? 'hidden text-faint sm:inline' : 'text-faint'}>›</span>}
              {last || !c.to
                ? <span aria-current={last ? 'page' : undefined} className={last ? 'min-w-0 truncate font-medium text-fg' : 'truncate text-muted'}>{c.label}</span>
                : <Link to={c.to} className="max-w-48 shrink-0 truncate text-muted hover:text-fg">{c.label}</Link>}
            </span>
          </Fragment>
        );
      })}
    </nav>
  );
}

export default function TopBar({ onPalette }: { onPalette: (start?: Mode) => void }) {
  const { pathname } = useLocation();
  const me = useMe();
  const section = sectionOf(pathname);
  const crumbs: Crumb[] = [...(section ? [section] : []), ...usePageCrumbs()];
  return (
    <header className="sticky top-0 z-30 flex h-12 shrink-0 items-center gap-3 border-b border-line bg-bg px-4 sm:px-8">
      <Breadcrumb crumbs={crumbs} />
      <button type="button" onClick={() => onPalette()} className="hidden h-8 w-60 min-w-0 items-center gap-2 rounded-md border border-line bg-surface px-3 text-sm text-faint hover:border-line-strong sm:flex">
        <Search className="size-3.5" aria-hidden="true" /><span className="flex-1 text-left">Search…</span><Kbd>⌘K</Kbd>
      </button>
      <AskButton />
      <AccountMenu me={me} />
      <ToolsMenu onPalette={onPalette} />
    </header>
  );
}
