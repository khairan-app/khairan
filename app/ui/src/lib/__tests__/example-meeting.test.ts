import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Today from '../../routes/Today.svelte';
import { api } from '../api';
import { i18n } from '../i18n.svelte';
import { router } from '../router.svelte';
import { exampleMeeting } from '../example/content';
import { EXAMPLE_ID } from '../example/id';
import { segmentAt } from '../segmentAt';
import { sourceRoute } from '../sources';

// The example meeting of the first day (#1317): made-up content shown by the real meeting page,
// never written, and whose id never reaches the backend.

const sent = vi.hoisted(() => [] as { cmd: string; args: string }[]);
vi.mock('../mock', async (original) => {
  const m = await original<typeof import('../mock')>();
  return {
    ...m,
    createMockBackend: () => {
      const b = m.createMockBackend();
      const invoke = b.invoke.bind(b);
      b.invoke = <T>(cmd: string, args?: Record<string, unknown>) => {
        sent.push({ cmd, args: JSON.stringify(args ?? {}) });
        return invoke<T>(cmd, args);
      };
      return b;
    },
  };
});

const READS = /^(get_|list_|preview_|agent_capabilities$|detect_agents$|live_state$|upcoming$|meeting_brief$)/;

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
async function until(found: () => unknown) {
  await vi.waitFor(() => {
    flushSync();
    expect(found()).toBeTruthy();
  }, { timeout: 3000 });
  await tick();
}
const button = (name: string) => [...target.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent)?.trim() === name);

async function go(hash: string) {
  location.hash = hash;
  window.dispatchEvent(new HashChangeEvent('hashchange'));
  await until(() => '#' + router.route.path === hash.split('?')[0]);
}
async function open() {
  await go('#/today/example');
  component = mount(Today, { target });
  await until(() => target.querySelector('#report .brief') && target.querySelector('#notes'));
}

beforeEach(() => {
  target = document.body.appendChild(document.createElement('div'));
  sent.length = 0;
  Element.prototype.scrollIntoView ??= () => {};
});
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
  i18n.lang = 'fr';
});

describe('the example page', () => {
  it('shows a finished meeting and says it is made up', async () => {
    await open();
    expect(target.textContent).toContain('Exemple inventé');
    expect(target.querySelector('h1')?.textContent).toBe(exampleMeeting('fr', new Date()).detail.meeting.title);
    expect(target.querySelector('#rp-dec')).toBeTruthy();
    expect(target.querySelectorAll('.actions li')).toHaveLength(4);
    expect(target.textContent).toContain('Questions ouvertes');
    expect(target.textContent).toContain('3 intervenants');
  });

  it('offers nothing that writes', async () => {
    await open();
    for (const name of ['Renommer la réunion', 'Réunion confidentielle', 'Supprimer la réunion', 'Modifier', 'Vérifier avec le code', 'Régénérer']) {
      expect(button(name), name).toBeUndefined();
    }
    expect(target.querySelector('select, input, textarea, [contenteditable="true"]')).toBeNull();
    expect(target.querySelector('#requests')).toBeNull();
  });

  it('leads from a source to its sentences, on its own address, and writes nothing there either', async () => {
    await open();
    target.querySelector<HTMLButtonElement>('#report .src button.sl')!.click();
    await until(() => target.querySelector('#transcript-panel li.seg.source'));
    expect(router.route.path).toBe('/today/example');
    expect(router.route.query.tab).toBe('transcript');
    const panel = target.querySelector('#transcript-panel')!;
    expect(panel.querySelector('input, textarea, button[data-remove], button[data-fix], button.sp')).toBeNull();
    target.querySelector<HTMLButtonElement>('#notes .fold')!.click();

    expect(sent.filter((c) => c.args.includes(`"${EXAMPLE_ID}"`))).toEqual([]);
    expect(sent.filter((c) => !READS.test(c.cmd))).toEqual([]);
  });

  it('follows a language that changes while it is shown', async () => {
    await open();
    target.querySelector<HTMLButtonElement>('#report .src button.sl')!.click();
    await until(() => target.querySelector('#transcript-panel li.seg'));
    i18n.lang = 'en';
    const { detail, segments } = exampleMeeting('en', new Date());
    await until(() => target.querySelector('h1')?.textContent === detail.meeting.title && target.querySelector('#transcript-panel li.seg')?.textContent?.includes(segments[0].text));
  });

  it('is in English with the English interface', async () => {
    i18n.lang = 'en';
    await open();
    expect(target.textContent).toContain('Made-up example');
    expect(target.querySelector('h1')?.textContent).toBe(exampleMeeting('en', new Date()).detail.meeting.title);
  });

  it('refuses every command about the example it does not answer, without passing it on', async () => {
    await open();
    sent.length = 0;
    await expect(api.renameMeeting(EXAMPLE_ID, 'x')).rejects.toThrow();
    await expect(api.regenerateReport(EXAMPLE_ID)).rejects.toThrow();
    await expect(api.updateNote(-1, 'x')).rejects.toThrow();
    const { servedByPage } = await import('../example/backend');
    await expect(servedByPage('a_command_added_later', { meetingId: EXAMPLE_ID })).rejects.toThrow();
    await expect(servedByPage('a_command_added_later', { ids: ['other', EXAMPLE_ID] })).rejects.toThrow();
    expect(servedByPage('list_meetings', { filter: { limit: 1 } })).toBeUndefined();
    expect(sent).toEqual([]);
  });
});

describe('the example content', () => {
  const now = new Date(2026, 11, 26, 11, 40);
  it.each(['fr', 'en'] as const)('holds together (%s)', (lang) => {
    const { detail, segments } = exampleMeeting(lang, now);
    expect(segments.length).toBeGreaterThanOrEqual(40);
    expect(segments.length).toBeLessThanOrEqual(60);
    expect(new Set(segments.map((s) => s.speaker)).size).toBe(3);
    const length = (Date.parse(detail.meeting.ended_at!) - Date.parse(detail.meeting.started_at)) / 60_000;
    expect(length).toBeGreaterThanOrEqual(8);
    expect(length).toBeLessThanOrEqual(12);
    const said = new Map(segments.map((s) => [s.id, s]));
    for (const item of [...detail.decisions, ...detail.actions]) {
      expect(item.source!.segment_ids.every((id) => said.has(id)), item.text).toBe(true);
      expect(detail.report!.markdown).toContain(`- ${item.text}`);
    }
    // Whoever takes an action says so in one of its sentences.
    for (const a of detail.actions) {
      expect(a.source!.segment_ids.map((id) => said.get(id)!.speaker), a.text).toContain(a.owner);
      expect(a.due! > detail.meeting.started_at.slice(0, 10), a.text).toBe(true);
    }
  });

  // A note's time opens the transcript at the first sentence said at or after it.
  it.each(['fr', 'en'] as const)('opens each note at the sentence it sums up (%s)', (lang) => {
    const { detail, segments } = exampleMeeting(lang, now);
    expect(detail.notes.map((n) => segmentAt(segments, n.ts))).toEqual([-10, -17, -27, -46]);
  });

  it('is dated from today', () => {
    const { detail } = exampleMeeting('fr', now);
    expect(detail.meeting.started_at.slice(0, 10)).toBe('2026-12-25');
  });

  it('keeps its sources on its own page', () => {
    const source = { segment_ids: [-3, -4], t0: 1, t1: 2 };
    expect(sourceRoute(EXAMPLE_ID, source)).toBe('/today/example?tab=transcript&segment=-3&sources=-3,-4');
    expect(sourceRoute('abc', source)).toBe('/meetings/abc?tab=transcript&segment=-3&sources=-3,-4');
  });
});
