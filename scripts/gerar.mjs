// Gera o programa no próprio PC e coloca o .exe na raiz do projeto.
// Uso: npm run gerar
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, readdirSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { homedir } from 'node:os';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const win = process.platform === 'win32';

function sh(cmd, args) {
  return spawnSync(cmd, args, { cwd: root, stdio: 'inherit', shell: win });
}

// Rust instalado mas fora do PATH desta janela (comum logo depois de instalar): usa a pasta padrão.
const cargoBin = join(homedir(), '.cargo', 'bin');
if (existsSync(join(cargoBin, win ? 'cargo.exe' : 'cargo'))) {
  process.env.PATH = `${cargoBin}${win ? ';' : ':'}${process.env.PATH}`;
}
if (spawnSync('cargo', ['--version'], { stdio: 'ignore', shell: win }).status !== 0) {
  console.error(`
Rust não encontrado. Para instalar no Windows (PowerShell):

  winget install Rustlang.Rustup
  winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

Depois feche e abra o PowerShell e rode "npm run gerar" de novo.`);
  process.exit(1);
}
if (!existsSync(join(root, 'node_modules'))) {
  if (sh('npm', ['install']).status !== 0) process.exit(1);
}

console.log('\nCompilando (a primeira vez leva alguns minutos)...\n');
if (sh('npx', ['tauri', 'build']).status !== 0) process.exit(1);

const release = join(root, 'src-tauri', 'target', 'release');
const exe = join(release, win ? 'lancador-projetos.exe' : 'lancador-projetos');
const dest = join(root, win ? 'LancadorDeProjetos.exe' : 'LancadorDeProjetos');
try {
  copyFileSync(exe, dest);
} catch (e) {
  console.error(`\nNão consegui copiar para ${dest}: ${e.message}`);
  console.error('Se o lançador estiver aberto, feche pela bandeja (Sair) e rode "npm run gerar" de novo.');
  process.exit(1);
}

// Instalador também na raiz (substitui o anterior).
const nsis = join(release, 'bundle', 'nsis');
let setup = '';
if (existsSync(nsis)) {
  for (const f of readdirSync(root)) if (f.endsWith('-setup.exe')) rmSync(join(root, f));
  const found = readdirSync(nsis).find((f) => f.endsWith('-setup.exe'));
  if (found) {
    copyFileSync(join(nsis, found), join(root, found));
    setup = found;
  }
}

console.log(`\nPronto:\n  ${dest}   (abre direto, sem instalar)`);
if (setup) console.log(`  ${join(root, setup)}   (instalador, cria atalho no menu Iniciar)`);
