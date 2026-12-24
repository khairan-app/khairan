// Note templates (#1172): the list the menus show (names only), saving a note as one, starting a
// note from one, inserting one, and deleting with « Annuler ».
import { SvelteSet } from 'svelte/reactivity';
import { tick } from 'svelte';
import { api } from './api';
import { longDate, time, isoDate } from './format';
import { t } from './i18n.svelte';
import { navigate } from './router.svelte';
import type { NoteTemplate } from './types';
import { confirmDialog, dismissToast, promptDialog, selectDialog, toast, toastError } from './ui.svelte';

/** Time left to undo a deletion, as for a transcript sentence. */
const UNDO_DELAY_MS = 6000;
/** As the core's `MAX_NAME_CHARS`. */
const MAX_NAME_CHARS = 200;

/** The templates as last read; `hidden`: deleted, still waiting for « Annuler ». */
let list = $state.raw<NoteTemplate[]>([]);
const hidden = new SvelteSet<number>();
/** Pending template id → id of its « Annuler » message. */
const pending = new Map<number, number>();

export const noteTemplates = {
  get list(): NoteTemplate[] {
    return list.filter((x) => !hidden.has(x.id));
  },
};

export async function loadNoteTemplates(): Promise<void> {
  try {
    list = await api.listNoteTemplates();
  } catch (e) {
    toastError(e);
  }
}

const PLACEHOLDER = /\{(date|heure|time|titre|title)\}/g;

/** Fills `{date}`, `{heure}` / `{time}` and `{titre}` / `{title}`; anything else stays as typed. */
export function fillPlaceholders(body: string, title: string, now = new Date()): string {
  return body.replace(PLACEHOLDER, (_, name: string) =>
    name === 'date' ? longDate(isoDate(now)) : name === 'heure' || name === 'time' ? time(now.toISOString()) : title,
  );
}

/** Where a new note goes when its template has no project of its own: where the list is. */
export type Place = { projectId: number | null; folderId: number | null; folderProject: number | null };

/** A new note from the template `id`, confidential from its first save when the template is. */
export async function createFromTemplate(id: number, place: Place): Promise<void> {
  try {
    const tpl = await api.getNoteTemplate(id);
    const folder = place.folderId !== null && (tpl.project_id === null || tpl.project_id === place.folderProject) ? place.folderId : null;
    const memo = await api.createMemo({
      title: '',
      body: fillPlaceholders(tpl.body, ''),
      ...(folder !== null ? { folderId: folder } : { projectId: tpl.project_id ?? place.projectId }),
      confidential: tpl.confidential,
    });
    if (tpl.tags.length) await api.setMemoTags(memo.id, tpl.tags).catch(toastError);
    navigate(`/notes/${memo.id}`);
  } catch (e) {
    toastError(e);
  }
}

/**
 * Asks for a template among those a note may take (a confidential one only into a confidential
 * note) and gives its text, placeholders filled; `null` when cancelled.
 */
export async function pickTemplateText(confidential: boolean, title: string): Promise<string | null> {
  await loadNoteTemplates();
  const id = await selectDialog({
    title: t('Insérer un modèle'),
    label: t('Modèle de note'),
    options: noteTemplates.list.filter((x) => confidential || !x.confidential).map((x) => ({ value: String(x.id), label: x.name })),
    confirm: t('Insérer'),
  });
  if (id === null) return null;
  try {
    const tpl = await api.getNoteTemplate(Number(id));
    // Made confidential meanwhile (its project): not into a note that is not.
    if (tpl.confidential && !confidential) return null;
    // The dialog leaves first: the editor behind it takes the focus back.
    await tick();
    return fillPlaceholders(tpl.body, title);
  } catch (e) {
    toastError(e);
    return null;
  }
}

/** « Enregistrer comme modèle… »: asks for a name, then whether to replace a template that has it. */
export async function saveAsTemplate(memoId: number, proposed: string, hasFiles: boolean): Promise<void> {
  // A deletion still waiting would take the template about to replace it.
  await settleDeletions();
  let name = Array.from(proposed).slice(0, MAX_NAME_CHARS).join('');
  for (;;) {
    const typed = await promptDialog({
      title: t('Enregistrer comme modèle'),
      message: hasFiles ? t('Les fichiers joints ne sont pas gardés dans le modèle : leurs références deviennent leur nom en texte.') : undefined,
      label: t('Nom du modèle'),
      value: name,
    });
    if (typed === null || !typed.trim()) return;
    name = typed.trim();
    await loadNoteTemplates();
    const taken = list.some((x) => !x.builtin && x.name.toLowerCase() === name.toLowerCase());
    if (taken) {
      const replace = await confirmDialog({
        title: t('Remplacer le modèle « {name} » ?', { name }),
        message: t('Un modèle porte déjà ce nom.'),
        confirm: t('Remplacer'),
      });
      if (!replace) continue;
    }
    try {
      const saved = await api.saveNoteTemplate(memoId, name, taken);
      toast(t('Modèle « {name} » enregistré.', { name: saved.name }), 'ok');
      await loadNoteTemplates();
    } catch (e) {
      toastError(e);
    }
    return;
  }
}

export async function renameTemplate(template: NoteTemplate): Promise<void> {
  const name = await promptDialog({ title: t('Renommer le modèle'), label: t('Nom du modèle'), value: template.name });
  if (name === null || name === template.name) return;
  // A template deleted, its « Annuler » still offered, no longer holds its name.
  await settleDeletions();
  try {
    await api.renameNoteTemplate(template.id, name);
  } catch (e) {
    toastError(e);
  }
  await loadNoteTemplates();
}

/** Hides the template at once; it is deleted when its « Annuler » message closes. */
export function deleteTemplate(template: NoteTemplate): void {
  const { id, name } = template;
  if (hidden.has(id)) return;
  hidden.add(id);
  const toastId = toast(t('Modèle « {name} » supprimé.', { name }), 'info', {
    duration: UNDO_DELAY_MS,
    action: {
      label: t('Annuler'),
      run: () => {
        pending.delete(id);
        hidden.delete(id);
      },
    },
    onClose: () => void commit(id),
  });
  pending.set(id, toastId);
}

/** Deletes now what still waits for « Annuler ». */
async function settleDeletions(): Promise<void> {
  await Promise.all([...pending.keys()].map(commit));
}

async function commit(id: number): Promise<void> {
  const toastId = pending.get(id);
  if (toastId === undefined) return;
  pending.delete(id);
  dismissToast(toastId);
  try {
    await api.deleteNoteTemplate(id);
    list = list.filter((x) => x.id !== id);
  } catch (e) {
    toastError(e);
  }
  hidden.delete(id);
}
