// A file attached to a note: shown by the system's viewer, or saved and sent when nothing opens it.
import { t } from '../lib/i18n.svelte';
import type { MemoFile } from '../lib/types';
import { confirmDialog, selectDialog, toast } from '../lib/ui.svelte';
import { openAttachedFile, saveAttachedFile, shareAttachedFile } from './native';
import { isAndroid } from './system.svelte';

export async function showFile(file: Pick<MemoFile, 'id' | 'name'>): Promise<void> {
  if (await openAttachedFile(file.id)) return;
  const title = t('Ce type de fichier ne s’ouvre pas dans Khairan');
  if (!isAndroid) {
    // « Enregistrer dans Fichiers » is one of the choices of the iPhone's own sheet.
    const message = t('Vous pouvez l’enregistrer dans Fichiers ou l’envoyer.');
    if (await confirmDialog({ title, message, confirm: t('Enregistrer ou envoyer…') })) await shareAttachedFile(file.id);
    return;
  }
  const options = [
    { value: 'save', label: t('Enregistrer dans Fichiers') },
    { value: 'send', label: t('Envoyer…') },
  ];
  const how = await selectDialog({ title, label: file.name, options, value: '' });
  if (how === 'send') await shareAttachedFile(file.id);
  else if (how === 'save' && (await saveAttachedFile(file.id))) toast(t('Fichier enregistré.'), 'ok');
}
