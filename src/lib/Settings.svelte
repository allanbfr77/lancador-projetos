<script lang="ts">
  import Icon from './Icon.svelte';
  import { app, call, hotkeyLabel } from './store.svelte';
  import { pickFolder, pickOpenJson, pickSaveJson, type Settings, type Terminal, type Shell, type Editor } from './api';

  let { onclose }: { onclose: () => void } = $props();

  const s = $derived(app.config!.settings);
  let recording = $state(false);

  async function save(patch: Partial<Settings>) {
    await call('save_settings', { settings: { ...s, ...patch } });
  }

  async function addRoot() {
    const p = await pickFolder('Pasta onde ficam seus projetos');
    if (p) await call('add_root', { path: p }, 'Pasta raiz adicionada.');
  }

  async function exportConfig() {
    const d = new Date().toISOString().slice(0, 10);
    const p = await pickSaveJson(`lancador-config-${d}.json`);
    if (p) await call('export_config', { path: p }, 'Configuração exportada.');
  }
  async function importConfig() {
    const p = await pickOpenJson();
    if (p) await call('import_config', { path: p });
  }

  function captureKey(e: KeyboardEvent) {
    e.preventDefault();
    if (e.key === 'Escape') {
      recording = false;
      return;
    }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
    const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super'].filter(Boolean);
    if (!mods.length) return;
    const key = e.code.replace(/^Key/, '').replace(/^Digit/, '');
    recording = false;
    save({ hotkey: [...mods, key].join('+') });
  }

  const terminals: Array<[Terminal, string, string]> = [
    ['wt', 'Windows Terminal', 'Abas, recomendado'],
    ['powershell', 'PowerShell', 'Windows PowerShell 5'],
    ['pwsh', 'PowerShell 7', 'pwsh'],
    ['cmd', 'Prompt de comando', 'cmd.exe'],
  ];
  const shells: Array<[Shell, string]> = [
    ['powershell', 'PowerShell'],
    ['pwsh', 'PowerShell 7'],
    ['cmd', 'CMD'],
  ];
  const editors: Array<[Editor, string]> = [
    ['cursor', 'Cursor'],
    ['code', 'VS Code'],
  ];
</script>

<svelte:window onkeydown={(e) => !recording && e.key === 'Escape' && onclose()} />

<button class="scrim" aria-label="Fechar" onclick={onclose}></button>
<aside class="panel" aria-label="Configurações">
  <header>
    <h2>Configurações</h2>
    <button class="icon-btn" title="Fechar" onclick={onclose}><Icon name="x" /></button>
  </header>

  <section>
    <h4>Pastas raiz</h4>
    <p class="hint">Os projetos dentro destas pastas aparecem sozinhos.</p>
    {#each app.config!.roots as r}
      <div class="root">
        <Icon name="folder" size={14} />
        <span class="mono" title={r}>{r}</span>
        <button class="icon-btn" title="Remover pasta raiz" onclick={() => call('remove_root', { path: r })}><Icon name="x" size={14} /></button>
      </div>
    {/each}
    <div class="line">
      <button class="btn small" onclick={addRoot}><Icon name="plus" size={14} /> Adicionar pasta raiz</button>
      <label class="depth">
        Profundidade
        <select class="field" value={app.config!.scanDepth} onchange={(e) => call('set_scan_depth', { depth: Number(e.currentTarget.value) })}>
          {#each [1, 2, 3, 4, 5, 6] as d}<option value={d}>{d}</option>{/each}
        </select>
      </label>
    </div>
  </section>

  <section>
    <h4>Terminal</h4>
    <div class="options">
      {#each terminals as [id, label, sub]}
        <button class="opt" class:on={s.terminal === id} onclick={() => save({ terminal: id })}>
          <strong>{label}</strong><span>{sub}</span>
        </button>
      {/each}
    </div>
    {#if s.terminal === 'wt'}
      <div class="line">
        <span class="muted">Shell nas abas</span>
        <div class="seg">
          {#each shells as [id, label]}
            <button class:on={s.shell === id} onclick={() => save({ shell: id })}>{label}</button>
          {/each}
        </div>
      </div>
      <label class="check">
        <input type="checkbox" checked={s.wtReuseWindow} onchange={(e) => save({ wtReuseWindow: e.currentTarget.checked })} />
        Abrir como nova aba na janela que já está aberta
      </label>
    {/if}
  </section>

  <section>
    <h4>Editor</h4>
    <div class="seg">
      {#each editors as [id, label]}
        <button class:on={s.editor === id} onclick={() => save({ editor: id })}>{label}</button>
      {/each}
    </div>
  </section>

  <section>
    <h4>Atalho da busca rápida</h4>
    <div class="line">
      {#if recording}
        <input class="field rec" readonly value="Pressione o atalho… (Esc cancela)" onkeydown={captureKey} onblur={() => (recording = false)} {@attach (el) => el.focus()} />
      {:else}
        <kbd class="big">{hotkeyLabel(s.hotkey)}</kbd>
        <button class="btn small" onclick={() => (recording = true)}>Alterar</button>
      {/if}
    </div>
  </section>

  <section>
    <h4>Sistema</h4>
    <label class="check">
      <input type="checkbox" checked={s.startWithWindows} onchange={(e) => save({ startWithWindows: e.currentTarget.checked })} />
      Iniciar com o Windows (abre direto na bandeja)
    </label>
    <label class="check">
      <input type="checkbox" checked={s.closeToTray} onchange={(e) => save({ closeToTray: e.currentTarget.checked })} />
      Fechar a janela mantém o lançador na bandeja (o atalho continua funcionando)
    </label>
  </section>

  <section>
    <h4>Arquivo de configuração</h4>
    <p class="hint mono path">{app.configPath}</p>
    <div class="line">
      <button class="btn small" onclick={() => call('open_config_folder')}><Icon name="folder" size={13} /> Abrir pasta</button>
      <button class="btn small" onclick={exportConfig}>Exportar…</button>
      <button class="btn small" onclick={importConfig}>Importar…</button>
    </div>
    <p class="hint gap">Para levar a outro PC, exporte e importe lá (ou copie o arquivo). Um config.json ao lado do programa é usado no lugar (modo portátil).</p>
  </section>
</aside>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    z-index: 20;
    cursor: default;
  }
  .panel {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(460px, 100%);
    z-index: 21;
    background: var(--panel);
    border-left: 1px solid var(--line);
    overflow-y: auto;
    padding: 0 22px 30px;
    user-select: text;
  }
  header {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 18px 0 10px;
    background: var(--panel);
    z-index: 1;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  section {
    padding: 14px 0;
    border-bottom: 1px solid var(--line-soft);
  }
  h4 {
    margin: 0 0 8px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .hint {
    margin: 0 0 10px;
    color: var(--faint);
    font-size: 12.5px;
  }
  .path {
    color: var(--muted);
    word-break: break-all;
  }
  .root {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 10px;
    margin-bottom: 6px;
    border-radius: 8px;
    background: var(--card);
    border: 1px solid var(--line-soft);
    color: var(--muted);
  }
  .root span {
    flex: 1;
    color: var(--text);
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 8px;
  }
  .depth {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    color: var(--muted);
  }
  .depth select {
    width: 64px;
    height: 28px;
  }
  .options {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .opt {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 9px 11px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--card);
    text-align: left;
  }
  .opt span {
    font-size: 11.5px;
    color: var(--faint);
  }
  .opt.on {
    border-color: var(--accent-line);
    background: var(--accent-bg);
  }
  .opt.on strong {
    color: var(--accent);
  }
  .seg {
    display: inline-flex;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg);
    border: 1px solid var(--line);
  }
  .seg button {
    padding: 4px 12px;
    border-radius: 6px;
    color: var(--muted);
  }
  .seg button.on {
    background: var(--raise);
    color: var(--accent);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
    color: var(--muted);
    cursor: pointer;
  }
  .gap {
    margin-top: 10px;
  }
  .check + .check {
    margin-top: 8px;
  }
  .check input {
    accent-color: var(--accent);
  }
  kbd.big {
    font-size: 13px;
    padding: 4px 10px;
  }
  .rec {
    max-width: 300px;
    border-color: var(--accent-line);
    color: var(--accent);
  }
</style>
