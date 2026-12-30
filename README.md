<div align="center">

<img src="app/assets/disklens_256.png" alt="DiskLens Logo" width="112" />

# DiskLens

**Analisador de Espaço em Disco & Telemetria Visual para Windows — rápido, nativo em Rust e sem bloat.**

[![Rust](https://img.shields.io/badge/Rust-2021-0E1628?style=for-the-badge&logo=rust&logoColor=22D3EE)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/egui%20%2F%20eframe-0.32-0E1628?style=for-the-badge&colorA=0E1628&colorB=22D3EE)](https://github.com/emilk/egui)
[![Platform](https://img.shields.io/badge/Windows-x64-0E1628?style=for-the-badge&logo=windows&logoColor=22D3EE)](https://github.com/andrefixplm/DiskLens/releases/latest)
[![License](https://img.shields.io/badge/License-MIT-0E1628?style=for-the-badge&colorA=0E1628&colorB=10E5A0)](LICENSE)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-andrefixplm-0E1628?style=for-the-badge&logo=buy-me-a-coffee&logoColor=F59E0B&colorB=F59E0B)](https://buymeacoffee.com/andrefixplm)

[**Baixar Instalador (Windows)**](https://github.com/andrefixplm/DiskLens/releases/latest) · [**Versão Portátil (.zip)**](https://github.com/andrefixplm/DiskLens/releases/latest) · [**Página do Projeto**](https://andrefixplm.github.io/DiskLens/) · [**Apoiar**](https://buymeacoffee.com/andrefixplm)

</div>

---

## Visão Geral

O **DiskLens** é um analisador de disco leve escrito em **Rust** puro com interface **Orbital Telemetry** (`egui` / `eframe`), projetado para diagnosticar rapidamente o consumo de armazenamento no Windows sem depender de runtimes pesados.

<div align="center">
  <img src="docs/assets/screenshot.png" alt="Interface DiskLens — Telemetria de Armazenamento" width="880" />
</div>

---

## Principais Recursos

| Recurso | Descrição |
| :--- | :--- |
| **Contagem Completa** | Conta todos os arquivos de cada pasta, sem limite, e avisa quando o total é parcial porque alguma pasta não pôde ser lida. |
| **Medidores Orbitais de Volume** | Barra lateral retrátil com todos os discos montados, arcos radiais de capacidade (270°) e lista de análises recentes (MRU). |
| **Árvore Ordenável & Hotspots** | 7 colunas ordenáveis (`Nome`, `Tamanho`, `Alocado`, `Arquivos`, `Pastas`, `% do Pai`, `Modificado`), filtro instantâneo e destaque automático em âmbar para diretórios `>= 15%`. |
| **Cálculo Real de Clusters (4 KB)** | Compara tamanho lógico vs. espaço alocado em disco e evidencia sobras de cluster (`slack`) e caminhos acima de 260 caracteres (`MAX_PATH`). |
| **Dock Analítico Integrado** | 5 visualizações: **Visão Geral**, **Mapa de Árvore 2D (Treemap)** interativo com seleção sincronizada, **Tipos & Extensões**, **Idade dos Arquivos (1d–730d)** e **Top 50 Maiores Arquivos**. |
| **Integração com Explorer** | Duplo clique ou menu de contexto abre pastas ou seleciona arquivos no Windows Explorer; opção de menu de contexto `"Analisar com DiskLens"` direto pelo instalador. |
| **Exportação JSON** | Exporta todo o relatório estruturado para `scan_export_report.json` com um clique. |

---

## Instalação

### 1. Instalador Windows (Recomendado)
1. Baixe `DiskLens-Setup-1.1.0.exe` na página de [**Releases**](https://github.com/andrefixplm/DiskLens/releases/latest).
2. Execute o assistente (suporta instalação por usuário, sem necessidade de privilégios elevados).
3. Opcionalmente mantenha marcada a opção **"Adicionar 'Analisar com DiskLens' ao menu de contexto do Explorer"** para analisar qualquer pasta ou unidade com o botão direito.

### 2. Versão Portátil
1. Baixe `DiskLens-Portable-1.1.0-win64.zip` nas [**Releases**](https://github.com/andrefixplm/DiskLens/releases/latest).
2. Extraia e execute `disklens.exe`.

---

## Compilar a partir do Código-Fonte

Requisitos: **Rust (MSVC toolchain)** no Windows 10/11.

```powershell
git clone https://github.com/andrefixplm/DiskLens.git
cd DiskLens\app
cargo run --release
```

Para gerar o executável release, o pacote portátil `.zip` e o instalador Inno Setup (`dist/DiskLens-Setup-1.1.0.exe`):

```powershell
.\installer\build_installer.ps1
```

> **Nota:** durante o build, o script [`app/build.rs`](app/build.rs) sintetiza automaticamente o ícone multi-resolução (`16px` a `256px`) em `app/assets/disklens.ico` e o embute no executável Windows e na janela do app.

---

## Estrutura do Repositório

```text
├── app/
│   ├── Cargo.toml         # Dependências e configuração do binário `disklens`
│   ├── build.rs           # Gerador SDF do ícone multi-resolução + winresource
│   ├── MECHANICS.md       # Especificação de fórmulas e métricas de análise
│   └── src/
│       ├── main.rs        # Treemap 2D, tabelas e shell UI
│       ├── scan.rs        # Leitura de pastas multi-thread e totais
│       ├── abertura.rs    # Abertura Andreunix (animação e som)
│       └── theme.rs       # Sistema visual Orbital Telemetry e primitivas vetoriais
├── installer/
│   ├── disklens.iss       # Script do instalador Inno Setup 6
│   └── build_installer.ps1
├── docs/                  # Landing page para GitHub Pages
└── LICENSE                # Licença MIT
```

---

## Apoie o Projeto

O **DiskLens** é gratuito e código aberto. Se ele ajudou a encontrar e liberar espaço no seu computador, você pode apoiar o desenvolvimento:

- **Buy Me a Coffee:** [buymeacoffee.com/andrefixplm](https://buymeacoffee.com/andrefixplm)
- **Pix (Chave E-mail):** `andre.fixplm@gmail.com`

---

<div align="center">
  Feito em Rust com foco em velocidade, precisão de leitura e zero ruído visual.
</div>
