import { invoke, listen, type Config, type GitInfo, type Project, type ProjectMeta, type Running, type Snapshot } from './api';

export const app = $state({
  loaded: false,
  config: null as Config | null,
  projects: [] as Project[],
  configPath: '',
  warning: null as string | null,
  platform: 'windows' as 'windows' | 'other',
  git: {} as Record<string, GitInfo>,
  running: {} as Record<string, Running>,
});

export const toast = $state({ text: '', kind: 'info' as 'info' | 'error', id: 0 });

export function notify(text: string, kind: 'info' | 'error' = 'info') {
  toast.text = text;
  toast.kind = kind;
  const id = ++toast.id;
  setTimeout(() => {
    if (toast.id === id) toast.text = '';
  }, kind === 'error' ? 6000 : 3200);
}

export async function refresh() {
  const s = await invoke<Snapshot>('get_state');
  app.config = s.config;
  app.projects = s.projects;
  app.configPath = s.configPath;
  app.warning = s.warning;
  app.platform = s.platform;
  app.loaded = true;
}

let started = false;
let gitEnabled = false;
let lastPaths = '';
export async function start(opts: { git?: boolean; running?: boolean } = {}) {
  if (started) return;
  started = true;
  gitEnabled = !!opts.git;
  await listen('state-changed', async () => {
    await refresh();
    // Lista de projetos mudou (varredura, pasta nova): relê o git.
    const paths = app.projects.map((p) => p.path).join('|');
    if (gitEnabled && paths !== lastPaths) loadGit();
  });
  await refresh();
  if (opts.running) {
    loadRunning();
    window.addEventListener('focus', () => loadRunning());
    setInterval(() => document.visibilityState === 'visible' && loadRunning(), 3000);
  }
  if (opts.git) {
    loadGit();
    // Atualiza branch e alterações quando a janela volta ao foco e a cada 20 s.
    window.addEventListener('focus', () => loadGit());
    setInterval(() => document.hasFocus() && loadGit(), 20000);
  }
}

let gitBusy = false;
export async function loadGit() {
  if (gitBusy) return;
  gitBusy = true;
  try {
    lastPaths = app.projects.map((p) => p.path).join('|');
    const paths = app.projects.filter((p) => p.exists && p.hasGit).map((p) => p.path);
    if (!paths.length) return;
    const list = await invoke<GitInfo[]>('git_info', { paths });
    const next: Record<string, GitInfo> = {};
    for (const g of list) next[keyOf(g.path)] = g;
    app.git = next;
  } catch {
    /* git indisponível: só não mostra */
  } finally {
    gitBusy = false;
  }
}

let runBusy = false;
export async function loadRunning() {
  if (runBusy) return;
  runBusy = true;
  try {
    const list = await invoke<Running[]>('running_status');
    const next: Record<string, Running> = {};
    for (const r of list) next[keyOf(r.path)] = r;
    app.running = next;
  } catch {
    /* sem leitura de processos: só não mostra */
  } finally {
    runBusy = false;
  }
}

export function runningOf(path: string): Running | undefined {
  const r = app.running[keyOf(path)];
  return r && (r.processes.length || r.ports.length) ? r : undefined;
}

export function localUrl(path: string): string | undefined {
  const m = metaOf(path).url;
  if (m) return m;
  const r = runningOf(path);
  return r?.ports.length ? `http://localhost:${r.ports[0]}` : undefined;
}

/** Depois de abrir ou parar algo, confere de novo em instantes. */
export function recheckRunning() {
  setTimeout(loadRunning, 1500);
  setTimeout(loadRunning, 5000);
}

export function gitOf(path: string): GitInfo | undefined {
  return app.git[keyOf(path)];
}

export async function saveMeta(path: string, patch: Partial<ProjectMeta>) {
  const meta = { ...metaOf(path), ...patch };
  await call('update_meta', { path, meta });
}

/** Chama o backend mostrando o erro, se houver. Retorna false quando falhou. */
export async function call<T>(cmd: string, args?: Record<string, unknown>, okText?: string): Promise<T | undefined> {
  try {
    const r = await invoke<T>(cmd, args);
    if (typeof r === 'string' && r) notify(r);
    else if (okText) notify(okText);
    return r;
  } catch (e) {
    notify(String(e), 'error');
    return undefined;
  }
}

export function keyOf(path: string) {
  return path.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
}

export function metaOf(path: string): ProjectMeta {
  const c = app.config;
  if (!c) return {};
  const k = keyOf(path);
  for (const [p, m] of Object.entries(c.projects)) if (keyOf(p) === k) return m;
  return {};
}

export function launch(p: Project, command?: string, name?: string, dir?: string) {
  if (!p.exists) {
    notify(`A pasta de ${p.name} não foi encontrada.`, 'error');
    return;
  }
  recheckRunning();
  return call('launch', { path: p.path, command: command ?? null, name: name ?? null, dir: dir ?? null });
}

/** Roda um script: abre no navegador (site estático) ou no terminal. */
export function runScript(p: Project, s: { name: string; command: string; source?: string; dir?: string }) {
  if (s.source === 'browser') return call('open_file', { path: s.command });
  return launch(p, s.command, s.name, s.dir);
}

/** Projeto e subpasta para um caminho salvo em perfil (aceita subpastas como Lyra\\server). */
export function findTarget(path: string): { project: Project; label: string; part?: string } | undefined {
  const k = keyOf(path);
  for (const p of app.projects) {
    if (keyOf(p.path) === k) return { project: p, label: p.name };
    const part = p.parts?.find((x) => keyOf(x.path) === k);
    if (part) return { project: p, label: `${p.name} / ${part.name}`, part: part.path };
  }
  return undefined;
}

/** Busca aproximada: nome primeiro, depois pasta e caminho. */
export function search(list: Project[], q: string): Project[] {
  const query = q.trim().toLowerCase();
  if (!query) return list;
  const scored: Array<[number, Project]> = [];
  for (const p of list) {
    const s = score(p, query);
    if (s > 0) scored.push([s, p]);
  }
  scored.sort((a, b) => b[0] - a[0] || a[1].name.localeCompare(b[1].name));
  return scored.map((x) => x[1]);
}

function score(p: Project, q: string): number {
  const name = p.name.toLowerCase();
  const folder = p.folder.toLowerCase();
  if (name === q || folder === q) return 100;
  if (name.startsWith(q) || folder.startsWith(q)) return 80;
  const words = name.split(/[\s\-_.@/]+/);
  if (words.some((w) => w.startsWith(q))) return 70;
  if (name.includes(q) || folder.includes(q)) return 60;
  const g = metaOf(p.path).group?.toLowerCase();
  if (g && g.includes(q)) return 40;
  if (p.path.toLowerCase().includes(q)) return 30;
  if (subseq(name, q) || subseq(folder, q)) return 20;
  return 0;
}

function subseq(s: string, q: string) {
  let i = 0;
  for (const ch of s) if (ch === q[i]) i++;
  return i === q.length;
}

export function hotkeyLabel(h: string | undefined) {
  return (h || '').replace(/Space/i, 'Espaço').split('+').join(' + ');
}
