<script lang="ts">
  import { untrack } from 'svelte';
  import type { Link } from '../api';
  import Icon from '../Icon.svelte';
  import { invoke } from '../api';
  import { app, call, keyOf, notify } from '../store.svelte';
  import { manualKinds } from './model';

  let { link, onclose }: { link: Partial<Link>; onclose: () => void } = $props();

  const start = untrack(() => ({ id: '', from: '', to: '', kind: 'api', label: '', note: '', ...$state.snapshot(link) }));
  let from = $state(start.from);
  let to = $state(start.to);
  let kind = $state(start.kind);
  let label = $state(start.label ?? '');
  let note = $state(start.note ?? '');

  /** Projetos e subpastas (ex.: Lyra / server). */
  const targets = $derived(
    app.projects.flatMap((p) => [{ path: p.path, label: p.name }, ...(p.parts ?? []).map((x) => ({ path: x.path, label: `${p.name} / ${x.name}` }))]),
  );
  const pick = (v: string) => targets.find((t) => keyOf(t.path) === keyOf(v))?.path ?? v;

  async function save() {
    try {
      await invoke<string>('save_link', { link: { id: start.id, from: pick(from), to: pick(to), kind, label: label.trim(), note: note.trim() } });
      notify(start.id ? 'Conexão atualizada.' : 'Conexão criada.');
      onclose();
    } catch (e) {
      notify(String(e), 'error');
    }
  }
  async function remove() {
    await call('delete_link', { id: start.id }, 'Conexão removida.');
    onclose();
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); onclose(); } if (e.key === 'Enter' && e.ctrlKey) save(); }} />

<button class="scrim" aria-label="Fechar" onclick={onclose}></button>
<div class="dialog" role="dialog" aria-label="Conexão">
  <header>
    <h2>{start.id ? 'Editar conexão' : 'Nova conexão'}</h2>
    <button class="icon-btn" title="Fechar" onclick={onclose}><Icon name="x" /></button>
  </header>
  <p class="muted small">Registre um relacionamento que a análise não encontrou. Conexões manuais contam como confirmadas.</p>
  <div class="pair">
    <label>
      <span>Projeto que usa / envia</span>
      <select class="field" bind:value={from}>
        <option value="" disabled>Escolha…</option>
        {#each targets as t}<option value={t.path} selected={keyOf(t.path) === keyOf(from)}>{t.label}</option>{/each}
      </select>
    </label>
    <button class="icon-btn swap" title="Inverter direção" onclick={() => ([from, to] = [to, from])}><Icon name="refresh" size={14} /></button>
    <label>
      <span>Projeto usado / que recebe</span>
      <select class="field" bind:value={to}>
        <option value="" disabled>Escolha…</option>
        {#each targets as t}<option value={t.path} selected={keyOf(t.path) === keyOf(to)}>{t.label}</option>{/each}
      </select>
    </label>
  </div>
  <label>
    <span>Tipo</span>
    <select class="field" bind:value={kind}>
      {#each Object.entries(manualKinds) as [k, v]}<option value={k}>{v}</option>{/each}
    </select>
  </label>
  <label>
    <span>Descrição curta (opcional)</span>
    <input class="field" bind:value={label} placeholder="Ex.: envia a escala pela API /escalas" />
  </label>
  <label>
    <span>Notas (opcional)</span>
    <textarea class="field" rows="3" bind:value={note} placeholder="Ex.: se a API mudar a rota, o bot quebra"></textarea>
  </label>
  <footer>
    {#if start.id}
      <button class="btn small ghost danger" onclick={remove}><Icon name="trash" size={13} /> Excluir</button>
    {/if}
    <span class="spacer"></span>
    <button class="btn ghost" onclick={onclose}>Cancelar</button>
    <button class="btn primary" disabled={!from || !to} onclick={save}><Icon name="check" size={14} /> Salvar</button>
  </footer>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    z-index: 30;
    cursor: default;
  }
  .dialog {
    position: fixed;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(560px, calc(100% - 32px));
    max-height: calc(100% - 48px);
    overflow-y: auto;
    z-index: 31;
    display: flex;
    flex-direction: column;
    gap: 13px;
    padding: 20px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  p {
    margin: -6px 0 0;
  }
  .small {
    font-size: 12px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  label > span {
    font-size: 12px;
    color: var(--muted);
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 30px 1fr;
    gap: 6px;
    align-items: end;
  }
  .swap {
    margin-bottom: 2px;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .btn:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
</style>
