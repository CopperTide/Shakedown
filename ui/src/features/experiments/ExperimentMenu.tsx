// The ⋯ menu in an experiment file's header: Delete, which asks first.
import { MoreHorizontal, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import DeletePanel from '@/features/editors/DeletePanel';

export default function ExperimentMenu({ id, label, onDeleted }: { id: string; label: string; onDeleted: () => void }) {
  const [deleting, setDeleting] = useState(false);
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild><Button variant="ghost" size="icon" aria-label="More about this experiment"><MoreHorizontal /></Button></DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={() => setDeleting(true)}><Trash2 className="size-4" aria-hidden="true" />Delete</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog open={deleting} onOpenChange={setDeleting}>
        <DialogContent title={`Delete ${label}?`} hint="Removes this experiment's file from the project.">
          <DeletePanel kind="experiments" id={id} label={label} onDeleted={() => { setDeleting(false); onDeleted(); }} onCancel={() => setDeleting(false)} />
        </DialogContent>
      </Dialog>
    </>
  );
}
