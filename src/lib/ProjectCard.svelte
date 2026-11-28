<script lang="ts">
  import type { Profile, Project } from './api';
  import Icon from './Icon.svelte';
  import ProjectEditor from './ProjectEditor.svelte';
  import ProfileEditor from './ProfileEditor.svelte';
  import ScriptMenu from './ScriptMenu.svelte';
  import { call, gitOf, launch, localUrl, metaOf, recheckRunning, runScript, runningOf, saveMeta } from './store.svelte';
  import { openUrl, pickFolder } from './api';

  let { project: p }: { project: Project } = $props();

  const PRIMARY = ['dev', 'start', 'dev:start', 'serve', 'cargo run', 'go run', 'dotnet run', 'runserver', 'abrir index.html'];
  const kindLabel: Record<string, string> = {
    node: 'Node',
    rust: 'Rust',
    python: 'Python',
    go: 'Go',
    deno: 'Deno',
    dotnet: '.NET',
    docker: 'Docker',
    supabase: 'Supabase',
    web: 'HTML',
  };

  let menu = $state(false);
  let editing = $state(false);
  let scriptsOpen = $state(false);
  let scriptsBtn = $state<HTMLButtonElement>();
  let draft = $state<Profile | null>(null);

  const meta = $derived(metaOf(p.path));
  const git = $derived(gitOf(p.path));
  const run = $derived(runningOf(p.path));
  const url = $derived(localUrl(p.path));
  const total = $derived(p.scripts.length + (meta.commands?.length ?? 0));
  const tag = $derived(p.packageManager ?? kindLabel[p.kinds.find((k) => kindLabel[k]) ?? ''] ?? '');

  /** Botão principal: o escolhido pelo usuário, senão dev/start da raiz, senão o de uma subpasta. */
  const main = $derived.by(() => {
    if (meta.main) {
      const m = p.scripts.find((s) => s.name === meta.main);
      if (m) return m;
    }
    const short = (n: string) => n.split(' · ').pop()!;
    const rank = (n: string) => {
      const i = PRIMARY.indexOf(short(n));
      return i < 0 ? 100 : i;
    };
    const root = p.scripts.filter((s) => !s.dir && s.name !== 'install');
    const best = [...root].sort((a, b) => rank(a.name) - rank(b.name))[0];
    if (best && rank(best.name) < 100) return best;
    const parts = p.scripts.filter((s) => s.dir && rank(s.name) < 100).sort((a, b) => rank(a.name) - rank(b.name));
    return parts[0] ?? best ?? p.scripts[0];
  });

  function profileFromParts() {
    menu = false;
    draft = {
      id: '',
      name: p.name,
      items: p.parts.map((part) => {
        const own = p.scripts.filter((s) => s.dir === part.path);
        const m = own.find((s) => /· (dev|start)$/.test(s.name)) ?? own.find((s) => !s.name.endsWith('install')) ?? own[0];
        return { project: part.path, command: m?.command ?? '' };
      }),
    };
  }
  async function stop() {
    await call('stop_project', { path: p.path });
    recheckRunning();
  }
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
    <h3 title={p.name}>{p.name}</h3>
    {#if tag}<span class="tag">{tag}</span>{/if}
    <span class="spacer"></span>
    <button class="icon-btn star" class:on={meta.favorite} title={meta.favorite ? 'Tirar dos favoritos' : 'Favoritar'} onclick={() => saveMeta(p.path, { favorite: !meta.favorite })}>
      <Icon name="star" size={14} fill={meta.favorite} />
    </button>
    <div class="menu-wrap">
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

  {#if !p.exists}
    <div class="status warn-line"><Icon name="alert" size={13} /> Pasta não encontrada. Foi movida ou apagada?</div>
    <div class="actions">
      <button class="btn small" onclick={relink}><Icon name="folder" size={13} /> Localizar pasta</button>
      <button class="btn small ghost" onclick={() => remove(true)}>Remover</button>
    </div>
  {:else}
    <div class="status">
      {#if run}
        <span class="st ok" title={run.processes.map((x) => x.name).join(', ')}><span class="dot"></span>rodando</span>
        {#each run.ports.slice(0, 2) as port}
          <button class="st port" title={`Abrir http://localhost:${port}`} onclick={() => openUrl(`http://localhost:${port}`)}>:{port}</button>
        {/each}
        <button class="st stop" title="Parar (os terminais continuam abertos)" onclick={stop}><Icon name="stop" size={9} /> parar</button>
      {/if}
      {#if git?.branch}
        <span class="st" title="Branch atual"><Icon name="branch" size={11} />{git.branch}</span>
        {#if git.changes}<span class="st warn" title="Alterações não commitadas">● {git.changes}</span>{/if}
      {/if}
      {#if p.needsInstall}<span class="st warn" title="Dependências não instaladas (node_modules ausente)"><Icon name="alert" size={11} /> instalar</span>{/if}
      {#if meta.group}<span class="st accent">{meta.group}</span>{/if}
      {#if meta.notes}<span class="st note" title={meta.notes}><Icon name="note" size={11} /> nota</span>{/if}
    </div>

    <div class="actions">
      {#if main}
        <button class="btn small run" title={`${main.command}${main.dir ? `  (em ${main.name.split(' · ')[0]})` : ''}`} onclick={() => runScript(p, main)}>
          <Icon name={main.source === 'browser' ? 'globe' : 'play'} size={10} /><span class="mono">{main.name}</span>
        </button>
      {/if}
      {#if total > (main ? 1 : 0)}
        <button class="btn small ghost scripts" bind:this={scriptsBtn} class:open={scriptsOpen} onclick={() => (scriptsOpen = !scriptsOpen)} title="Todos os scripts">
          Scripts <span class="count">{total}</span>
        </button>
      {/if}
      <span class="spacer"></span>
      <button class="icon-btn" title="Abrir terminal na pasta" onclick={() => launch(p)}><Icon name="terminal" size={15} /></button>
      <button class="icon-btn" title="Abrir no editor" onclick={() => call('open_editor', { path: p.path })}><Icon name="code" size={15} /></button>
      <button class="icon-btn" title="Abrir no Explorer" onclick={() => call('open_explorer', { path: p.path })}><Icon name="folder" size={15} /></button>
      {#if git?.webUrl}
        <button class="icon-btn" title={`Repositório: ${git.webUrl}`} onclick={() => openUrl(git!.webUrl!)}><Icon name="github" size={15} /></button>
      {/if}
      {#if url}
        <button class="icon-btn live" title={`Abrir ${url}`} onclick={() => openUrl(url!)}><Icon name="globe" size={15} /></button>
      {/if}
    </div>
  {/if}
</article>

{#if scriptsOpen && scriptsBtn}
  <ScriptMenu project={p} anchor={scriptsBtn} onclose={() => (scriptsOpen = false)} />
{/if}
{#if editing}
  <ProjectEditor project={p} onclose={() => (editing = false)} />
{/if}
{#if draft}
  <ProfileEditor profile={draft} onclose={() => (draft = null)} />
{/if}

<style>
  .card {
    display: grid;
    grid-template-rows: auto auto 1fr auto;
    gap: 6px;
    height: 148px;
    padding: 14px 14px 12px 16px;
    background: var(--card);
    border: 1px solid var(--line-soft);
    border-radius: 12px;
    min-width: 0;
    transition: border-color 0.15s, background 0.15s;
  }
  .card:hover {
    border-color: var(--line);
    background: var(--card-hover);
  }
  .card.running {
    border-color: rgba(95, 191, 138, 0.3);
  }
  .card.missing {
    border-style: dashed;
  }
  header {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    margin: -4px -6px 0 0;
  }
  h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    flex: none;
    font-size: 11px;
    color: var(--faint);
  }
  .spacer {
    flex: 1;
  }
  .star {
    opacity: 0;
  }
  .card:hover .star,
  .star.on {
    opacity: 1;
  }
  .path {
    font-size: 11.5px;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    margin-top: -3px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    overflow: hidden;
    white-space: nowrap;
    min-width: 0;
    align-self: center;
  }
  .warn-line {
    color: var(--warn);
    font-size: 12.5px;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    color: var(--muted);
    background: var(--raise);
    flex: none;
  }
  .st.ok {
    color: var(--ok);
    background: var(--ok-bg);
  }
  .st.warn {
    color: var(--warn);
    background: var(--warn-bg);
  }
  .st.accent {
    color: var(--accent);
    background: var(--accent-bg);
  }
  .st.port {
    font-family: var(--mono);
    color: var(--ok);
    background: var(--ok-bg);
  }
  .st.port:hover {
    text-decoration: underline;
  }
  .st.stop:hover {
    color: var(--danger);
    background: var(--danger-bg);
  }
  .st.note {
    cursor: help;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    margin-right: -6px;
  }
  .run {
    max-width: 52%;
    border-color: var(--accent-line);
    background: var(--accent-bg);
    color: var(--accent);
  }
  .run:hover {
    background: rgba(230, 178, 62, 0.18);
    border-color: var(--accent);
  }
  .run .mono {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .scripts .count {
    font-size: 11px;
    color: var(--faint);
  }
  .scripts.open {
    color: var(--text);
    background: var(--raise);
  }
  .icon-btn.live {
    color: var(--ok);
  }
  .menu-wrap {
    position: relative;
    flex: none;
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
    min-width: 250px;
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
