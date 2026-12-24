<script lang="ts">
  import { api } from '../lib/api';
  import type { MemoSummary } from '../lib/types';
  let notes = $state<MemoSummary[]>([]);
  let error = $state('');
  const load = () => api.listMemoSummaries({}).then((p) => (notes = p.memos), (e) => (error = String(e)));
  void load();
</script>

<main style="padding: 80px 20px">
  <h1>Khairan</h1>
  <button onclick={() => api.createMemo({ title: `Note ${notes.length + 1}`, body: '' }).then(load)}>Nouvelle note</button>
  {#if error}<p>{error}</p>{/if}
  <ul>
    {#each notes as n (n.id)}<li>{n.title}</li>{/each}
  </ul>
</main>
