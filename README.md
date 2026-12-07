# GRD WASM Clean

Utilitário portátil para Windows (`.exe` único, sem instalador) para limpar o cache **WASM de todas as aeronaves** do **Microsoft Flight Simulator 2024 e 2020** (Store e Steam) e os **caches de GPU Shader** (NVIDIA, AMD, Intel, DirectX e Steam).

## Recursos

- **WASM de todos os aviões**: detecta automaticamente todos os pacotes WASM instalados no MSFS 2024 (`WASM\MSFS2024` e `WASM\MSFS2020`) e MSFS 2020 (`packages`) nas edições **Microsoft Store / Xbox** e **Steam** — com filtro por busca e por simulador.
- **Preservação segura**: mantém intactos arquivos críticos como `license.key` e `MCDU.DataLinkAddr.cfg` ao limpar pacotes WASM.
- **Limpeza completa de GPU Shader**: detecta e limpa caches NVIDIA (`DXCache`, `GLCache`, `PerDriverVersion`, `ComputeCache`, `LocalLow`), AMD (`DxCache`, `DX9Cache`, `DxcCache`, `OglCache`), Intel (`ShaderCache`, `DXCache`), DirectX (`D3DSCache`) e Steam Shader Cache (MSFS 2024 e MSFS 2020), tratando arquivos bloqueados pelo driver com aviso claro.
- **Proteção contra sim aberto**: detecta `FlightSimulator2024.exe` e `FlightSimulator.exe` nativamente via API Win32 (`Toolhelp32`) e impede limpeza enquanto o simulador estiver rodando.
- **Auto-atualização integrada**: ao abrir o `.exe`, verifica automaticamente a última release no GitHub; se houver versão mais nova, exibe um modal com a versão nova e o changelog completo perguntando se o usuário deseja atualizar agora. A atualização verifica SHA-256 e faz troca atômica nativa do `.exe` (sem `cmd.exe`, sem `powershell.exe`, sem scripts `.bat`).
- **Build automático no GitHub**: qualquer push de correção na branch `main` compila automaticamente no GitHub Actions (`windows-latest`), incrementa a versão, gera o changelog dos commits e publica o `GRD-WASM-Clean.exe` portátil na aba Releases.

## Desenvolvimento local

Requisitos: Node.js 22+ e Rust (toolchain `x86_64-pc-windows-msvc`).

```powershell
npm install
npm run build
cd src-tauri
cargo test
cargo build --release --features custom-protocol
```

Ou diretamente pelo Tauri CLI:

```powershell
npm run build:exe
```

O executável portátil final será gerado em `src-tauri\target\release\grd-wasm-clean.exe`.
