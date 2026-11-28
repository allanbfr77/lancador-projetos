<script lang="ts">
  import { untrack } from 'svelte';
  import type { Profile, ProfileItem } from './api';
  import Icon from './Icon.svelte';
  import { app, call, keyOf, metaOf } from './store.svelte';

  let { profile, onclose }: { profile: Profile | null; onclose: () => void } = $props();

  const start = untrack(() => (profile ? $state.snapshot(profile) : { id: '', name: '', items: [] as ProfileItem[] }));
  let name = $state(start.name);
  let items = $state<ProfileItem[]>(start.items.length ? start.items : [{ project: '', command: '' }]);

  const projects = $derived(app.projects.filter((p) => p.exists || items.some((i) => keyOf(i.project) === keyOf(p.path))));

  /** Projetos e suas subpastas (ex.: Lyra / controller) para escolher no perfil. */
  const targets = $derived(projects.flatMap((p) => [
    { path: p.path, label: p.name },
    ...(p.parts ?? []).map((x) => ({ path: x.path, label: `${p.name} / ${x.name}` })),
  ]));

  function commandsOf(path: string) {
    const k = keyOf(path);
    const p = app.projects.find((x) => keyOf(x.path) === k);
    if (p) return [...p.scripts.filter((s) => !s.dir && s.source !== 'browser').map((s) => s.command), ...(metaOf(p.path).commands ?? []).map((c) => c.cmd)];
    const parent = app.projects.find((x) => x.parts?.some((y) => keyOf(y.path) === k));
    return parent ? parent.scripts.filter((s) => s.dir && keyOf(s.dir) === k).map((s) => s.command) : [];
  }

  function pickProject(i: number, path: string) {
    items[i].project = path;
    const cmds = commandsOf(path);
    const dev = cmds.find((c) => /\b(dev|start)\b/.test(c)) ?? cmds[0] ?? '';
    if (!items[i].command) items[i].command = dev;
  }

  async function save() {
    const r = await call<string>('save_profile', {
      profile: { id: start.id, name: name.trim(), items: $state.snapshot(items).filter((i) => i.project) },
    });
    if (r !== undefined) onclose();
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape') onclose(); if (e.key === 'Enter' && e.ctrlKey) save(); }} />

<button class="scrim" aria-label="Fechar" onclick={onclose}></button>
<div class="dialog" role="dialog" aria-label="Perfil">
  <header>
    <h2>{profile?.id ? 'Editar perfil' : 'Novo perfil'}</h2>
    <button class="icon-btn" title="Fechar" onclick={onclose}><Icon name="x" /></button>
  </header>
  <label>
    <span>Nome</span>
    <input class="field" bind:value={name} placeholder="Ex.: Site completo" {@attach (el) => { if (!profile?.id) el.focus(); }} />
  </label>

  <div class="items">
    <div class="items-head">
      <span>Terminais</span>
      <span class="muted small">cada linha abre uma aba com o comando</span>
    </div>
    {#each items as it, i}
      <div class="item">
        <select class="field" value={it.project} onchange={(e) => pickProject(i, e.currentTarget.value)}>
          <option value="" disabled>Projeto…</option>
          {#each targets as t}<option value={t.path}>{t.label}</option>{/each}
        </select>
        <input class="field mono" bind:value={it.command} list={`cmds-${i}`} placeholder="comando (vazio = só terminal)" />
        <datalist id={`cmds-${i}`}>
          {#each commandsOf(it.project) as c}<option value={c}></option>{/each}
        </datalist>
        <button class="icon-btn" title="Remover" onclick={() => items.splice(i, 1)}><Icon name="trash" size={14} /></button>
      </div>
    {/each}
    <button class="btn small ghost add" onclick={() => items.push({ project: '', command: '' })}><Icon name="plus" size={13} /> Adicionar terminal</button>
  </div>

  <footer>
    {#if profile?.id}
      <button class="btn small ghost danger" onclick={async () => { await call('delete_profile', { id: profile.id }); onclose(); }}><Icon name="trash" size={13} /> Excluir</button>
    {/if}
    <span class="spacer"></span>
    <button class="btn ghost" onclick={onclose}>Cancelar</button>
    <button class="btn primary" onclick={save}><Icon name="check" size={14} /> Salvar</button>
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
    width: min(640px, calc(100% - 32px));
    max-height: calc(100% - 48px);
    overflow-y: auto;
    z-index: 31;
    display: flex;
    flex-direction: column;
    gap: 14px;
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
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  label > span,
  .items-head > span:first-child {
    font-size: 12px;
    color: var(--muted);
  }
  .small {
    font-size: 11.5px;
  }
  .items {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .items-head {
    display: flex;
    justify-content: space-between;
  }
  .item {
    display: grid;
    grid-template-columns: 190px 1fr 30px;
    gap: 6px;
    align-items: center;
  }
  .add {
    align-self: flex-start;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
</style>
