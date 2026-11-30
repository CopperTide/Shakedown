// The sidebar: the mark, the project, the sections, and the footer links.
import { Link, useLocation } from 'react-router-dom';
import { Mark } from '@/components/brand/Mark';
import { Hint } from '@/components/ui/hint';
import { useProject } from '@/hooks/useProject';
import { useMe } from '@/app/AccountMenu';
import { ProjectSwitcher } from './ProjectSwitcher';
import { cn } from '@/lib/cn';
import { NavIcon } from './icons';
import { useRunningCount } from './useRunning';
import { FOOTER, NAV, type NavItem, isActive } from './nav';

/** The count beside Experiments while some run; nothing otherwise. */
function RunningBadge() {
  const n = useRunningCount();
  if (!n) return null;
  return <span aria-label={`${n} running`} title={`${n} running`} className="ml-auto grid h-4 min-w-4 place-items-center rounded-full bg-copper px-1 text-2xs font-semibold text-surface tabular-nums">{n}</span>;
}

function NavLink({ item, pathname }: { item: NavItem; pathname: string }) {
  const on = isActive(item, pathname);
  return (
    <Link
      to={item.to}
      aria-current={on ? 'page' : undefined}
      className={cn(
        'relative flex h-[30px] items-center gap-2.5 rounded-md px-2 text-sm font-medium text-muted hover:bg-hover hover:text-fg',
        on && 'bg-surface text-fg shadow-panel before:absolute before:-left-3 before:inset-y-1.5 before:w-0.5 before:rounded before:bg-copper',
      )}
    >
      <NavIcon name={item.icon} />
      <span>{item.label}</span>
      {item.to === '/experiments' && <RunningBadge />}
    </Link>
  );
}

function ProjectName() {
  const { data } = useProject();
  const me = useMe();
  const name = data?.open ? data.status.name : 'No project open';
  if (me?.features.includes('projects')) return <ProjectSwitcher name={name} />;
  return (
    <div className="mx-0.5 mb-3 flex items-center gap-2 rounded-lg border border-line bg-surface px-2.5 py-2">
      <span className="grid size-6 place-items-center rounded-md bg-sunken font-mono text-2xs font-medium text-muted">{name.slice(0, 1).toUpperCase()}</span>
      <span className="min-w-0 flex-1 truncate text-sm font-medium text-fg">{name}</span>
    </div>
  );
}

export default function Sidebar() {
  const { pathname } = useLocation();
  return (
    <aside className="sticky top-0 flex h-screen w-60 shrink-0 flex-col overflow-y-auto border-r border-line bg-sunken p-3" aria-label="Sidebar">
      <Link to="/" className="mb-3 flex items-center gap-2 px-1.5 py-1 font-display text-lg text-fg"><Mark /><Hint hint="Shakedown by CopperTide">Shakedown</Hint></Link>
      <ProjectName />
      <nav className="flex flex-col gap-0.5" aria-label="Main">
        {NAV.map((group, i) => (
          <div key={group.label ?? i} className="flex flex-col gap-0.5">
            {group.label && <div className="mt-4 px-2 pb-1 text-2xs font-medium text-faint">{group.label}</div>}
            {group.items.map((item) => <NavLink key={item.to} item={item} pathname={pathname} />)}
          </div>
        ))}
      </nav>
      <span className="flex-1" />
      <nav className="flex flex-col gap-0.5 border-t border-line pt-3" aria-label="More">
        {FOOTER.map((item) => <NavLink key={item.to} item={item} pathname={pathname} />)}
      </nav>
    </aside>
  );
}
