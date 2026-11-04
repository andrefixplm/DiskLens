# TreeSizeFree Mechanics & Constants Sheet

Target Binary: `C:\PORTABLES\TreeSizeFreePortable\App\TreeSizeFree\TreeSizeFree.exe`
SHA-256: `d72bfe9b69b656df864a9c7ca14abc8be38d4b273e5a09e5bc042eee587ecf31`
Architecture: 64-bit Windows PE (Embarcadero Delphi 11/12 VCL, ImageBase `0x00400000`)

---

## 1. Disk Space, Cluster Allocation & Scan Mechanics

| Name | Group | Value | Unit | Source | Description |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `default_cluster_size` | `scanner` | `4096` | `bytes` | `function 0xc2a6b0` | Default volume cluster size (`0x1000` bytes) initialized in `TVolumeInformation.Create` (`0xc2a6b0`) and `TVolumeInformationBase.Create` (`0xc2c220`). |
| `volume_cache_ttl_ms` | `scanner` | `2000` | `ms` | `function 0xc2a6b0` | Volume metadata cache refresh interval (`2000` ms, initialized in `0xc2a6b0`). |
| `maximum_threads` | `scanner` | `2` | `threads` | `function 0x26d55e0` | Default maximum worker threads (`2` on multi-core systems via `0xc1dc90`; `3` when CPU core count `< 2`). |
| `thread_priority` | `scanner` | `2` | `level` | `function 0x26d55e0` | Default scan thread priority (`2` = Normal priority, offset `+0x5c8` in `TGlobalOptions.InitializeDefaults`). |
| `max_path_threshold` | `scanner` | `260` | `chars` | `function 0x26d55e0` | Classic Windows `MAX_PATH` length threshold (`0x104` chars, set at offset `+0x5f4` in `0x26d55e0` and checked in `0xc2aa90`). |
| `mru_maximum` | `scanner` | `16` | `entries` | `function 0x26d55e0` | Maximum recent scan paths retained in MRU list (`0x10`, set via `0x1170950` called from `0x26d55e0`). |
| `scale_base_units` | `scanner` | `1000000` | `units` | `function 0x26d55e0` | Base unit scaling constant (`1000000` passed to `0x40a2d0` in `0x26d55e0`). |
| `scan_batch_limit` | `scanner` | `10000` | `items` | `function 0x25bca90` | Default batch item limit per scan pass (`10000` at offset `+0x2d4` in `TBaseOptions.InitializeDefaults`). |
| `update_interval_ms` | `scanner` | `30000` | `ms` | `function 0x25bca90` | Background status/update interval (`30000` ms at offset `+0x550` in `0x25bca90`). |
| `ssh_timeout_ms` | `scanner` | `60000` | `ms` | `function 0x25bca90` | Default connection timeout in milliseconds (`60000` at offset `+0x350` in `TBaseOptions.InitializeDefaults`). |

### Allocated Space Formula (`function 0xc2b1e0` & `function 0xc2a6b0`)
- For an uncompressed file with `logical_size > 0`:
  $$\text{allocated\_size} = \left\lfloor \frac{\text{logical\_size} + \text{cluster\_size} - 1}{\text{cluster\_size}} \right\rfloor \times \text{cluster\_size}$$
- For a `0`-byte file (`logical_size == 0`):
  $$\text{allocated\_size} = 0$$
- When NTFS compression or sparse file attributes (`FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_SPARSE_FILE`) are present, `GetCompressedFileSizeW` (`0xc2b1e0`) is queried and rounded to `cluster_size` (`4096`).

---

## 2. Directory Tree Formatting & Visual Metrics

| Name | Group | Value | Unit | Source | Description |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `size_unit` | `formatting` | `5` | `mode` | `function 0x25bca90` | Default size unit mode (`5` = Auto/Dynamic unit scaling KB/MB/GB/TB; `0`=Bytes, `1`=KB, `2`=MB, `3`=GB, `4`=TB). |
| `decimals` | `formatting` | `1` | `digits` | `function 0x25bca90` | Default number of decimal places displayed for formatted sizes (`1`, e.g., `14.2 MB`, offset `+0x40c`). |
| `bold_factor` | `tree` | `15` | `percent` | `function 0x25bca90` | Percentage of parent/root directory size (`0xf` = `15%`) at or above which tree items are highlighted in bold (`offset +0x278`). |
| `line_height` | `tree` | `27` | `px` | `function 0x26d55e0` | Directory tree row height in pixels (`0x1b` = `27` px), set via `SetLineHeight` (`0x25c1a00`) called from `TGlobalOptions.InitializeDefaults` (`0x26d55e0`). |
| `base_line_height` | `tree` | `22` | `px` | `function 0x25bca90` | Base fallback row height (`0x16` = `22` px) set in `TBaseOptions.InitializeDefaults` (`0x25bca90`). |
| `indicator_bar_color_1` | `tree` | `13432063` | `bgr_u32` | `function 0x25bca90` | Gradient end color for size indicator bars (`0x00CCF4FF` BGR = RGB `255, 244, 204` / `#FFF4CC`). |
| `indicator_bar_color_2` | `tree` | `52479` | `bgr_u32` | `function 0x25bca90` | Gradient start color for size indicator bars (`0x0000CCFF` BGR = RGB `255, 204, 0` / `#FFCC00`). |
| `indicator_color_high_1` | `tree` | `16719904` | `bgr_u32` | `function 0x25bdd20` | High-contrast indicator color 1 (`0x00FF2020` BGR = `16719904` at offset `+0x280` in `0x25bdd20`). |
| `indicator_color_high_2` | `tree` | `10485760` | `bgr_u32` | `function 0x25bdd20` | High-contrast indicator color 2 (`0x00A00000` BGR = `10485760` at offset `+0x284` in `0x25bdd20`). |
| `export_font_size` | `formatting` | `32` | `pt` | `function 0x25bca90` | Default header font size for exported reports (`0x20` = `32`, offset `+0x29c`). |
| `sort_column_id` | `tree` | `3` | `column_id` | `function 0x24da900` | Default sort column ID (`3` = Allocated space, descending `SortDirection = 1`). |

---

## 3. Treemap, Chart & File Age Bucket Constants

| Name | Group | Value | Unit | Source | Description |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `treemap_2d_min_size` | `treemap` | `20` | `px` | `function 0x25bca90` | Minimum 2D cell dimension in pixels (`0x14` = `20` px, offset `+0x3f0`) before grouping smaller items. |
| `treemap_cell_padding` | `treemap` | `3` | `px` | `function 0x25bca90` | Inner padding in pixels inside each treemap container cell (`3` px, offset `+0x3f8`). |
| `treemap_border_width` | `treemap` | `1` | `px` | `function 0x25bca90` | Border stroke width in pixels around treemap cells (`1` px, offset `+0x3fc`). |
| `chart_free_space_color` | `charts` | `12583104` | `bgr_u32` | `function 0x25bca90` | Color value for free disk space slice (`0x00C000C0` BGR, offset `+0x404`). |
| `age_interval_days_1` | `age_buckets` | `1` | `days` | `function 0x188d410` | First file age bucket threshold (`1` day, initialized in `0x188d410`). |
| `age_interval_days_2` | `age_buckets` | `7` | `days` | `function 0x188d410` | Second file age bucket threshold (`7` days / 1 week, initialized in `0x188d410`). |
| `age_interval_days_3` | `age_buckets` | `30` | `days` | `function 0x188d410` | Third file age bucket threshold (`0x1e` = `30` days / 1 month, initialized in `0x188d410`). |
| `age_interval_days_4` | `age_buckets` | `182` | `days` | `function 0x188d410` | Fourth file age bucket threshold (`0xb6` = `182` days / 6 months, initialized in `0x188d410`). |
| `age_interval_days_5` | `age_buckets` | `365` | `days` | `function 0x188d410` | Fifth file age bucket threshold (`0x16d` = `365` days / 1 year, initialized in `0x188d410`). |
| `age_interval_days_6` | `age_buckets` | `730` | `days` | `function 0x188d410` | Sixth file age bucket threshold (`0x2da` = `730` days / 2 years, initialized in `0x188d410`). |

---

## 4. Column Layout Metrics (`TColumns` `0x24da900` & `0x25bca90`)

| Name | Group | Value | Unit | Source | Description |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `col_name_width` | `columns` | `335` | `px` | `function 0x24da900` | Default width of column 0 (`Name`, `335` px). |
| `col_size_width` | `columns` | `100` | `px` | `function 0x24da900` | Default width of column 2 (`Size`, `100` px). |
| `col_allocated_width` | `columns` | `100` | `px` | `function 0x24da900` | Default width of column 3 (`Allocated`, `100` px). |
| `col_files_width` | `columns` | `80` | `px` | `function 0x24da900` | Default width of column 7 (`Files`, `80` px). |
| `col_folders_width` | `columns` | `80` | `px` | `function 0x24da900` | Default width of column 8 (`Folders`, `80` px). |
| `col_percent_parent_width` | `columns` | `85` | `px` | `function 0x24da900` | Default width of column 4 (`% of Parent`, `85` px). |
| `col_last_modified_width` | `columns` | `100` | `px` | `function 0x24da900` | Default width of column 9 (`Last Modified`, `100` px). |
