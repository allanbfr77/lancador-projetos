<script lang="ts">
  import type { Project } from './api';
  import Icon from './Icon.svelte';
  import ProjectEditor from './ProjectEditor.svelte';
  import ProfileEditor from './ProfileEditor.svelte';
  import type { Profile } from './api';
  import { call, gitOf, launch, localUrl, metaOf, recheckRunning, runScript, runningOf, saveMeta } from './store.svelte';
  import { openUrl, pickFolder } from './api';

  let { project: p }: { project: Project } = $props();

  const PRIMARY = ['dev', 'start', 'dev:start', 'serve', 'cargo run', 'go run', 'dotnet run', 'runserver'];
  const LIMIT = 6;
  let expanded = $state(false);
  let menu = $state(false);
  let editing = $state(false);
  let draft = $state<Profile | null>(null);

  /** Perfil pronto com o script principal de cada subpasta (ex.: controller + server). */
  function profileFromParts() {
    menu = false;
    draft = {
      id: '',
      name: p.name,
      items: p.parts.map((part) => {
        const own = p.scripts.filter((s) => s.dir === part.path);
        const main = own.find((s) => /· (dev|start)$/.test(s.name)) ?? own.find((s) => !s.name.endsWith('install')) ?? own[0];
        return { project: part.path, command: main?.command ?? '' };
      }),
    };
  }
  const git = $derived(gitOf(p.path));
  const run = $derived(runningOf(p.path));
  const url = $derived(localUrl(p.path));

  async function stop() {
    await call('stop_project', { path: p.path });
    recheckRunning();
  }

  const meta = $derived(metaOf(p.path));
  const own = $derived(p.scripts.filter((s) => !s.dir));
  const primary = $derived(own.find((s) => PRIMARY.includes(s.name))?.name);
  const shown = $derived(expanded ? own : own.slice(0, LIMIT));
  /** Scripts de cada subpasta, com o principal (start/dev) primeiro. */
  const partGroups = $derived(
    (p.parts ?? []).map((part) => {
      const list = p.scripts
        .filter((s) => s.dir === part.path)
        .map((s) => ({ ...s, short: s.name.slice(part.name.length + 3) }));
      const rank = (n: string) => (PRIMARY.includes(n) ? PRIMARY.indexOf(n) : 100);
      list.sort((a, b) => rank(a.short) - rank(b.short));
      return { part, list };
    }),
  );
  let openParts = $state<Record<string, boolean>>({});
  const PART_LIMIT = 3;
  const kindLabel: Record<string, string> = {
    node: 'Node',
    rust: 'Rust',
    python: 'Python',
    go: 'Go',
    deno: 'Deno',
    dotnet: '.NET',
    docker: 'Docker',
    supabase: 'Supabase',
  };
  const kinds = $derived(p.kinds.filter((k) => k !== 'git' && kindLabel[k]));

  async function relink() {
    const n = await pickFolder(`Nova pasta de ${p.name}`);
    if (n) await call('relink_project', { old: p.path, new: n }, 'Projeto reconectado.');
  }
  function remove(forget: boolean) {
    menu = false;
    call('remove_project', { path: p.path, forget }, 'Removido da lista.');
  }
</script>

<article class="card" class:missing={!p.exists} class:running={!!run}>
  <header>
    <div class="title">
      <h3 title={p.path}>{p.name}</h3>
      {#if p.packageManager}<span class="chip">{p.packageManager}</span>{/if}
      {#each kinds as k}{#if !(k === 'node' && p.packageManager)}<span class="chip">{kindLabel[k]}</span>{/if}{/each}
    </div>
    <div class="menu-wrap">
      <button class="icon-btn" class:on={meta.favorite} title={meta.favorite ? 'Tirar dos favoritos' : 'Favoritar'} onclick={() => saveMeta(p.path, { favorite: !meta.favorite })}><Icon name="star" size={15} fill={meta.favorite} /></button>
      <button class="icon-btn" title="Mais opções" onclick={() => (menu = !menu)}><Icon name="more" /></button>
      {#if menu}
        <button class="backdrop" aria-label="Fechar menu" onclick={() => (menu = false)}></button>
        <div class="menu">
          <button onclick={() => { menu = false; editing = true; }}><Icon name="edit" size={14} /> Editar nome, grupo, notas e comandos</button>
          {#if p.parts?.length > 1}
            <button onclick={profileFromParts}><Icon name="layers" size={14} /> Criar perfil com {p.parts.map((x) => x.name).join(' + ')}</button>
          {/if}
          <button onclick={() => remove(false)}><Icon name="x" size={14} /> Tirar da lista</button>
          <button onclick={() => remove(true)}><Icon name="trash" size={14} /> Tirar e apagar dados salvos</button>
        </div>
      {/if}
    </div>
  </header>
  <div class="path mono" title={p.path}><bdi>{p.path}</bdi></div>
  {#if run}
    <div class="row run-row">
      <span class="chip ok" title={run.processes.map((x) => x.name).join(', ')}><span class="dot"></span>rodando</span>
      {#each run.ports.slice(0, 4) as port}
        <button class="chip port" title={`Abrir http://localhost:${port}`} onclick={() => openUrl(`http://localhost:${port}`)}>:{port}</button>
      {/each}
      <button class="chip stop" title="Parar o que está rodando (os terminais continuam abertos)" onclick={stop}><Icon name="stop" size={10} /> parar</button>
    </div>
  {/if}
  {#if p.exists && (git?.branch || meta.group)}
    <div class="row meta-row">
      {#if git?.branch}
        <span class="chip" title="Branch atual"><Icon name="branch" size={12} />{git.branch}</span>
        {#if git.changes}
          <span class="chip warn" title="Alterações não commitadas">● {git.changes} {git.changes === 1 ? 'alteração' : 'alterações'}</span>
        {/if}
      {/if}
      {#if meta.group}<span class="chip accent">{meta.group}</span>{/if}
    </div>
  {/if}

  {#if !p.exists}
    <div class="alert">
      <Icon name="alert" size={14} />
      <span>Pasta não encontrada. Foi movida ou apagada?</span>
    </div>
    <div class="row">
      <button class="btn small" onclick={relink}><Icon name="folder" size={14} /> Localizar pasta</button>
      <button class="btn small ghost" onclick={() => remove(true)}>Remover</button>
    </div>
  {:else}
    {#if p.needsInstall}
      <div class="row"><span class="chip warn"><Icon name="alert" size={12} /> Dependências não instaladas</span></div>
    {/if}
    {#if meta.notes}<p class="notes">{meta.notes}</p>{/if}

    {#if p.scripts.length || meta.commands?.length}
      <div class="scripts">
        {#each shown as s (s.name + s.command)}
          <button class="script" class:primary={s.name === primary} title={s.command} onclick={() => runScript(p, s)}>
            <Icon name="play" size={10} />{s.name}
          </button>
        {/each}
        {#if own.length > LIMIT}
          <button class="script more" onclick={() => (expanded = !expanded)}>{expanded ? 'menos' : `+${own.length - LIMIT}`}</button>
        {/if}
        {#each meta.commands ?? [] as c}
          <button class="script custom" title={c.cmd} onclick={() => launch(p, c.cmd, c.name)}><Icon name="play" size={10} />{c.name}</button>
        {/each}
      </div>
      {#each partGroups as g (g.part.path)}
        <div class="part">
          <span class="part-name" title={g.part.path}><Icon name="folder" size={11} />{g.part.name}</span>
          {#each openParts[g.part.path] ? g.list : g.list.slice(0, PART_LIMIT) as s (s.name)}
            <button class="script" class:primary={PRIMARY.includes(s.short)} title={`${s.command}  (em ${g.part.name})`} onclick={() => runScript(p, s)}>
              <Icon name="play" size={10} />{s.short}
            </button>
          {/each}
          {#if g.list.length > PART_LIMIT}
            <button class="script more" onclick={() => (openParts[g.part.path] = !openParts[g.part.path])}>{openParts[g.part.path] ? 'menos' : `+${g.list.length - PART_LIMIT}`}</button>
          {/if}
        </div>
      {/each}
    {:else}
      <div class="muted small">Nenhum script encontrado.</div>
    {/if}

    <footer>
      <button class="btn small" title="Abrir terminal na pasta" onclick={() => launch(p)}><Icon name="terminal" size={14} /> Terminal</button>
      <button class="icon-btn" title="Abrir no editor" onclick={() => call('open_editor', { path: p.path })}><Icon name="code" /></button>
      <button class="icon-btn" title="Abrir no Explorer" onclick={() => call('open_explorer', { path: p.path })}><Icon name="folder" /></button>
      {#if url}
        <button class="icon-btn" title={`Abrir ${url}`} onclick={() => openUrl(url!)}><Icon name="globe" /></button>
      {/if}
      {#if git?.webUrl}
        <button class="icon-btn" title={`Abrir repositório: ${git.webUrl}`} onclick={() => openUrl(git!.webUrl!)}><Icon name="github" /></button>
      {/if}
      <button class="icon-btn edit" title="Editar notas e comandos" onclick={() => (editing = true)}><Icon name="note" /></button>
    </footer>
  {/if}
</article>

{#if editing}
  <ProjectEditor project={p} onclose={() => (editing = false)} />
{/if}
{#if draft}
  <ProfileEditor profile={draft} onclose={() => (draft = null)} />
{/if}

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 14px 12px;
    background: var(--card);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
    min-width: 0;
    transition: border-color 0.15s, background 0.15s;
  }
  .card:hover {
    border-color: var(--line);
    background: var(--card-hover);
  }
  .card.missing {
    border-style: dashed;
    opacity: 0.85;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex-wrap: wrap;
  }
  h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .path {
    font-size: 11.5px;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    margin-top: -4px;
  }
  .alert {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--warn);
    font-size: 12.5px;
  }
  .row {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .notes {
    margin: 0;
    font-size: 12.5px;
    color: var(--muted);
    white-space: pre-wrap;
    border-left: 2px solid var(--accent-line);
    padding-left: 8px;
  }
  .small {
    font-size: 12.5px;
  }
  .scripts {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .script {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 9px;
    border-radius: 7px;
    background: var(--raise);
    border: 1px solid transparent;
    font-family: var(--mono);
    font-size: 12px;
    color: #d6d5d1;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .script :global(svg) {
    color: var(--faint);
    flex: none;
  }
  .script:hover {
    border-color: var(--accent-line);
    color: var(--text);
  }
  .script:hover :global(svg) {
    color: var(--accent);
  }
  .script.primary {
    background: var(--accent-bg);
    border-color: var(--accent-line);
    color: var(--accent);
  }
  .script.primary :global(svg) {
    color: var(--accent);
  }
  .part {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    padding-top: 6px;
    border-top: 1px dashed var(--line-soft);
  }
  .part-name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 84px;
    font-size: 12px;
    color: var(--muted);
  }
  .part-name :global(svg) {
    color: var(--faint);
  }
  .script.custom {
    border-color: var(--line);
    background: transparent;
  }
  .script.more {
    color: var(--muted);
    font-family: var(--font);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-top: auto;
    padding-top: 4px;
  }
  footer .btn {
    margin-right: 4px;
  }
  .menu-wrap {
    position: relative;
    flex: none;
    display: flex;
  }
  .meta-row {
    margin-top: -2px;
  }
  .card.running {
    border-color: rgba(95, 191, 138, 0.28);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
    box-shadow: 0 0 0 3px rgba(95, 191, 138, 0.18);
  }
  .chip.port {
    font-family: var(--mono);
    color: var(--ok);
    background: var(--ok-bg);
    cursor: pointer;
  }
  .chip.port:hover {
    text-decoration: underline;
  }
  .chip.stop {
    cursor: pointer;
  }
  .chip.stop:hover {
    color: var(--danger);
    background: var(--danger-bg);
  }
  footer .edit {
    margin-left: auto;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 5;
    cursor: default;
  }
  .menu {
    position: absolute;
    right: 0;
    top: 32px;
    z-index: 6;
    min-width: 230px;
    padding: 5px;
    background: var(--raise);
    border: 1px solid var(--line);
    border-radius: 9px;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.45);
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 9px;
    border-radius: 6px;
    text-align: left;
    color: var(--text);
  }
  .menu button:hover {
    background: var(--line);
  }
</style>
