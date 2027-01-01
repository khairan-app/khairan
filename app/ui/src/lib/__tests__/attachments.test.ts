// Unit tests for note attachments (#1095): address parsing, Markdown formatting, bare URL paste,
// external link scanning, clipboard screenshot naming, byte formatting, search grouping, drop
// routing, CodeMirror image block & file chip widgets (including the owner check), and
// MemoAutosave's empty-note protection & creation queue.
import { describe, expect, it, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { markdown } from '@codemirror/lang-markdown';
import { forceParsing } from '@codemirror/language';
import {
  attachments,
  clipboardFileName,
  fileReferencesIn,
  setAttachments,
  setAwaited,
  type AttachmentHost,
} from '../editor/attachments';
import { formatBytes } from '../format';
import { groupHits, hitPath } from '../group';
import { setLang } from '../i18n.svelte';
import { dispatchMemoDrag, dispatchMemoDrop, memoDropActive, registerMemoDrop } from '../memoDrop.svelte';
import { MemoAutosave, type MemoAutosaveIo } from '../memos';
import {
  fileMarkdown,
  parseFileAddress,
  pastedUrlMarkdown,
  scanExternalLinks,
  scanFileReferences,
  scanNamed,
} from '../references';
import type { AwaitedFile, Memo, MemoFile, SearchHit } from '../types';

const sampleFile = (overrides: Partial<MemoFile> = {}): MemoFile => ({
  id: 1,
  memo_id: 10,
  name: 'schema.png',
  mime: 'image/png',
  size: 2048,
  added_at: '2026-11-26T10:00:00Z',
  inline: true,
  embeds: [],
  ...overrides,
});

describe('file addresses and helpers', () => {
  it('parses valid steno:file/<id> addresses and rejects invalid ones', () => {
    expect(parseFileAddress('steno:file/1')).toBe(1);
    expect(parseFileAddress('steno:file/42099')).toBe(42099);
    expect(parseFileAddress('steno:file/0')).toBeNull();
    expect(parseFileAddress('steno:file/01')).toBeNull();
    expect(parseFileAddress('steno:file/-3')).toBeNull();
    expect(parseFileAddress('steno:file/abc')).toBeNull();
    expect(parseFileAddress('steno:note/1')).toBeNull();
    expect(parseFileAddress('https://example.test/1')).toBeNull();
  });

  it('scans steno:file references outside fenced and inline code', () => {
    const body = [
      'Voir [spec.pdf](steno:file/2) et ![capture](steno:file/1).',
      'Dans du code : `[ignore](steno:file/3)`',
      '```md',
      '![ignore](steno:file/4)',
      '```',
      'Aussi [un \\[crochet\\]](steno:file/5).',
    ].join('\n');
    const refs = scanFileReferences(body);
    expect(refs.map((r) => ({ id: r.fileId, embed: r.embed, label: r.label }))).toEqual([
      { id: 2, embed: false, label: 'spec.pdf' },
      { id: 1, embed: true, label: 'capture' },
      { id: 5, embed: false, label: 'un [crochet]' },
    ]);
  });

  it('scans what is not here yet by the name it has on every device', () => {
    const [plan, note] = ['steno:file/~0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f', 'steno:note/~0191e0a0-7c1e-7cc3-98c4-dc0c0c073990'];
    const body = [`Voir ![Le plan](${plan}) et [un \\[crochet\\]](${note}), \`[code](${plan})\`.`, '```', `![code](${plan})`, '```', '[a](steno:file/~0191E0A0-7c1e-7cc3-98c4-dc0c0c07398f) [b](steno:file/~1) [c](steno:file/1)'].join('\n');
    expect(scanNamed(body).map((r) => ({ url: r.url, embed: r.embed, label: r.label, raw: body.slice(r.from, r.to) }))).toEqual([
      { url: plan, embed: true, label: 'Le plan', raw: `![Le plan](${plan})` },
      { url: note, embed: false, label: 'un [crochet]', raw: `[un \\[crochet\\]](${note})` },
    ]);
  });

  it('builds Markdown for inline images and regular files', () => {
    expect(fileMarkdown(sampleFile({ id: 3, name: 'diagram [v2].png', inline: true }))).toBe(
      '![diagram \\[v2\\].png](steno:file/3)',
    );
    expect(fileMarkdown(sampleFile({ id: 4, name: 'contrat.pdf', inline: false }))).toBe(
      '[contrat.pdf](steno:file/4)',
    );
  });

  it('turns pasted bare http(s) URLs into [domain](url) without fetching', () => {
    expect(pastedUrlMarkdown('https://www.example.test/guide/intro')).toBe(
      '[example.test](https://www.example.test/guide/intro)',
    );
    expect(pastedUrlMarkdown('  http://docs.nova.test/a(1)  ')).toBe(
      '[docs.nova.test](http://docs.nova.test/a%281%29)',
    );
    expect(pastedUrlMarkdown('deux mots https://example.test')).toBeNull();
    expect(pastedUrlMarkdown('steno:note/1')).toBeNull();
    expect(pastedUrlMarkdown('javascript:alert(1)')).toBeNull();
    expect(pastedUrlMarkdown('mailto:alex@example.test')).toBeNull();
  });

  it('scans external links outside code and deduplicates by URL', () => {
    const body = [
      'Lire [Doc Nova](https://www.nova.test/doc) et https://status.nova.test/live.',
      'Encore [Doublon](https://www.nova.test/doc) et `https://ignore.test/inline`.',
      '```',
      'https://ignore.test/fence',
      '```',
      'Image distante ignorée : ![pic](https://cdn.nova.test/pic.png)',
    ].join('\n');
    expect(scanExternalLinks(body)).toEqual([
      { label: 'Doc Nova', url: 'https://www.nova.test/doc', host: 'nova.test' },
      { label: 'status.nova.test', url: 'https://status.nova.test/live', host: 'status.nova.test' },
    ]);
  });

  it('formats byte sizes cleanly', () => {
    expect(formatBytes(0)).toBe('0 o');
    expect(formatBytes(512)).toBe('512 o');
    expect(formatBytes(2048)).toBe('2 Ko');
    expect(formatBytes(1_572_864)).toBe('1,5 Mo');
    expect(formatBytes(2 * 1024 * 1024 * 1024)).toBe('2,0 Go');
    setLang('en');
    const english = [formatBytes(2048), formatBytes(1_572_864), formatBytes(2 * 1024 * 1024 * 1024)];
    setLang('fr');
    expect(english).toEqual(['2 KB', '1.5 MB', '2.0 GB']);
  });

  it('names unnamed or generic clipboard screenshots and preserves explicit filenames', () => {
    const now = new Date(2026, 10, 26, 14, 5, 9);
    const unnamed = new Blob(['png'], { type: 'image/png' });
    expect(clipboardFileName(unnamed, now)).toBe('capture-2026-11-26-140509.png');

    const generic = new File(['png'], 'image.png', { type: 'image/png' });
    expect(clipboardFileName(generic, now)).toBe('capture-2026-11-26-140509.png');

    const named = new File(['png'], 'architecture.png', { type: 'image/png' });
    expect(clipboardFileName(named, now)).toBe('architecture.png');
  });
});

describe('search grouping for memo_file hits', () => {
  it('groups memo_file hits under Notes and routes them to their note', () => {
    const hit: SearchHit = {
      kind: 'memo_file',
      meeting_id: '',
      title: 'Notes architecture',
      started_at: '2026-11-26T10:00:00Z',
      ts: null,
      segment_id: null,
      snippet: 'Budget validé pour la v2',
      memo_id: 42,
      file_id: 7,
      file_name: 'budget.txt',
    };
    const groups = groupHits([hit]);
    expect(groups).toHaveLength(1);
    expect(groups[0].kind).toBe('memo');
    expect(groups[0].id).toBe('memos');
    expect(hitPath(hit)).toBe('/notes/42');
  });
});

describe('memoDrop router', () => {
  it('routes Tauri drag and drop events while a note editor is registered', () => {
    expect(memoDropActive()).toBe(false);
    const onDrag = vi.fn();
    const onDrop = vi.fn();
    const unregister = registerMemoDrop({ onDrag, onDrop });
    expect(memoDropActive()).toBe(true);
    expect(dispatchMemoDrag(true)).toBe(true);
    expect(onDrag).toHaveBeenCalledWith(true);
    expect(dispatchMemoDrop(['/tmp/a.png', '/tmp/b.pdf'], { x: 200, y: 100 })).toBe(true);
    expect(onDrop).toHaveBeenCalledWith(['/tmp/a.png', '/tmp/b.pdf'], { x: 200, y: 100 });
    unregister();
    expect(memoDropActive()).toBe(false);
    expect(dispatchMemoDrop(['/tmp/c.png'])).toBe(false);
  });
});

describe('CodeMirror attachments extension', () => {
  function mount(doc: string, files: MemoFile[], hostOverrides: Partial<AttachmentHost> = {}) {
    const parent = document.createElement('div');
    document.body.appendChild(parent);
    const host: AttachmentHost = {
      fileUrl: vi.fn(async (id) => `data:image/png;base64,img-${id}`),
      open: vi.fn(),
      save: vi.fn(),
      attachFiles: vi.fn(),
      onDragState: vi.fn(),
      ...hostOverrides,
    };
    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc,
        extensions: [markdown(), attachments(host)],
      }),
    });
    // On a busy machine, the editor reads the end of the text a little later.
    forceParsing(view, doc.length, 5_000);
    view.dispatch({ effects: setAttachments.of(files) });
    return {
      view,
      host,
      cleanup: () => {
        view.destroy();
        parent.remove();
      },
    };
  }

  it('renders owned inline images as block widgets and non-image files as chips', async () => {
    const img = sampleFile({ id: 1, name: 'schema.png', inline: true, size: 4096 });
    const pdf = sampleFile({ id: 2, name: 'spec.pdf', mime: 'application/pdf', inline: false, size: 10240 });
    const { view, host, cleanup } = mount('![schema.png](steno:file/1)\nVoir [spec.pdf](steno:file/2)', [img, pdf]);
    try {
      const block = view.dom.querySelector('.cm-file-block') as HTMLElement | null;
      expect(block).not.toBeNull();
      expect(block?.dataset.fileId).toBe('1');
      expect(host.fileUrl).toHaveBeenCalledWith(1);

      const chip = view.dom.querySelector('.cm-file-chip') as HTMLElement | null;
      expect(chip).not.toBeNull();
      expect(chip?.dataset.fileId).toBe('2');
      expect(chip?.textContent).toContain('spec.pdf');
      expect(chip?.textContent).toContain('10 Ko');
      expect(chip?.classList.contains('cm-file-deleted')).toBe(false);

      // Clicking the chip opens the file; Mod-click edits raw Markdown instead.
      chip?.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
      expect(host.open).toHaveBeenCalledWith(pdf);
      (host.open as ReturnType<typeof vi.fn>).mockClear();

      chip?.dispatchEvent(new MouseEvent('mousedown', { button: 0, metaKey: true, bubbles: true, cancelable: true }));
      expect(host.open).not.toHaveBeenCalled();
    } finally {
      cleanup();
    }
  });

  it('draws the files a synced note embeds by their path once they are its attachments (#1277)', () => {
    const img = sampleFile({ id: 1, name: 'plan.png', embeds: ['Images/plan 1.png', 'plan 1.png'] });
    const pdf = sampleFile({ id: 2, name: 'devis.pdf', mime: 'application/pdf', inline: false, embeds: ['devis.pdf'] });
    const doc = [
      '![[plan 1.png|300]]',
      '![Le plan](Images/plan%201.png)',
      'Voir ![[devis.pdf#page=2]] et ![](plan%201.png), pas ![[absente.png]] ni [[plan 1.png]]',
      '`![[plan 1.png]]`',
      '```',
      '![[plan 1.png]]',
      '```',
    ].join('\n');
    const { view, host, cleanup } = mount(doc, []);
    const names = (sel: string) => [...view.dom.querySelectorAll(sel)].map((e) => e.textContent);
    try {
      expect(names('.cm-file-block, .cm-file-chip')).toEqual([]);
      view.dispatch({ effects: setAttachments.of([img, pdf]) });
      expect(names('.cm-file-block .cm-file-name')).toEqual(['plan.png', 'Le plan']);
      expect(names('.cm-file-chip-title')).toEqual(['devis.pdf', 'plan.png']);
      expect(view.dom.querySelector('.cm-file-deleted')).toBeNull();
      expect(view.dom.textContent).toContain('![[absente.png]]');
      expect(host.fileUrl).toHaveBeenCalledWith(1);
      view.dom.querySelector('.cm-file-chip')!.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
      expect(host.open).toHaveBeenCalledWith(pdf);
      expect(view.state.doc.toString()).toBe(doc);
    } finally {
      cleanup();
    }
  });

  describe('files that are still on another device', () => {
    const plan: AwaitedFile = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f', name: 'plan.png', mime: 'image/png', size: 4096, inline: true, embeds: ['Images/plan 1.png'] };
    const quote: AwaitedFile = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c073990', name: 'devis.pdf', mime: 'application/pdf', size: 10240, inline: false, embeds: [] };
    const doc = [`![Le plan](steno:file/~${plan.uid})`, `Voir [devis.pdf](steno:file/~${quote.uid}), ![](steno:file/~${plan.uid}) et [liste.txt](steno:file/2)`].join('\n');
    const list = sampleFile({ id: 2, name: 'liste.txt', mime: 'text/plain', inline: false, size: 2048 });
    const press = (el: Element | null, init: MouseEventInit = {}) => el!.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true, ...init }));
    const says = (view: EditorView, sel: string) => [...view.dom.querySelectorAll(sel)].map((e) => e.textContent!.replaceAll('\u00a0', ' '));

    it('are drawn in their place, and ask for nothing', () => {
      const awaited = vi.fn();
      const { view, host, cleanup } = mount(doc, [list], { awaited });
      try {
        // Not known yet: their name only.
        expect(view.dom.querySelector('.cm-file-block, .cm-file-deleted')).toBeNull();
        expect(says(view, '.cm-file-chip')).toEqual(['Le plan', 'devis.pdf', 'Fichier', 'liste.txt · 2 Ko']);
        view.dispatch({ effects: setAwaited.of([plan, quote]) });
        expect(says(view, '.cm-file-awaited .cm-file-none')).toEqual(['Image pas encore arrivée']);
        expect(says(view, '.cm-file-awaited .cm-file-meta')).toEqual(['Le plan · 4 Ko']);
        expect(says(view, '.cm-file-chip')).toEqual(['devis.pdf · pas encore arrivé', 'plan.png · pas encore arrivé', 'liste.txt · 2 Ko']);
        expect([...view.dom.querySelectorAll('.cm-file-awaited button')].map((b) => b.getAttribute('aria-label'))).toEqual(['Modifier (plan.png)']);
        press(view.dom.querySelector('.cm-file-img-wrap'));
        press(view.dom.querySelector('.cm-file-chip'));
        expect(awaited.mock.calls).toEqual([[plan], [quote]]);
        press(view.dom.querySelector('.cm-file-chip'), { metaKey: true });
        expect(awaited).toHaveBeenCalledTimes(2);
        expect([(host.fileUrl as ReturnType<typeof vi.fn>).mock.calls, (host.open as ReturnType<typeof vi.fn>).mock.calls]).toEqual([[], []]);
      } finally {
        cleanup();
      }
    });

    it('are said to be gone once the note no longer has them', () => {
      const { view, cleanup } = mount(doc, [list]);
      try {
        view.dispatch({ effects: setAwaited.of([quote]) });
        expect(says(view, '.cm-file-deleted')).toEqual(['Le plan Supprimé', 'Fichier Supprimé']);
      } finally {
        cleanup();
      }
    });

    it('are drawn too where a linked folder embeds them by their path', () => {
      const { view, cleanup } = mount('![[Images/plan 1.png]]\nVoir ![](Images/plan%201.png)', []);
      try {
        expect(view.dom.querySelector('.cm-file-block, .cm-file-chip')).toBeNull();
        view.dispatch({ effects: setAwaited.of([plan]) });
        expect(says(view, '.cm-file-awaited .cm-file-name')).toEqual(['plan.png']);
        expect(says(view, '.cm-file-chip')).toEqual(['plan.png · pas encore arrivé']);
      } finally {
        cleanup();
      }
    });

    it('are shown once they come', () => {
      const { view, host, cleanup } = mount(doc, [list]);
      try {
        view.dispatch({ effects: setAwaited.of([plan, quote]) });
        const from = view.state.doc.toString().indexOf('steno:file/~');
        view.dispatch({
          changes: { from, to: from + `steno:file/~${plan.uid}`.length, insert: 'steno:file/7' },
          effects: [setAttachments.of([list, sampleFile({ id: 7, name: 'plan.png', embeds: plan.embeds })]), setAwaited.of([quote])],
        });
        expect(view.dom.querySelector('.cm-file-awaited')).toBeNull();
        expect(view.dom.querySelector<HTMLImageElement>('.cm-file-block .cm-file-img')?.alt).toBe('Le plan');
        expect(host.fileUrl).toHaveBeenCalledWith(7);
      } finally {
        cleanup();
      }
    });

    it('are found in order among the other references', () => {
      const { view, cleanup } = mount(doc, [list]);
      try {
        view.dispatch({ effects: setAwaited.of([plan, quote]) });
        const found = fileReferencesIn(view.state, [{ from: 0, to: view.state.doc.length }]);
        expect(found.map((r) => r.file)).toEqual([`steno:file/~${plan.uid}`, `steno:file/~${quote.uid}`, `steno:file/~${plan.uid}`, 2]);
        expect(found.every((r, i) => !i || found[i - 1].to <= r.from)).toBe(true);
      } finally {
        cleanup();
      }
    });
  });

  it('keeps image blocks right through edits and fenced code (incremental scan, #1111)', () => {
    const img = sampleFile({ id: 1, name: 'schema.png', inline: true });
    const { view, cleanup } = mount(['Intro', '![schema.png](steno:file/1)', '```', '![schema.png](steno:file/1)', '```'].join('\n'), [img]);
    const blocks = () => view.dom.querySelectorAll('.cm-file-block').length;
    try {
      expect(blocks()).toBe(1);
      view.dispatch({ changes: { from: 0, insert: 'Titre\n\n' } });
      expect(blocks()).toBe(1);
      // The fence's opening line goes: the image it held becomes a block without being edited.
      const fence = view.state.doc.toString().indexOf('```\n');
      view.dispatch({ changes: { from: fence, to: fence + 4 } });
      expect(blocks()).toBe(2);
      // Text after an image on its line: no longer a block.
      const end = view.state.doc.line(4).to;
      view.dispatch({ changes: { from: end, insert: ' suite' } });
      expect(blocks()).toBe(1);
    } finally {
      cleanup();
    }
  });

  it('enforces the owner check: unknown or other-note file ids never load images or open', () => {
    const owned = sampleFile({ id: 1, name: 'mine.png', inline: true });
    const { view, host, cleanup } = mount('![secret.png](steno:file/999)\n[autre.pdf](steno:file/888)', [owned]);
    try {
      expect(view.dom.querySelector('.cm-file-block')).toBeNull();
      expect(host.fileUrl).not.toHaveBeenCalled();
      const chips = view.dom.querySelectorAll('.cm-file-chip.cm-file-deleted');
      expect(chips.length).toBe(2);
      expect(chips[0].textContent).toContain('Supprimé');
      chips[0].dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
      expect(host.open).not.toHaveBeenCalled();
    } finally {
      cleanup();
    }
  });

  it('turns a pasted bare URL outside code into [domain](url), leaving code untouched', () => {
    const { view, cleanup } = mount('Voir  et `code ` et ``', []);
    try {
      const paste = (pos: number, text: string) => {
        view.dispatch({ selection: { anchor: pos } });
        const dt = {
          items: [],
          files: [],
          getData: (type: string) => (type === 'text/plain' ? text : ''),
        } as unknown as DataTransfer;
        const ev = new Event('paste', { bubbles: true, cancelable: true }) as ClipboardEvent;
        Object.defineProperty(ev, 'clipboardData', { value: dt });
        view.contentDOM.dispatchEvent(ev);
        return ev.defaultPrevented;
      };

      expect(paste(5, 'https://www.example.test/page')).toBe(true);
      expect(view.state.doc.toString()).toContain('[example.test](https://www.example.test/page)');

      // Inside inline code: our handler does not convert to `[domain](url)`.
      const codePos = view.state.doc.toString().indexOf('`code `') + 6;
      paste(codePos, 'https://www.example.test/raw');
      expect(view.state.doc.toString()).not.toContain('[example.test](https://www.example.test/raw)');

      // Between freshly typed empty backticks: not converted either.
      const emptyCodePos = view.state.doc.toString().lastIndexOf('``') + 1;
      paste(emptyCodePos, 'https://www.example.test/empty');
      expect(view.state.doc.toString()).not.toContain('[example.test](https://www.example.test/empty)');
    } finally {
      cleanup();
    }
  });

  it('attaches a pasted clipboard screenshot with a capture-… filename', () => {
    const { view, host, cleanup } = mount('', []);
    try {
      const blob = new Blob(['fake-png'], { type: 'image/png' });
      const dt = {
        items: [{ kind: 'file', getAsFile: () => blob }],
        files: [],
        getData: () => '',
      } as unknown as DataTransfer;
      const ev = new Event('paste', { bubbles: true, cancelable: true }) as ClipboardEvent;
      Object.defineProperty(ev, 'clipboardData', { value: dt });
      view.contentDOM.dispatchEvent(ev);
      expect(ev.defaultPrevented).toBe(true);
      expect(host.attachFiles).toHaveBeenCalledTimes(1);
      const [attached] = (host.attachFiles as ReturnType<typeof vi.fn>).mock.calls[0];
      expect(attached).toHaveLength(1);
      expect(attached[0].name).toMatch(/^capture-\d{4}-\d{2}-\d{2}-\d{6}\.png$/);
    } finally {
      cleanup();
    }
  });
});

describe('MemoAutosave attachment safeguards', () => {
  function makeMemo(id: number, title: string, body: string, revision = 1): Memo {
    return {
      id,
      title,
      body,
      project_id: null,
      confidential: false,
      tags: [],
      created_at: '2026-11-26T10:00:00Z',
      updated_at: '2026-11-26T10:00:00Z',
      source: 'typed',
      revision,
    };
  }

  it('does not delete an emptied note on leave when it still has attachments', async () => {
    let current = { title: 'Note', body: 'Texte' };
    const remove = vi.fn(async () => null);
    const io: MemoAutosaveIo = {
      read: () => current,
      size: () => current.body.length,
      create: async (t) => makeMemo(1, t.title, t.body),
      update: async (id, p) => ({ ...makeMemo(id, p.title ?? '', p.body ?? '', 2), first_line: '', excerpt: '' }),
      get: async (id) => makeMemo(id, current.title, current.body),
      remove,
      stored: vi.fn(),
      failed: vi.fn(),
      hasFiles: () => true,
    };
    const saver = new MemoAutosave(io, { creates: false });
    saver.loaded(makeMemo(1, 'Note', 'Texte'));
    current = { title: '', body: '' };
    saver.typed();
    await saver.leave();
    expect(remove).not.toHaveBeenCalled();
  });

  it('saves the emptied text of a note kept for its attachments (#1201)', async () => {
    let current = { title: 'Note', body: 'Texte à retirer' };
    const update = vi.fn(async (id: number, p: { title?: string; body?: string }) => ({
      ...makeMemo(id, p.title ?? '', p.body ?? '', 2),
      first_line: '',
      excerpt: '',
    }));
    const io: MemoAutosaveIo = {
      read: () => current,
      size: () => current.body.length,
      create: async (t) => makeMemo(1, t.title, t.body),
      update,
      get: async (id) => makeMemo(id, current.title, current.body),
      remove: vi.fn(async () => null),
      stored: vi.fn(),
      failed: vi.fn(),
      hasFiles: () => true,
    };
    const saver = new MemoAutosave(io, { creates: false });
    saver.loaded(makeMemo(1, 'Note', 'Texte à retirer'));
    current = { title: '', body: '' };
    saver.typed();
    await saver.leave();
    expect(update).toHaveBeenCalled();
    const sent = update.mock.calls.at(-1)?.[1];
    expect(sent?.title ?? '').toBe('');
    expect(sent?.body ?? '').toBe('');
    expect(io.remove).not.toHaveBeenCalled();
  });

  it('ensureCreated creates a blank note once with the fallback title', async () => {
    const current = { title: '', body: '' };
    const create = vi.fn(async (t: { title: string; body: string }) => makeMemo(7, t.title, t.body));
    const stored = vi.fn();
    const io: MemoAutosaveIo = {
      read: () => current,
      size: () => 0,
      create,
      update: async () => {
        throw new Error('unexpected update');
      },
      get: async () => makeMemo(7, 'schema', ''),
      remove: vi.fn(async () => null),
      stored,
      failed: vi.fn(),
    };
    const saver = new MemoAutosave(io, { creates: true });
    const [a, b] = await Promise.all([saver.ensureCreated('schema'), saver.ensureCreated('second')]);
    expect(a).toBe(7);
    expect(b).toBe(7);
    expect(create).toHaveBeenCalledTimes(1);
    expect(create).toHaveBeenCalledWith({ title: 'schema', body: '' });
    expect(stored).toHaveBeenCalledTimes(1);
    await saver.leave();
  });
});
