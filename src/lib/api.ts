import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';

export type Terminal = 'wt' | 'powershell' | 'pwsh' | 'cmd';
export type Shell = 'powershell' | 'pwsh' | 'cmd';
export type Editor = 'cursor' | 'code';

export interface Script {
  name: string;
  command: string;
  source: string;
  /** Subpasta onde roda (projeto com partes). */
  dir?: string;
}

export interface Part {
  name: string;
  path: string;
}

export interface Project {
  path: string;
  name: string;
  folder: string;
  kinds: string[];
  packageManager: string | null;
  scripts: Script[];
  exists: boolean;
  source: 'scan' | 'manual' | 'meta';
  needsInstall: boolean;
  hasGit: boolean;
  parts: Part[];
}

export interface CustomCommand {
  name: string;
  cmd: string;
}

export interface ProjectMeta {
  name?: string;
  favorite?: boolean;
  group?: string;
  notes?: string;
  commands?: CustomCommand[];
  url?: string;
  main?: string;
}

export interface ProfileItem {
  project: string;
  command: string;
  title?: string;
}

export interface Profile {
  id: string;
  name: string;
  items: ProfileItem[];
}

export interface Recent {
  path: string;
  at: number;
  command?: string;
  dir?: string;
}

export interface Settings {
  terminal: Terminal;
  shell: Shell;
  wtReuseWindow: boolean;
  editor: Editor;
  hotkey: string;
  startWithWindows: boolean;
  startMinimized: boolean;
  closeToTray: boolean;
}

/** Conexão criada à mão no Ecossistema (`from` usa/chama `to`). */
export interface Link {
  id: string;
  from: string;
  to: string;
  kind: string;
  label?: string;
  note?: string;
}

export interface Evidence {
  file: string;
  line: number;
  text: string;
}

export interface EcoUnit {
  path: string;
  parent?: string;
  name: string;
  packages: string[];
  ports: { port: number; explicit: boolean; evidence: Evidence }[];
  refs: { port: number; evidence: Evidence }[];
  hosts: { host: string; label: string; category: string; evidence: Evidence[] }[];
  files: number;
  truncated: boolean;
}

export interface StaticEdge {
  from: string;
  to: string;
  kind: 'dependency' | 'mention';
  confidence: 'confirmed' | 'probable' | 'hypothesis';
  label: string;
  evidence: Evidence[];
}

export interface Analysis {
  units: EcoUnit[];
  edges: StaticEdge[];
  at: number;
  ms: number;
  files: number;
}

export interface Config {
  version: number;
  roots: string[];
  scanDepth: number;
  manual: string[];
  hidden: string[];
  projects: Record<string, ProjectMeta>;
  groups: string[];
  profiles: Profile[];
  recents: Recent[];
  settings: Settings;
  links?: Link[];
  linkReviews?: Record<string, 'confirmed' | 'rejected'>;
}

export interface GitInfo {
  path: string;
  branch: string | null;
  changes: number | null;
  remoteUrl: string | null;
  webUrl: string | null;
}

export interface Running {
  path: string;
  processes: { pid: number; name: string }[];
  shells: number;
  ports: number[];
}

export interface Snapshot {
  config: Config;
  projects: Project[];
  configPath: string;
  warning: string | null;
  platform: 'windows' | 'other';
}

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

type Handler = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
let mock: Handler | null = null;
let mockListeners: Record<string, Array<(p: unknown) => void>> = {};

/** Fora do Tauri (navegador comum, testes da interface) usa dados de exemplo. */
export async function ensureBackend() {
  if (inTauri || mock) return;
  const m = await import('./mock');
  mock = m.createMock((ev, p) => (mockListeners[ev] || []).forEach((f) => f(p)));
}

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return tauriInvoke<T>(cmd, args);
  await ensureBackend();
  return (await mock!(cmd, args)) as T;
}

export async function listen(event: string, fn: (payload: unknown) => void): Promise<() => void> {
  if (inTauri) return tauriListen(event, (e) => fn(e.payload));
  (mockListeners[event] ||= []).push(fn);
  return () => {
    mockListeners[event] = (mockListeners[event] || []).filter((f) => f !== fn);
  };
}

export async function pickFolder(title: string): Promise<string | null> {
  if (!inTauri) return window.prompt(title) || null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const r = await open({ directory: true, multiple: false, title });
  return typeof r === 'string' ? r : null;
}

const jsonFilter = [{ name: 'Configuração (JSON)', extensions: ['json'] }];

export async function pickSaveJson(defaultPath: string): Promise<string | null> {
  if (!inTauri) return window.prompt('Salvar em', defaultPath) || null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  return (await save({ defaultPath, filters: jsonFilter })) ?? null;
}

export async function pickOpenJson(): Promise<string | null> {
  if (!inTauri) return window.prompt('Arquivo') || null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const r = await open({ multiple: false, directory: false, filters: jsonFilter });
  return typeof r === 'string' ? r : null;
}

export async function openUrl(url: string) {
  if (!inTauri) {
    window.open(url, '_blank');
    return;
  }
  const { openUrl } = await import('@tauri-apps/plugin-opener');
  await openUrl(url);
}

export async function windowLabel(): Promise<string> {
  if (!inTauri) return new URLSearchParams(location.search).get('view') === 'quick' ? 'quick' : 'main';
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  return getCurrentWindow().label;
}
