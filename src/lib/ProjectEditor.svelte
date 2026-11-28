<script lang="ts">
  import { untrack } from 'svelte';
  import type { CustomCommand, Project } from './api';
  import Icon from './Icon.svelte';
  import { app, metaOf, saveMeta } from './store.svelte';

  let { project, onclose }: { project: Project; onclose: () => void } = $props();

  const initial = untrack(() => metaOf(project.path));
  let name = $state(initial.name ?? '');
  let group = $state(initial.group ?? '');
  let notes = $state(initial.notes ?? '');
  let url = $state(initial.url ?? '');
  let commands = $state<CustomCommand[]>($state.snapshot(initial.commands ?? []));

  const groups = $derived(app.config?.groups ?? []);
  const suggestions = [
    ['git pull', 'git pull'],
    ['git status', 'git status'],
    ['deploy', 'vercel --prod'],
    ['supabase', 'supabase start'],
  ];

  function add(n = '', c = '') {
    commands.push({ name: n, cmd: c });
  }

  async function save() {
    await saveMeta(project.path, {
      name: name.trim() || undefined,
      group: group.trim() || undefined,
      notes: notes.trim(),
      url: url.trim() || undefined,
      commands: $state.snapshot(commands).filter((c) => c.cmd.trim()),
    });
    onclose();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
    if (e.key === 'Enter' && e.ctrlKey) save();
  }
</script>

<svelte:window onkeydown={onKey} />

<button class="scrim" aria-label="Fechar" onclick={onclose}></button>
<div class="dialog" role="dialog" aria-label="Editar projeto">
  <header>
    <div>
      <h2>{project.name}</h2>
      <div class="mono path">{project.path}</div>
    </div>
    <button class="icon-btn" title="Fechar" onclick={onclose}><Icon name="x" /></button>
  </header>

  <div class="grid2">
    <label>
      <span>Nome na lista</span>
      <input class="field" bind:value={name} placeholder={project.folder} />
    </label>
    <label>
      <span>Grupo</span>
      <input class="field" bind:value={group} list="grupos" placeholder="Sem grupo" />
      <datalist id="grupos">
        {#each groups as g}<option value={g}></option>{/each}
      </datalist>
    </label>
  </div>

  <label>
    <span>Notas</span>
    <textarea class="field" rows="3" bind:value={notes} placeholder="Porta, variáveis, lembretes…"></textarea>
  </label>

  <label>
    <span>Endereço local (opcional)</span>
    <input class="field mono" bind:value={url} placeholder="http://localhost:5173 — se vazio, usa a porta detectada" />
  </label>

  <div class="cmds">
    <div class="cmds-head">
      <span>Comandos próprios</span>
      <button class="btn small ghost" onclick={() => add()}><Icon name="plus" size={13} /> Adicionar</button>
    </div>
    {#each commands as c, i}
      <div class="cmd-row">
        <input class="field name" bind:value={c.name} placeholder="nome" />
        <input class="field mono" bind:value={c.cmd} placeholder="comando, ex.: git pull" />
        <button class="icon-btn" title="Remover" onclick={() => commands.splice(i, 1)}><Icon name="trash" size={14} /></button>
      </div>
    {:else}
      <div class="sugg">
        {#each suggestions as [n, c]}
          <button class="chip" onclick={() => add(n, c)}><Icon name="plus" size={11} />{n}</button>
        {/each}
      </div>
    {/each}
  </div>

  <footer>
    <span class="muted hint"><kbd>Ctrl</kbd>+<kbd>Enter</kbd> salva</span>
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
    width: min(580px, calc(100% - 32px));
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
    user-select: text;
  }
  header {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  .path {
    font-size: 11.5px;
    color: var(--faint);
    word-break: break-all;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  label > span,
  .cmds-head > span {
    font-size: 12px;
    color: var(--muted);
  }
  .grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .cmds {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cmds-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .cmd-row {
    display: grid;
    grid-template-columns: 130px 1fr 30px;
    gap: 6px;
    align-items: center;
  }
  .sugg {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .sugg .chip {
    cursor: pointer;
  }
  .sugg .chip:hover {
    color: var(--accent);
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 4px;
  }
  .hint {
    margin-right: auto;
    font-size: 12px;
  }
</style>
