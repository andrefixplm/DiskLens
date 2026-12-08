# Product

<!-- impeccable:product-schema 1 -->

## Platform

windows (native desktop — Rust 2021 + egui 0.32.3 / eframe 0.32.3, copy in Brazilian Portuguese)

## Users

Windows power users, developers, and engineers performing rapid local disk and directory storage triage.

## Product Purpose

**DiskLens** is a fast, lightweight native disk-space analyzer that turns directory scans into immediate clarity: hierarchical folder size breakdowns, 4 KB cluster allocation vs. logical size analysis, interactive 2D treemap visualization, file-type distribution, file-age buckets (1 day to >2 years), and Top 50 largest files — with one-click Windows Explorer integration and JSON report export.

## Positioning

A zero-bloat, single-executable Rust desktop utility combining multi-threaded folder scanning and exact cluster-allocation math with an integrated visual analytics dock.

## Operating Context

- Runs natively on Windows desktops (`explorer.exe` folder open & file selection, native `rfd` folder picker, mounted volume inspection via `sysinfo`).
- Used for frequent, ad-hoc cleanup and storage diagnostics where immediate scannability, responsive controls, and accurate numbers matter most.

## Capabilities and Constraints

- **Functional mechanics preserved (`app/MECHANICS.md`):**
  - 4 KB default cluster allocation rounding (`DEFAULT_CLUSTER_SIZE = 4096`), 2-thread directory scan (`MAXIMUM_THREADS = 2`), `MAX_PATH` (`>= 260` chars) long-path tracking, MRU history up to 16 entries (`MRU_MAXIMUM = 16`).
  - 15% parent-size hotspot threshold (`BOLD_FACTOR = 15.0`) for emphasis in the directory tree.
  - 7-column sortable directory tree (`Nome`, `Tamanho`, `Alocado`, `Arquivos`, `Pastas`, `% do Pai`, `Modificado`), instant name filter, Expand/Collapse controls, double-click & context-menu Explorer actions.
  - 5-tab analytics dock: Overview, Expanded 2D Treemap, File Type Distribution, File Age Buckets (1d, 7d, 30d, 182d, 365d, 730d, >730d), and Top 50 Largest Files.
  - Unit selector (`Auto`, `GB`, `MB`, `KB`, `Bytes`), `scan_export_report.json` export, and `--screenshot <path>` headless capture mode.
- **Retired visual legacy:** Delphi-era yellow/gold indicator bars, magenta chart dot, and raw telemetry dump in the status bar are replaced per explicit user approval.

## Product Principles

1. **Scanability before ornament:** Volumes, KPIs, tree rows, and charts read cleanly at a glance with tabular numeric alignment.
2. **Semantic color encoding:** Electric Cyan anchors navigation and allocation metrics; Solar Amber signals >=15% storage hotspots and high volume usage; Bio Emerald indicates healthy/logical efficiency; Signal Coral flags critical capacity or `>260` path alerts.
3. **Zero idle overhead:** Visuals and fonts initialize once at startup; repainting occurs only on user interaction or active background scans.
4. **Complete interactive states:** Hover, active, selected, disabled, empty, and scanning states share one coherent visual grammar.
