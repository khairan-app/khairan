// The local AI's models, for the screens that offer to download one (Settings → AI agent → Local
// AI, and the first launch without an agent): status, live download progress, download, cancel
// and delete. The download runs in the core: leaving the screen does not stop it.

import { onMount } from 'svelte';
import { api, onEvent, onResync } from './api';
import { refreshCapabilities } from './capabilities.svelte';
import { locale, t } from './i18n.svelte';
import type { LocalDownload, LocalModelEntry, LocalModelStatus } from './types';
import { toastError } from './ui.svelte';

export const gb = (bytes: number) => (bytes / 1e9).toLocaleString(locale(), { maximumFractionDigits: 1 });

export const isDownloading = (d: LocalDownload | null | undefined) => d?.state === 'downloading' || d?.state === 'verifying';

export const downloadLabel = (d: LocalDownload) =>
  d.state === 'verifying' ? t('Vérification…') : t('{p} %', { p: Math.floor((d.received / Math.max(1, d.total)) * 100) });

/** What this computer can expect of a model. */
export function verdictText(e: LocalModelEntry, status: LocalModelStatus): string {
  if (e.verdict === 'insufficient')
    return status.machine.cpu_supported === false
      ? t('Ce processeur ne peut pas le faire tourner (AVX2 nécessaire).')
      : t('Trop gros pour cet ordinateur : {n} Go de mémoire nécessaires.', { n: e.min_ram_gb });
  if (e.verdict === 'slow') return t('Tourne sur le processeur : environ {n} min par réunion de 45 min.', { n: e.minutes_per_meeting ?? '?' });
  return t('Environ {n} min par réunion de 45 min.', { n: e.minutes_per_meeting ?? '?' });
}

export type LocalModels = ReturnType<typeof useLocalModels>;

/** To call while a component starts: the listeners live as long as it does. */
export function useLocalModels() {
  let status = $state<LocalModelStatus | null>(null);
  let busy = $state<string | null>(null);

  async function load() {
    try {
      status = await api.localModelStatus();
    } catch (e) {
      toastError(e);
    }
  }
  onMount(() => {
    void load();
    const uns = [
      onEvent('steno://local-model', (d) => {
        if (status) status.download = d;
        if (!isDownloading(d)) void load();
      }),
      // A download may have progressed or ended while the event stream was down.
      onResync(() => void load()),
    ];
    return () => uns.forEach((u) => u());
  });

  /** Runs a command on a model; `false` when it failed (the error is shown). */
  async function run(id: string, command: (id: string) => Promise<LocalModelStatus>): Promise<boolean> {
    busy = id;
    try {
      status = await command(id);
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      busy = null;
    }
  }

  return {
    get status() {
      return status;
    },
    get busy() {
      return busy;
    },
    download: (id: string) => run(id, (m) => api.downloadLocalModel(m)),
    /** Deletes the model's file, or cancels its download. */
    async remove(id: string): Promise<boolean> {
      const done = await run(id, (m) => api.deleteLocalModel(m));
      if (done) void refreshCapabilities();
      return done;
    },
  };
}
