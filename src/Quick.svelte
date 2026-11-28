<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from './lib/Icon.svelte';
  import { app, call, keyOf, metaOf, search, start, refresh, toast } from './lib/store.svelte';
  import type { Profile } from './lib/api';
  import { invoke, listen, type Project } from './lib/api';

  let query = $state('');
  let sel = $state(0);
  /** -1 = linha do projeto; >= 0 = script escolhido. */
  let scriptSel = $state(-1);
  let input: HTMLInputElement;
  let listEl: HTMLDivElement;

  onMount(() => {
    start();
    listen('quick-open', async () => {
      query = '';
      sel = 0;
      scriptSel = -1;
      await refresh();
      await tick();
      input?.focus();
    });
    input?.focus();
  });

  /** Sem busca: recentes, favoritos e o resto. */
  const ordered = $derived.by(() => {
    const ps = app.projects.filter((p) => p.exists);
    if (query.trim()) return search(ps, query);
    const recent = (app.config?.recents ?? []).map((r) => keyOf(r.path));
    const rank = (p: Project) => {
      const i = recent.indexOf(keyOf(p.path));
      if (i >= 0) return i;
      return metaOf(p.path).favorite ? 100 : 1000;
    };
    return [...ps].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  });
  type Entry = { kind: 'project'; p: Project } | { kind: 'profile'; pr: Profile };
  const profileHits = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const all = app.config?.profiles ?? [];
    return q ? all.filter((pr) => pr.name.toLowerCase().includes(q)) : all;
  });
  const results = $derived<Entry[]>([
    ...profileHits.slice(0, 5).map((pr) => ({ kind: 'profile' as const, pr })),
    ...ordered.slice(0, 50).map((p) => ({ kind: 'project' as const, p })),
  ]);
  const entry = $derived(results[sel]);
  const current = $derived(entry?.kind === 'project' ? entry.p : undefined);
  type Item = { name: string; cmd: string; source?: string; dir?: string };
  const items = $derived<Item[]>(current ? [...current.scripts.map((s) => ({ name: s.name, cmd: s.command, source: s.source, dir: s.dir })), ...(metaOf(current.path).commands ?? []).map((c) => ({ name: c.name, cmd: c.cmd }))] : []);

  $effect(() => {
    query;
    sel = 0;
    scriptSel = -1;
  });

  async function scrollSel() {
    await tick();
    listEl?.querySelector('.row.sel')?.scrollIntoView({ block: 'nearest' });
  }

  async function hide() {
    await invoke('hide_quick');
  }

  async function run(p: Project | undefined, item?: Item) {
    if (!p) return;
    const r = item?.source === 'browser'
      ? await call('open_file', { path: item.cmd })
      : await call('launch', { path: p.path, command: item?.cmd ?? null, name: item?.name ?? null, dir: item?.dir ?? null });
    if (r !== undefined) hide();
  }

  function onKey(e: KeyboardEvent) {
    const n = results.length;
    switch (e.key) {
      case 'Escape':
        e.preventDefault();
        if (scriptSel >= 0) scriptSel = -1;
        else if (query) query = '';
        else hide();
        break;
      case 'ArrowDown':
        e.preventDefault();
        if (n) sel = (sel + 1) % n;
        scriptSel = -1;
        scrollSel();
        break;
      case 'ArrowUp':
        e.preventDefault();
        if (n) sel = (sel - 1 + n) % n;
        scriptSel = -1;
        scrollSel();
        break;
      case 'Tab':
      case 'ArrowRight':
        if (e.key === 'ArrowRight' && input.selectionStart !== query.length) return;
        if (!items.length) return;
        e.preventDefault();
        scriptSel = e.shiftKey ? (scriptSel <= 0 ? items.length - 1 : scriptSel - 1) : (scriptSel + 1) % items.length;
        break;
      case 'ArrowLeft':
        if (scriptSel < 0) return;
        e.preventDefault();
        scriptSel = scriptSel - 1;
        break;
      case 'Enter':
        e.preventDefault();
        if (e.ctrlKey && current) {
          call('open_editor', { path: current.path }).then((r) => {
            if (r !== undefined) hide();
          });
        } else if (entry?.kind === 'profile') {
          call('launch_profile', { id: entry.pr.id }).then((r) => {
            if (r !== undefined) hide();
          });
        } else if (scriptSel >= 0) {
          run(current, items[scriptSel]);
        } else run(current);
        break;
    }
  }
</script>

<div class="quick">
  <div class="bar">
    <Icon name="search" size={17} />
    <input bind:this={input} bind:value={query} onkeydown={onKey} placeholder="Abrir projeto…" spellcheck="false" autocomplete="off" />
    <button class="icon-btn" title="Abrir janela principal" onclick={() => { invoke('show_main'); hide(); }}><Icon name="layers" size={15} /></button>
  </div>
  <div class="list" bind:this={listEl}>
    {#each results as e, i (e.kind === 'project' ? e.p.path : 'perfil:' + e.pr.id)}
      {#if e.kind === 'profile'}
        <div class="row" class:sel={i === sel} role="option" aria-selected={i === sel} tabindex="-1" onmousemove={() => { if (sel !== i) { sel = i; scriptSel = -1; } }} onclick={() => call('launch_profile', { id: e.pr.id }).then((r) => { if (r !== undefined) hide(); })} onkeydown={() => {}}>
          <span class="pr-icon"><Icon name="layers" size={15} /></span>
          <div class="info">
            <div class="name">{e.pr.name} <span class="tag">perfil</span></div>
            <div class="path">{e.pr.items.length} {e.pr.items.length === 1 ? 'terminal' : 'terminais'} · Enter abre tudo</div>
          </div>
        </div>
      {:else}
      {@const p = e.p}
      <div class="row" class:sel={i === sel} role="option" aria-selected={i === sel} tabindex="-1" onmousemove={() => { if (sel !== i) { sel = i; scriptSel = -1; } }} onclick={() => run(p)} onkeydown={() => {}}>
        <div class="info">
          <div class="name">{p.name}{#if metaOf(p.path).favorite}<span class="star"><Icon name="star" size={11} fill /></span>{/if}</div>
          <div class="path mono">{p.path}</div>
        </div>
        {#if i === sel && items.length}
          <div class="scripts">
            {#each items.slice(0, 6) as s, j}
              <button class="s" class:on={scriptSel === j} title={s.cmd} onclick={(ev) => { ev.stopPropagation(); run(p, s); }}>{s.name}</button>
            {/each}
            {#if items.length > 6 && scriptSel >= 6}<span class="s on">{items[scriptSel].name}</span>{/if}
          </div>
        {/if}
      </div>
      {/if}
    {:else}
      <div class="none">{app.loaded ? 'Nenhum projeto encontrado.' : 'Carregando…'}</div>
    {/each}
  </div>
  <footer>
    <span><kbd>Enter</kbd> terminal</span>
    <span><kbd>Tab</kbd> escolher script</span>
    <span><kbd>Ctrl</kbd>+<kbd>Enter</kbd> editor</span>
    <span><kbd>Esc</kbd> fechar</span>
  </footer>
  {#if toast.text && toast.kind === 'error'}<div class="err">{toast.text}</div>{/if}
</div>

<style>
  .quick {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--panel);
    border: 1px solid var(--line);
    position: relative;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px 0 16px;
    height: 56px;
    border-bottom: 1px solid var(--line-soft);
    color: var(--accent);
    flex: none;
  }
  .bar input {
    flex: 1;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 17px;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    cursor: pointer;
    min-height: 48px;
  }
  .row.sel {
    background: var(--raise);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }
  .pr-icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--accent);
    background: var(--accent-bg);
  }
  .tag {
    font-size: 10.5px;
    font-weight: 500;
    color: var(--accent);
    border: 1px solid var(--accent-line);
    border-radius: 5px;
    padding: 0 5px;
  }
  .star {
    color: var(--accent);
    display: inline-flex;
  }
  .path {
    font-size: 11px;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .scripts {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
    justify-content: flex-end;
    max-width: 60%;
  }
  .s {
    font: 11.5px var(--mono);
    padding: 3px 8px;
    border-radius: 6px;
    background: var(--line-soft);
    color: var(--muted);
    border: 1px solid transparent;
  }
  .s:hover,
  .s.on {
    color: var(--accent);
    border-color: var(--accent-line);
    background: var(--accent-bg);
  }
  .none {
    padding: 30px;
    text-align: center;
    color: var(--muted);
  }
  footer {
    display: flex;
    gap: 16px;
    padding: 9px 16px;
    border-top: 1px solid var(--line-soft);
    font-size: 11.5px;
    color: var(--faint);
    flex: none;
  }
  .err {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 44px;
    padding: 8px 12px;
    border-radius: 8px;
    background: #2a1716;
    color: #ffd2cd;
    border: 1px solid rgba(229, 100, 91, 0.5);
  }
</style>
