<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './lib/Icon.svelte';
  import ProjectCard from './lib/ProjectCard.svelte';
  import Settings from './lib/Settings.svelte';
  import { app, call, hotkeyLabel, launch, search, start, toast } from './lib/store.svelte';
  import { pickFolder } from './lib/api';

  let query = $state('');
  let showSettings = $state(false);
  let scanning = $state(false);
  let searchEl: HTMLInputElement;

  onMount(() => {
    start();
  });

  const results = $derived(search(app.projects, query));
  const empty = $derived(app.loaded && !app.config?.roots.length && !app.projects.length);

  async function rescan() {
    scanning = true;
    await call('rescan', undefined, 'Lista atualizada.');
    scanning = false;
  }
  async function addProject() {
    const p = await pickFolder('Pasta do projeto');
    if (p) await call('add_project', { path: p }, 'Projeto adicionado.');
  }
  async function addRoot() {
    const p = await pickFolder('Pasta onde ficam seus projetos');
    if (p) await call('add_root', { path: p });
  }

  function onKey(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement).closest('input, textarea, select');
    if ((e.ctrlKey && e.key.toLowerCase() === 'k') || (e.key === '/' && !typing)) {
      e.preventDefault();
      searchEl?.focus();
      searchEl?.select();
    }
  }
  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && results[0]) launch(results[0]);
    if (e.key === 'Escape') query = '';
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="shell">
  <header class="top">
    <div class="brand">
      <span class="logo"><Icon name="terminal" size={15} /></span>
      <span>Lançador</span>
    </div>
    <label class="search">
      <Icon name="search" size={15} />
      <input bind:this={searchEl} bind:value={query} onkeydown={onSearchKey} placeholder="Buscar projeto…" spellcheck="false" />
      {#if app.config}<kbd title="Atalho global: abre a busca rápida de qualquer lugar">{hotkeyLabel(app.config.settings.hotkey)}</kbd>{/if}
    </label>
    <div class="actions">
      <button class="icon-btn" title="Adicionar projeto" onclick={addProject}><Icon name="plus" /></button>
      <button class="icon-btn" class:spin={scanning} title="Varrer pastas de novo" onclick={rescan}><Icon name="refresh" /></button>
      <button class="icon-btn" title="Configurações" onclick={() => (showSettings = true)}><Icon name="settings" /></button>
    </div>
  </header>

  {#if app.warning}
    <div class="banner">
      <Icon name="alert" size={15} />
      <span>{app.warning}</span>
      <button class="icon-btn" title="Dispensar" onclick={() => call('dismiss_warning')}><Icon name="x" size={14} /></button>
    </div>
  {/if}

  <main>
    {#if empty}
      <div class="empty">
        <h1>Seus projetos, a um clique.</h1>
        <p>Escolha a pasta onde ficam seus projetos. O lançador encontra cada um e lê os scripts do package.json, Cargo.toml e outros.</p>
        <div class="row">
          <button class="btn primary" onclick={addRoot}><Icon name="folder" size={15} /> Escolher pasta raiz</button>
          <button class="btn" onclick={addProject}><Icon name="plus" size={15} /> Adicionar um projeto</button>
        </div>
      </div>
    {:else if app.loaded}
      <section>
        <div class="section-head">
          <h2>{query ? 'Resultados' : 'Projetos'}</h2>
          <span class="count">{results.length}</span>
        </div>
        {#if results.length}
          <div class="grid">
            {#each results as p (p.path)}
              <ProjectCard project={p} />
            {/each}
          </div>
        {:else}
          <p class="muted">Nenhum projeto encontrado{query ? ` para “${query}”` : ''}.</p>
        {/if}
      </section>
    {/if}
  </main>
</div>

{#if showSettings && app.config}
  <Settings onclose={() => (showSettings = false)} />
{/if}

{#if toast.text}
  <div class="toast" class:error={toast.kind === 'error'} role="status">{toast.text}</div>
{/if}

<style>
  .shell {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 18px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 600;
    letter-spacing: 0.01em;
    min-width: 120px;
  }
  .logo {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: var(--accent-bg);
    color: var(--accent);
    border: 1px solid var(--accent-line);
  }
  .search {
    flex: 1;
    max-width: 620px;
    margin: 0 auto;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 8px 0 12px;
    border-radius: 10px;
    background: var(--card);
    border: 1px solid var(--line);
    color: var(--faint);
  }
  .search:focus-within {
    border-color: var(--accent-line);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 14px;
  }
  .actions {
    display: flex;
    gap: 2px;
    min-width: 120px;
    justify-content: flex-end;
  }
  .spin :global(svg) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 12px 18px 0;
    padding: 8px 8px 8px 12px;
    border-radius: 9px;
    color: var(--warn);
    background: var(--warn-bg);
    white-space: pre-line;
  }
  .banner span {
    flex: 1;
  }
  main {
    flex: 1;
    overflow-y: auto;
    padding: 6px 18px 24px;
  }
  section {
    margin-top: 16px;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }
  h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .count {
    font-size: 11.5px;
    color: var(--faint);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 10px;
  }
  .empty {
    max-width: 520px;
    margin: 12vh auto 0;
    text-align: center;
  }
  .empty h1 {
    font-size: 24px;
    font-weight: 600;
    margin: 0 0 10px;
  }
  .empty p {
    color: var(--muted);
    margin: 0 0 22px;
  }
  .row {
    display: flex;
    gap: 8px;
    justify-content: center;
    flex-wrap: wrap;
  }
  .toast {
    position: fixed;
    left: 50%;
    bottom: 56px;
    transform: translateX(-50%);
    max-width: min(560px, calc(100% - 32px));
    padding: 9px 14px;
    border-radius: 9px;
    background: var(--raise);
    border: 1px solid var(--line);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    z-index: 40;
    user-select: text;
  }
  .toast.error {
    color: #ffd2cd;
    border-color: rgba(229, 100, 91, 0.5);
    background: #2a1716;
  }
</style>
