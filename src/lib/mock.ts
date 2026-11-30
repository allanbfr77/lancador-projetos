// Backend falso para ver e testar a interface no navegador (não vai no app real).
import type { Analysis, Config, EcoUnit, Project, Snapshot } from './api';

const P = 'C:\\Projetos';
const proj = (name: string, folder: string, kinds: string[], pm: string | null, scripts: [string, string][], extra: Partial<Project> = {}): Project => ({
  path: `${P}\\${folder}`,
  name,
  folder,
  kinds,
  packageManager: pm,
  scripts: scripts.map(([n, c]) => ({ name: n, command: c, source: kinds[0] === 'rust' ? 'cargo' : 'npm' })),
  exists: true,
  source: 'scan',
  needsInstall: false,
  hasGit: kinds.includes('git'),
  parts: [],
  ...extra,
});

export function createMock(emit: (ev: string, p?: unknown) => void) {
  const config: Config = {
    version: 1,
    roots: [P],
    scanDepth: 3,
    manual: ['D:\\antigo\\painel'],
    hidden: [],
    projects: {
      [`${P}\\Lyra`]: { favorite: true, notes: 'Porta 5173. Lembrar de subir o .env.' },
      [`${P}\\site-invb`]: { favorite: true, group: 'Igreja', commands: [{ name: 'deploy', cmd: 'vercel --prod' }] },
      [`${P}\\bot-escala`]: { favorite: true, group: 'Igreja' },
    },
    groups: ['Igreja'],
    profiles: [
      {
        id: 'p1',
        name: 'Site completo',
        items: [
          { project: `${P}\\site-invb`, command: 'bun run dev' },
          { project: `${P}\\api-invb`, command: 'bun dev:start' },
          { project: `${P}\\bot-escala`, command: 'npm start' },
        ],
      },
    ],
    recents: [{ path: `${P}\\api-invb`, at: 1764300000 }],
    links: [{ id: 'l1', from: 'D:\\antigo\\painel', to: `${P}\\api-invb`, kind: 'api', label: 'Lia o relatório de escalas pela API' }],
    linkReviews: {},
    settings: {
      terminal: 'wt',
      shell: 'powershell',
      wtReuseWindow: true,
      editor: 'code',
      hotkey: 'Ctrl+Alt+P',
      startWithWindows: false,
      startMinimized: false,
      closeToTray: true,
    },
  };
  const projects: Project[] = [
    proj('api-invb', 'api-invb', ['node', 'git'], 'bun', [['dev:start', 'bun run dev:start'], ['build', 'bun run build'], ['test', 'bun run test']]),
    proj('bot-escala', 'bot-escala', ['node', 'git'], 'npm', [['start', 'npm start'], ['dev', 'npm run dev']], { needsInstall: true }),
    proj('Lyra', 'Lyra', ['node', 'git'], 'npm', [['dev', 'npm run dev'], ['test', 'npm test']], {
      parts: [{ name: 'controller', path: `${P}\\Lyra\\controller` }, { name: 'server', path: `${P}\\Lyra\\server` }],
      scripts: [
        { name: 'dev', command: 'npm run dev', source: 'npm' },
        { name: 'test', command: 'npm test', source: 'npm' },
        { name: 'controller · start', command: 'npm start', source: 'npm', dir: `${P}\\Lyra\\controller` },
        { name: 'server · start', command: 'npm start', source: 'npm', dir: `${P}\\Lyra\\server` },
        { name: 'server · dev', command: 'npm run dev', source: 'npm', dir: `${P}\\Lyra\\server` },
      ],
    }),
    proj('aula-ebi', 'aula-ebi', ['web', 'git'], null, [], { scripts: [{ name: 'abrir index.html', command: `${P}\\aula-ebi\\index.html`, source: 'browser' }] }),
    proj('minha-cli', 'minha-cli', ['rust', 'git'], null, [['cargo run', 'cargo run'], ['cargo build', 'cargo build --release'], ['cargo test', 'cargo test']]),
    { ...proj('painel', 'painel', [], null, []), path: 'D:\\antigo\\painel', exists: false, source: 'manual' },
    proj('site-invb', 'site-invb', ['node', 'git'], 'npm', [['dev', 'npm run dev'], ['build', 'npm run build'], ['preview', 'npm run preview'], ['lint', 'npm run lint']]),
  ];
  const ev = (file: string, line: number, text: string) => ({ file, line, text });
  const unit = (folder: string, u: Partial<EcoUnit>): EcoUnit => ({
    path: `${P}\\${folder}`,
    name: folder,
    packages: [folder],
    ports: [],
    refs: [],
    hosts: [],
    files: 40,
    truncated: false,
    ...u,
  });
  const supa = (file: string, line: number) => ({ host: 'xyzinvb.supabase.co', label: 'Supabase · xyzinvb', category: 'database', evidence: [ev(file, line, 'SUPABASE_URL → xyzinvb.supabase.co')] });
  const analysis = (): Analysis => ({
    at: Math.floor(Date.now() / 1000),
    ms: 412,
    files: 386,
    units: [
      unit('site-invb', {
        ports: [{ port: 5173, explicit: false, evidence: ev('package.json', 14, 'Vite: porta padrão 5173') }],
        refs: [{ port: 3000, evidence: ev('src/lib/api.ts', 3, "export const API = import.meta.env.VITE_API ?? 'http://localhost:3000'") }],
        hosts: [supa('.env', 1)],
      }),
      unit('api-invb', {
        ports: [{ port: 3000, explicit: true, evidence: ev('.env', 2, 'PORT=3000') }],
        refs: [{ port: 11434, evidence: ev('src/ia/resumo.ts', 8, "const OLLAMA = 'http://localhost:11434/api/generate'") }],
        hosts: [supa('.env', 1), { host: 'api.openai.com', label: 'OpenAI', category: 'ai', evidence: [ev('src/ia/openai.ts', 12, "fetch('https://api.openai.com/v1/chat/completions', …)")] }],
      }),
      unit('bot-escala', {
        refs: [{ port: 3000, evidence: ev('src/escala.js', 21, "await fetch('http://localhost:3000/escalas')") }],
        hosts: [supa('.env', 3), { host: 'discord.com', label: 'Discord', category: 'messaging', evidence: [ev('src/discord.js', 4, "const API = 'https://discord.com/api/v10'")] }],
      }),
      unit('Lyra', { packages: ['lyra'], ports: [{ port: 5173, explicit: false, evidence: ev('package.json', 9, 'Vite: porta padrão 5173') }] }),
      unit('Lyra\\controller', { name: 'Lyra / controller', parent: `${P}\\Lyra`, packages: ['lyra-controller'], refs: [{ port: 8080, evidence: ev('src/conexao.js', 5, "new WebSocket('ws://localhost:8080')") }] }),
      unit('Lyra\\server', {
        name: 'Lyra / server',
        parent: `${P}\\Lyra`,
        packages: ['lyra-server'],
        ports: [{ port: 8080, explicit: true, evidence: ev('index.js', 30, 'server.listen(8080)') }],
        refs: [{ port: 11434, evidence: ev('src/llm.js', 2, "const BASE = 'http://127.0.0.1:11434'") }],
      }),
      unit('aula-ebi', { packages: [], files: 6 }),
      unit('minha-cli', { packages: ['minha-cli'], files: 12 }),
    ],
    edges: [
      { from: `${P}\\bot-escala`, to: `${P}\\api-invb`, kind: 'dependency', confidence: 'probable', label: 'package.json declara api-invb (mesmo nome de pacote)', evidence: [ev('package.json', 12, '"api-invb": "^1.2.0",')] },
      { from: `${P}\\aula-ebi`, to: `${P}\\site-invb`, kind: 'mention', confidence: 'hypothesis', label: 'O README cita "site-invb"', evidence: [ev('README.md', 4, 'Os slides ficam publicados no site-invb.')] },
    ],
  });
  const snap = (): Snapshot => ({
    config: structuredClone(config),
    projects: structuredClone(projects),
    configPath: 'C:\\Users\\voce\\AppData\\Roaming\\LancadorDeProjetos\\config.json',
    warning: null,
    platform: 'windows',
  });
  const changed = () => setTimeout(() => emit('state-changed'), 0);
  const log: unknown[] = [];
  (window as unknown as { __mockLog: unknown[] }).__mockLog = log;

  return async (cmd: string, args: Record<string, any> = {}): Promise<unknown> => {
    log.push([cmd, args]);
    switch (cmd) {
      case 'get_state':
        return snap();
      case 'launch':
        config.recents = [{ path: args.path, at: Date.now() / 1000, command: args.command }, ...config.recents.filter((r) => r.path !== args.path)];
        changed();
        return null;
      case 'save_settings':
        config.settings = args.settings;
        changed();
        return null;
      case 'add_root':
        config.roots.push(args.path);
        changed();
        return null;
      case 'remove_root':
        config.roots = config.roots.filter((r) => r !== args.path);
        changed();
        return null;
      case 'remove_project': {
        const i = projects.findIndex((p) => p.path === args.path);
        if (i >= 0) projects.splice(i, 1);
        changed();
        return null;
      }
      case 'git_info':
        return (args.paths as string[]).map((path, i) => ({
          path,
          branch: i % 3 === 1 ? 'feature/escala' : 'main',
          changes: i % 2 ? 3 : 0,
          remoteUrl: 'git@github.com:voce/' + path.split('\\').pop() + '.git',
          webUrl: 'https://github.com/voce/' + path.split('\\').pop(),
        }));
      case 'update_meta':
        config.projects[args.path] = args.meta;
        if (args.meta.group && !config.groups.includes(args.meta.group)) config.groups.push(args.meta.group);
        changed();
        return null;
      case 'save_profile': {
        const pr = args.profile;
        if (!pr.id) pr.id = 'p' + Date.now();
        const i = config.profiles.findIndex((x) => x.id === pr.id);
        if (i >= 0) config.profiles[i] = pr;
        else config.profiles.push(pr);
        changed();
        return pr.id;
      }
      case 'running_status':
        return [
          { path: `${P}\\site-invb`, processes: [{ pid: 1, name: 'node.exe' }], shells: 1, ports: [5173] },
          { path: `${P}\\api-invb`, processes: [{ pid: 2, name: 'bun.exe' }], shells: 1, ports: [3000, 9229] },
        ];
      case 'ecosystem_analyze':
        await new Promise((r) => setTimeout(r, 250));
        return analysis();
      case 'review_link':
        config.linkReviews ??= {};
        if (args.verdict) config.linkReviews[args.id] = args.verdict;
        else delete config.linkReviews[args.id];
        changed();
        return null;
      case 'save_link': {
        const l = { ...args.link, id: args.link.id || 'l' + Date.now() };
        config.links ??= [];
        const i = config.links.findIndex((x) => x.id === l.id);
        if (i >= 0) config.links[i] = l;
        else config.links.push(l);
        changed();
        return l.id;
      }
      case 'delete_link':
        config.links = (config.links ?? []).filter((x) => x.id !== args.id);
        changed();
        return null;
      case 'clear_recents':
        config.recents = [];
        changed();
        return null;
      default:
        changed();
        return null;
    }
  };
}
