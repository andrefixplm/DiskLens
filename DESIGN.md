# Design System — Orbital Telemetry (`DiskLens`)

## Visual World & Aesthetic Thesis

**Orbital Telemetry** is a high-precision dark aerospace telemetry environment built on deep sapphire-obsidian surfaces (`#060A13`–`#0E1628`) rather than generic pure-black or light spreadsheet chrome. Every panel sits flush inside a single-layer `1px` specular grid (`#1B2A47` / `#2A4068`), reserving luminous color exclusively for active navigation, capacity thresholds, and proportional storage hotspots.

---

## Color Tokens (`app/src/theme.rs`)

### Surfaces
| Token | Hex | RGB | Role |
| :--- | :--- | :--- | :--- |
| `BG_VOID` | `#060A13` | `6, 10, 19` | Primary workspace canvas, treemap bed, path input well |
| `BG_RAIL` | `#090F1D` | `9, 15, 29` | Left orbital sidebar, bottom status bar, table header, chart inset cards |
| `BG_SURFACE` | `#0E1628` | `14, 22, 40` | Command bar, telemetry strip, tree table card, analytics dock |
| `BG_ELEVATED` | `#142038` | `20, 32, 56` | Interactive controls, hover fills, recessed bar tracks, volume gauge track |
| `BG_ROW_ALT` | `#0B1222` | `11, 18, 34` | Alternating zebra tint for directory tree & top-50 file rows |
| `BG_SELECTED` | `#22D3EE @ 12%` | `rgba(34, 211, 238, 30)` | Selected directory row and active MRU entry wash |

### Borders (Single Elevation Rule)
| Token | Value | Role |
| :--- | :--- | :--- |
| `BORDER_SUBTLE` | `#1B2A47` (`1px`) | Structural panel borders, column dividers, hierarchy guide lines |
| `BORDER_STRONG` | `#2A4068` (`1px`) | Secondary interactive buttons and window frame |
| `BORDER_SPECULAR` | `rgba(56, 189, 248, 95)` (`1px`) | Active volume card rim, hovered control rim, sidebar toggle active rim |

### Typography Inks
| Token | Hex | RGB | Role |
| :--- | :--- | :--- | :--- |
| `INK_PRIMARY` | `#EEF4FF` | `238, 244, 255` | Primary headings, active tabs, hotspot folder names |
| `INK_SECONDARY` | `#98ADCE` | `152, 173, 206` | Subtitles, standard rows, chart category labels |
| `INK_MUTED` | `#768BAE` | `118, 139, 174` | Inactive tabs, timestamps, secondary metadata |
| `INK_ON_CYAN` | `#05101C` | `5, 16, 28` | High-contrast ink on primary Cyan CTA buttons |

### Semantic Accents & Capacity Scale
| Token | Hex | Meaning |
| :--- | :--- | :--- |
| `CYAN` / `CYAN_BRIGHT` | `#22D3EE` / `#67E8F9` | Primary CTA, active selection, allocated size values, normal volume fill (`< 70%`) |
| `AMBER` | `#F59E0B` | `>= 15%` storage hotspot emphasis (`BOLD_FACTOR`), elevated volume fill (`70%–88%`), largest subdirectory |
| `EMERALD` | `#10E5A0` | Healthy idle status indicator, logical file size |
| `CORAL` | `#FB7185` | Critical volume capacity (`>= 88%`), `> 260` char path alerts |

---

## Typography System

Loaded once at startup via `theme::install_fonts`:
- **Proportional UI (`font_ui`):** `Segoe UI` (`C:\Windows\Fonts\segoeui.ttf`) with egui default fallback — labels, descriptions, inactive tabs, buttons.
- **Semibold Emphasis (`font_semibold`):** `Segoe UI Semibold` (`C:\Windows\Fonts\seguisb.ttf`) registered under `FontFamily::Name("semibold")` — brand title, section headers, column headers, active tabs, hotspot folders (`>= 15%`).
- **Tabular Monospace (`font_mono`):** `Consolas` (`C:\Windows\Fonts\consola.ttf`) — byte/GB/MB values, cluster counts, percentages, timestamps, file paths, gauge readouts.

---

## Elevation, Borders & Craft Rules

- **Single elevation declaration:** Every surface uses a `1px` border (`BORDER_SUBTLE` / `BORDER_SPECULAR`) with `Shadow::NONE` on popups and windows — no ghost shadows.
- **No decorative left stripes:** Replaced individual 4px left-bordered KPI cards with one unified `BG_SURFACE` 4-column telemetry strip separated by `1px` internal hairlines.
- **No eyebrow/kicker labels:** Removed redundant all-caps dock prefix labels; tabs and metric labels speak directly.
- **Vector-only iconography:** Chevrons (`paint_chevron`), sort triangles (`paint_sort_triangle`), folder silhouettes (`paint_folder_icon`), clear `×` (`paint_clear_x`), sidebar toggle (`paint_sidebar_toggle_icon`), and orbital gauges (`paint_orbital_gauge`) are drawn with anti-aliased `egui::Painter` geometry (zero Unicode glyph fallback boxes).

---

## Layout Anatomy

1. **Left Orbital Sidebar (`228px`, collapsible, auto-hides `< 700px` width):** Brand emblem, scrollable list of all mounted volumes with 270° radial arc capacity gauges, up to 5 recent paths (MRU), unit selector (`Auto/GB/MB/KB/Bytes`), and `Exportar JSON`.
2. **Top Command Bar:** Sidebar toggle, primary `Procurar Pasta…` CTA (`CYAN`), dynamically sized monospace path input, `Analisar`, `Expandir`/`Recolher`, and right-aligned folder filter with inline clear button.
3. **Central Workspace:**
   - *Empty / Scanning State:* Concentric orbital telemetry emblem (rotates only while scanning) with concise prompt and primary action CTA.
   - *Loaded State:* Unified 4-metric Telemetry Strip + full-height 7-column Directory Tree Table featuring `1px` depth guide lines, bioluminescent proportion bars (`CYAN` / `AMBER` bottom-lit edge), right-aligned tabular columns, and Explorer integration.
4. **Resizable Bottom Analytics Dock:** Segmented underline tabs (`Visão Geral`, `Mapa de Árvore 2D`, `Tipos & Extensões`, `Idade dos Arquivos`, `Top 50 Maiores`). Treemap cells support single-click cross-selection with the directory tree and double-click Explorer launch.
5. **Bottom Status Bar (`28px`):** Animated scan progress & item counter while scanning, or Emerald status indicator + Explorer hint when idle.
