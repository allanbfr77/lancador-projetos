# Lançador de projetos

Programa para Windows 11 que lista seus projetos e abre o terminal já dentro da pasta, rodando o script certo
(`npm run dev`, `bun run dev:start`, `cargo run`…) com um clique.

Feito com Tauri 2 (Rust) + Svelte. Usa o WebView2 do Windows: executável pequeno e pouco uso de memória.

## Gerar o programa no seu PC

No PowerShell, dentro da pasta do projeto:

```powershell
npm run gerar
```

Ao terminar, ficam na raiz do projeto:
- `LancadorDeProjetos.exe`: abre direto, sem instalar;
- `Lançador de projetos_x.y.z_x64-setup.exe`: instalador (atalho no menu Iniciar).

Precisa de Node e Rust (com as "C++ build tools" do Visual Studio). A primeira vez leva alguns minutos; as
seguintes, bem menos. Se o lançador estiver aberto, feche pela bandeja (Sair) antes de gerar.

O instalador também sai pronto no GitHub Actions (artefato `instalador-windows`).

## Usar

- Na primeira vez, escolha a **pasta raiz** dos seus projetos. Tudo o que tiver `package.json`, `Cargo.toml`,
  `pyproject.toml`, `go.mod`, `deno.json`, `.csproj` ou `.git` aparece sozinho. Pastas avulsas: botão `+`.
- Cada cartão tem o script principal em destaque (dev/start) e o botão **Scripts**, que lista todos, separados
  por subpasta. Na lista, a estrela escolhe qual script vira o botão principal. O ícone `>_` abre só o terminal.
  O gerenciador (npm, bun, pnpm, yarn) é detectado pelo lockfile.
- Projeto dividido em subpastas (ex.: `Lyra\controller` e `Lyra\server`): os scripts de cada uma aparecem como
  `controller · start`, `server · start` e rodam na subpasta certa. No menu `⋯` do cartão, **Criar perfil com
  controller + server** monta um perfil que abre as duas de uma vez.
- Site estático (só `index.html`): botão **abrir index.html** no navegador.
- **Busca rápida:** `Ctrl + Alt + P` de qualquer lugar. `Enter` abre o terminal, `Tab` escolhe um script,
  `Ctrl + Enter` abre no editor, `Esc` fecha. Perfis também aparecem na busca.
- Em cada cartão: estrela (favorito), branch do git e aviso de alterações não commitadas, editor, Explorer,
  GitHub e o localhost quando está rodando. No ícone de notas: nome, grupo, notas, endereço local e
  **comandos próprios** (git pull, deploy, supabase…).
- **Perfis:** um clique em **Abrir tudo** abre vários terminais (no Windows Terminal, como abas de uma janela).
- **Rodando:** o cartão mostra "rodando" e as portas abertas; o rodapé lista tudo com **Parar tudo**.
  Parar encerra os servidores e deixa os terminais abertos.
- **Bandeja:** fechar a janela mantém o lançador na bandeja (menu com perfis e Parar tudo). Opção de iniciar
  com o Windows nas configurações.
- Pasta movida ou apagada aparece com aviso e o botão **Localizar pasta**, que mantém notas e comandos.

## Ecossistema

A aba **Ecossistema** (`Ctrl + 2`; `Ctrl + 1` volta ao Painel) mostra todos os projetos como uma rede viva: cada
projeto é um nó, as subpastas (ex.: `Lyra\controller`) são satélites e os serviços usados (Supabase, OpenAI,
Ollama, Discord…) aparecem como hexágonos.

- **De onde vêm as conexões:** dependências declaradas (package.json, Cargo.toml, pyproject, go.mod), portas
  (`localhost:3000` no código ou no .env apontando para o projeto que sobe na 3000), serviços externos, perfis,
  partes do mesmo projeto e menções no README. Valores do .env não são guardados: só endereço e porta.
- **Confiança:** linha contínua = confirmada (declarada em manifesto, criada ou validada por você); tracejada =
  provável (porta ou endereço batem); pontilhada = hipótese (porta padrão, várias candidatas, menção no README).
  Em cada conexão: **confirmar** ou **descartar**, com as evidências (arquivo e linha).
- **Direção:** a seta vai de quem usa para quem é usado. Partículas correndo = os dois lados estão rodando agora.
  Conexão vermelha = problema (ex.: o site está rodando e a API que ele chama não).
- **Selecionar um projeto** destaca as conexões diretas e indiretas e mostra quantos projetos seriam afetados se
  ele parar. Sem seleção, o painel lateral mostra pontos críticos, recursos compartilhados, dependências
  circulares, conexões aguardando validação e projetos independentes.
- Zoom com a roda do mouse, arrastar o fundo move o mapa, arrastar um nó fixa a posição (duplo clique solta),
  `F` enquadra tudo. A busca do topo encontra projetos e serviços (`Enter` foca o primeiro). Filtros por tipo,
  confiança, grupo, só o que está rodando e vizinhança de 1 ou 2 níveis.
- **Nova conexão manual** registra relacionamentos que a análise não vê (ex.: um bot que chama uma API em produção).
- A análise roda de novo sozinha a cada 90 s com a janela em uso, e na hora pelo botão de atualizar.

## Configuração

Um único arquivo JSON: `%APPDATA%\LancadorDeProjetos\config.json`. Para levar a outro PC, use Exportar/Importar nas configurações (ou copie o arquivo). Se
existir um `config.json` ao lado do executável, ele é usado no lugar (modo portátil). Se o arquivo estiver
corrompido, o app guarda uma cópia e recomeça sem travar.

## Desenvolvimento

```bash
npm install
npm run app:dev     # app com recarga automática
npm run app:build   # instalador em src-tauri/target/release/bundle/nsis
cargo test --manifest-path src-tauri/Cargo.toml
```

No Linux, para compilar: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`.
`npm run dev` sozinho abre a interface no navegador com dados de exemplo.
