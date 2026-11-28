# Lançador de projetos

Programa para Windows 11 que lista seus projetos e abre o terminal já dentro da pasta, rodando o script certo
(`npm run dev`, `bun run dev:start`, `cargo run`…) com um clique.

Feito com Tauri 2 (Rust) + Svelte. Usa o WebView2 do Windows: executável pequeno e pouco uso de memória.

## Instalar

Baixe o instalador `Lançador de projetos_x.y.z_x64-setup.exe` gerado pelo GitHub Actions
(aba Actions → "Lançador de projetos (Windows)" → artefato `instalador-windows`) e execute. Não precisa de
administrador.

## Usar

- Na primeira vez, escolha a **pasta raiz** dos seus projetos. Tudo o que tiver `package.json`, `Cargo.toml`,
  `pyproject.toml`, `go.mod`, `deno.json`, `.csproj` ou `.git` aparece sozinho. Dá para adicionar pastas avulsas no `+`.
- Clique num script para abrir o terminal na pasta já rodando o comando. **Terminal** abre só o terminal.
- **Busca rápida:** `Ctrl + Alt + Espaço` de qualquer lugar. Digite, `Enter` abre o terminal, `Tab` escolhe um
  script, `Ctrl + Enter` abre no editor, `Esc` fecha.
- Configurações (engrenagem): terminal (Windows Terminal, PowerShell, PowerShell 7 ou CMD), editor (Cursor ou
  VS Code), atalho, pastas raiz e profundidade da varredura.

## Configuração

Um único arquivo JSON: `%APPDATA%\LancadorDeProjetos\config.json`. Para levar a outro PC, copie o arquivo. Se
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
