<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './lib/Icon.svelte';
  import ProjectCard from './lib/ProjectCard.svelte';
  import Settings from './lib/Settings.svelte';
  import ProfileEditor from './lib/ProfileEditor.svelte';
  import Ecosystem from './lib/eco/Ecosystem.svelte';
  import { app, call, findTarget, hotkeyLabel, keyOf, launch, metaOf, recheckRunning, runningOf, search, start, toast } from './lib/store.svelte';
  import { openUrl, type Profile, type Project } from './lib/api';
  import { pickFolder } from './lib/api';

  let query = $state('');
  /** Aba ativa: o painel de sempre ou o mapa do ecossistema. */
  const savedView = (() => {
    try {
      return localStorage.getItem('view') === 'eco' ? 'eco' : 'panel';
    } catch {
      return 'panel';
    }
  })();
  let view = $state<'panel' | 'eco'>(savedView);
  let ecoEl = $state<ReturnType<typeof Ecosystem>>();
  function setView(v: 'panel' | 'eco') {
    view = v;
    try {
      localStorage.setItem('view', v);
    } catch {
      /* sem armazenamento */
    }
  }
  let showSettings = $state(false);
  let scanning = $state(false);
  let searchEl: HTMLInputElement;

  onMount(() => {
    start({ git: true, running: true });
  });

  const results = $derived(search(app.projects, query));
  const profiles = $derived(app.config?.profiles ?? []);
  let editingProfile = $state<Profile | null | undefined>(undefined);
  const runningList = $derived(app.projects.filter((p) => runningOf(p.path)));
  let confirmStop = $state(false);
  let confirmTimer: ReturnType<typeof setTimeout>;

  function nameOf(path: string) {
    return findTarget(path)?.label ?? path.split(/[\\/]/).pop();
  }
  function profileMissing(pr: Profile) {
    return pr.items.filter((i) => !findTarget(i.project)?.project.exists).length;
  }
  async function openProfile(pr: Profile) {
    await call('launch_profile', { id: pr.id });
    recheckRunning();
  }
  async function stopAll() {
    if (!confirmStop) {
      confirmStop = true;
      clearTimeout(confirmTimer);
      confirmTimer = setTimeout(() => (confirmStop = false), 3500);
      return;
    }
    confirmStop = false;
    await call('stop_all');
    recheckRunning();
  }
  const favorites = $derived(app.projects.filter((p) => metaOf(p.path).favorite));
  const recents = $derived.by(() => {
    const byKey = new Map(app.projects.map((p) => [keyOf(p.path), p]));
    return (app.config?.recents ?? [])
      .map((r) => ({ r, p: byKey.get(keyOf(r.path)) }))
      .filter((x): x is { r: typeof x.r; p: Project } => !!x.p && x.p.exists)
      .slice(0, 8);
  });
  /** Grupos na ordem salva; favoritos ficam só na seção de favoritos. */
  const grouped = $derived.by(() => {
    const rest = app.projects.filter((p) => !metaOf(p.path).favorite);
    const groups = (app.config?.groups ?? []).map((g) => ({ name: g, items: rest.filter((p) => metaOf(p.path).group === g) })).filter((g) => g.items.length);
    const known = new Set(groups.map((g) => g.name));
    const others = rest.filter((p) => !metaOf(p.path).group || !known.has(metaOf(p.path).group!));
    return { groups, others };
  });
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
    if (e.ctrlKey && (e.key === '1' || e.key === '2')) {
      e.preventDefault();
      setView(e.key === '1' ? 'panel' : 'eco');
      return;
    }
    if ((e.ctrlKey && e.key.toLowerCase() === 'k') || (e.key === '/' && !typing)) {
      e.preventDefault();
      searchEl?.focus();
      searchEl?.select();
    }
  }
  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && view === 'eco') ecoEl?.searchEnter();
    else if (e.key === 'Enter' && results[0]) launch(results[0]);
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
    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={view === 'panel'} class:on={view === 'panel'} title="Painel (Ctrl+1)" onclick={() => setView('panel')}>Painel</button>
      <button role="tab" aria-selected={view === 'eco'} class:on={view === 'eco'} title="Ecossistema: mapa das conexões entre projetos (Ctrl+2)" onclick={() => setView('eco')}>Ecossistema</button>
    </div>
    <label class="search">
      <Icon name="search" size={15} />
      <input bind:this={searchEl} bind:value={query} onkeydown={onSearchKey} placeholder={view === 'eco' ? 'Buscar no ecossistema…' : 'Buscar projeto…'} spellcheck="false" />
      {#if app.config}<kbd title="Atalho global: abre a busca rápida de qualquer lugar">{hotkeyLabel(app.config.settings.hotkey)}</kbd>{/if}
    </label>
    <div class="actions">
      <button class="icon-btn" title="Novo perfil: abre vários terminais de uma vez (ex.: frontend + backend)" onclick={() => (editingProfile = null)}><Icon name="layers" /></button>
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

  {#if view === 'eco'}
    <Ecosystem bind:this={ecoEl} {query} />
  {:else}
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
    {:else if app.loaded && query}
      <section>
        <div class="section-head"><h2>Resultados</h2><span class="count">{results.length}</span></div>
        {#if results.length}
          <div class="grid">
            {#each results as p (p.path)}<ProjectCard project={p} />{/each}
          </div>
        {:else}
          <p class="muted">Nenhum projeto encontrado para “{query}”.</p>
        {/if}
      </section>
    {:else if app.loaded}
      {#if favorites.length}
        <section>
          <div class="section-head"><h2>Favoritos</h2><span class="count">{favorites.length}</span></div>
          <div class="grid">
            {#each favorites as p (p.path)}<ProjectCard project={p} />{/each}
          </div>
        </section>
      {/if}

      {#if profiles.length}
      <section>
        <div class="section-head">
          <h2>Perfis</h2>
          <span class="count">{profiles.length || ''}</span>
          <button class="link" onclick={() => (editingProfile = null)}>+ novo perfil</button>
        </div>
        {#if profiles.length}
          <div class="profiles">
            {#each profiles as pr (pr.id)}
              <div class="profile">
                <div class="pr-head">
                  <Icon name="layers" size={15} />
                  <h3>{pr.name}</h3>
                  <button class="icon-btn" title="Editar perfil" onclick={() => (editingProfile = pr)}><Icon name="edit" size={14} /></button>
                </div>
                <div class="pr-items">
                  {#each pr.items as it}
                    <span class="pr-item" title={it.command || 'só o terminal'}>{nameOf(it.project)}</span>
                  {/each}
                </div>
                {#if profileMissing(pr)}<span class="chip warn"><Icon name="alert" size={11} /> {profileMissing(pr)} pasta(s) não encontrada(s)</span>{/if}
                <button class="btn primary small open-all" onclick={() => openProfile(pr)}><Icon name="play" size={11} /> Abrir tudo</button>
              </div>
            {/each}
          </div>
        {/if}
      </section>
      {/if}

      {#if recents.length}
        <section>
          <div class="section-head">
            <h2>Recentes</h2>
            <button class="link" onclick={() => call('clear_recents')}>limpar</button>
          </div>
          <div class="recents">
            {#each recents as { r, p } (r.path)}
              <div class="recent">
                <button class="recent-main" title={r.command ? `Rodar de novo: ${r.command}` : 'Abrir terminal'} onclick={() => launch(p, r.command ?? undefined, undefined, r.dir)}>
                  <Icon name={r.command ? 'play' : 'terminal'} size={12} />
                  <span class="r-name">{p.name}</span>
                  {#if r.command}<span class="r-cmd mono">{r.command}</span>{/if}
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#each grouped.groups as g (g.name)}
        <section>
          <div class="section-head"><h2>{g.name}</h2><span class="count">{g.items.length}</span></div>
          <div class="grid">
            {#each g.items as p (p.path)}<ProjectCard project={p} />{/each}
          </div>
        </section>
      {/each}

      {#if grouped.others.length}
        <section>
          <div class="section-head">
            <h2>{favorites.length || grouped.groups.length ? 'Outros projetos' : 'Projetos'}</h2>
            <span class="count">{grouped.others.length}</span>
          </div>
          <div class="grid">
            {#each grouped.others as p (p.path)}<ProjectCard project={p} />{/each}
          </div>
        </section>
      {/if}
    {/if}
  </main>
  {/if}

  <footer class="status">
    {#if runningList.length}
      <span class="run-dot"></span>
      <span><strong>{runningList.length}</strong> {runningList.length === 1 ? 'projeto rodando' : 'projetos rodando'}</span>
      <div class="run-list">
        {#each runningList as p (p.path)}
          {@const r = runningOf(p.path)!}
          <button class="run-item" title={r.ports.length ? `Abrir http://localhost:${r.ports[0]}` : r.processes.map((x) => x.name).join(', ')} onclick={() => r.ports.length && openUrl(`http://localhost:${r.ports[0]}`)}>
            {p.name}{#if r.ports.length}<span class="mono">:{r.ports.join(', :')}</span>{/if}
          </button>
        {/each}
      </div>
      <button class="btn small stop-all" class:confirm={confirmStop} onclick={stopAll}><Icon name="stop" size={11} /> {confirmStop ? 'Confirmar: parar tudo' : 'Parar tudo'}</button>
    {:else}
      <span class="muted">Nada rodando</span>
      <span class="spacer"></span>
      <span class="faint">{app.projects.length} projetos</span>
    {/if}
  </footer>
</div>

{#if editingProfile !== undefined}
  <ProfileEditor profile={editingProfile} onclose={() => (editingProfile = undefined)} />
{/if}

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
    padding: 12px 24px;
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
  .tabs {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 9px;
    background: var(--card);
    border: 1px solid var(--line-soft);
  }
  .tabs button {
    height: 28px;
    padding: 0 12px;
    border-radius: 7px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button.on {
    color: var(--accent);
    background: var(--accent-bg);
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
  .search {
    min-width: 0;
  }
  @media (max-width: 960px) {
    .search kbd {
      display: none;
    }
    .brand {
      min-width: 0;
    }
    .brand > span:last-child {
      display: none;
    }
    .actions {
      min-width: 0;
    }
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
    padding: 4px 24px 32px;
  }
  section {
    margin-top: 26px;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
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
  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));
    gap: 14px;
  }
  .profile {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 148px;
    padding: 12px 14px 12px 16px;
    border-radius: 12px;
    background: linear-gradient(180deg, rgba(230, 178, 62, 0.06), transparent 70%), var(--card);
    border: 1px solid var(--line-soft);
  }
  .pr-head {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--accent);
  }
  .pr-head h3 {
    flex: 1;
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .pr-items {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 5px;
    overflow: hidden;
  }
  .pr-item {
    height: 22px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--raise);
    font-size: 12px;
    line-height: 22px;
    color: var(--muted);
    white-space: nowrap;
  }
  .open-all {
    align-self: flex-start;
    margin-top: 2px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 24px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg);
    font-size: 12.5px;
    flex: none;
  }
  .run-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
    box-shadow: 0 0 0 3px rgba(95, 191, 138, 0.18);
  }
  .run-list {
    flex: 1;
    display: flex;
    gap: 6px;
    overflow: hidden;
    min-width: 0;
  }
  .run-item {
    display: inline-flex;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--card);
    border: 1px solid var(--line-soft);
    white-space: nowrap;
  }
  .run-item .mono {
    color: var(--ok);
    font-size: 11.5px;
  }
  .stop-all:hover,
  .stop-all.confirm {
    color: var(--danger);
    border-color: var(--danger);
  }
  .spacer {
    flex: 1;
  }
  .faint {
    color: var(--faint);
  }
  .link {
    font-size: 11.5px;
    color: var(--faint);
    margin-left: auto;
  }
  .link:hover {
    color: var(--text);
  }
  .recents {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .recent-main {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 11px;
    border-radius: 8px;
    background: var(--card);
    border: 1px solid var(--line-soft);
    max-width: 340px;
  }
  .recent-main:hover {
    border-color: var(--accent-line);
  }
  .recent-main :global(svg) {
    color: var(--accent);
    flex: none;
  }
  .r-name {
    font-weight: 600;
    white-space: nowrap;
  }
  .r-cmd {
    font-size: 11.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));
    gap: 14px;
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
