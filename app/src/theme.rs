use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use std::f32::consts::PI;
use std::sync::Arc;

/// Orbital Telemetry color tokens for DiskLens.
pub mod colors {
    use eframe::egui::Color32;

    // Deep sapphire-obsidian surfaces
    pub const BG_VOID: Color32 = Color32::from_rgb(6, 10, 19); // #060A13
    pub const BG_RAIL: Color32 = Color32::from_rgb(9, 15, 29); // #090F1D
    pub const BG_SURFACE: Color32 = Color32::from_rgb(14, 22, 40); // #0E1628
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(20, 32, 56); // #142038
    pub const BG_ROW_ALT: Color32 = Color32::from_rgb(11, 18, 34); // #0B1222
    pub const BG_SELECTED: Color32 = Color32::from_rgba_premultiplied(4, 25, 28, 30);

    // 1px structural & specular hairlines
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(27, 42, 71); // #1B2A47
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(42, 64, 104); // #2A4068
    pub const BORDER_SPECULAR: Color32 = Color32::from_rgba_premultiplied(21, 70, 92, 95);

    // High-contrast ink hierarchy
    pub const INK_PRIMARY: Color32 = Color32::from_rgb(238, 244, 255); // #EEF4FF
    pub const INK_SECONDARY: Color32 = Color32::from_rgb(152, 173, 206); // #98ADCE
    pub const INK_MUTED: Color32 = Color32::from_rgb(118, 139, 174); // #768BAE
    pub const INK_ON_CYAN: Color32 = Color32::from_rgb(5, 16, 28); // #05101C

    // Semantic telemetry accents
    pub const CYAN: Color32 = Color32::from_rgb(34, 211, 238); // #22D3EE
    pub const CYAN_DIM: Color32 = Color32::from_rgba_premultiplied(5, 30, 34, 36);
    pub const CYAN_BRIGHT: Color32 = Color32::from_rgb(103, 232, 249); // #67E8F9

    pub const AMBER: Color32 = Color32::from_rgb(245, 158, 11); // #F59E0B
    pub const AMBER_DIM: Color32 = Color32::from_rgba_premultiplied(35, 22, 2, 36);

    pub const EMERALD: Color32 = Color32::from_rgb(16, 229, 160); // #10E5A0
    pub const CORAL: Color32 = Color32::from_rgb(251, 113, 133); // #FB7185
    #[allow(dead_code)]
    pub const CORAL_DIM: Color32 = Color32::from_rgba_premultiplied(35, 16, 19, 36);

    /// 13 luminous dark-calibrated categorical colors for treemap, extensions, and age histograms.
    pub const SPECTRAL_PALETTE: [Color32; 13] = [
        Color32::from_rgb(34, 211, 238),  // Cyan
        Color32::from_rgb(16, 229, 160),  // Bio Emerald
        Color32::from_rgb(245, 158, 11),  // Solar Amber
        Color32::from_rgb(99, 102, 241),  // Indigo
        Color32::from_rgb(168, 85, 247),  // Violet
        Color32::from_rgb(251, 113, 133), // Signal Coral
        Color32::from_rgb(56, 189, 248),  // Sky
        Color32::from_rgb(45, 212, 191),  // Teal
        Color32::from_rgb(251, 191, 36),  // Gold
        Color32::from_rgb(232, 121, 249), // Orchid
        Color32::from_rgb(59, 130, 246),  // Cobalt
        Color32::from_rgb(132, 204, 22),  // Lime
        Color32::from_rgb(100, 116, 139), // Slate
    ];
}

/// Space Grotesk Bold, só para a abertura Andreunix. O app continua em Segoe UI e Consolas.
pub const FONTE_ABERTURA: &str = "andreunix-abertura";

/// Loads crisp Windows system TTF faces (Segoe UI, Segoe UI Semibold, Consolas) with safe fallback.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        FONTE_ABERTURA.to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/abertura/SpaceGrotesk-Bold.ttf"
        ))),
    );
    fonts.families.insert(
        FontFamily::Name(FONTE_ABERTURA.into()),
        vec![FONTE_ABERTURA.to_owned()],
    );
    let mut has_segoe = false;
    let mut has_semibold = false;

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe_ui".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_owned());
        has_segoe = true;
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert(
            "segoe_semibold".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        has_semibold = true;
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consolas".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_owned());
    }

    // Always register the named "semibold" family so font_semibold() never panics on fallback.
    let mut semibold_chain: Vec<String> = Vec::new();
    if has_semibold {
        semibold_chain.push("segoe_semibold".to_owned());
    }
    if has_segoe {
        semibold_chain.push("segoe_ui".to_owned());
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for name in prop {
            if !semibold_chain.contains(name) {
                semibold_chain.push(name.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semibold_chain);

    ctx.set_fonts(fonts);
}

pub fn font_ui(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Applies the Orbital Telemetry dark theme once at startup.
pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = colors::BG_VOID;
    visuals.window_fill = colors::BG_SURFACE;
    visuals.window_stroke = Stroke::new(1.0_f32, colors::BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.faint_bg_color = colors::BG_ROW_ALT;
    visuals.extreme_bg_color = colors::BG_VOID;
    visuals.override_text_color = Some(colors::INK_PRIMARY);

    visuals.selection.bg_fill = colors::CYAN_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors::CYAN);

    // Noninteractive widgets (labels, separators, tracks)
    visuals.widgets.noninteractive.bg_fill = colors::BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = colors::BG_RAIL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors::BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors::INK_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    // Inactive interactive controls (buttons, inputs, combo boxes)
    visuals.widgets.inactive.bg_fill = colors::BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = colors::BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors::BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors::INK_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    // Hovered state
    visuals.widgets.hovered.bg_fill = colors::BG_ELEVATED;
    visuals.widgets.hovered.weak_bg_fill = colors::BG_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors::BORDER_SPECULAR);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors::INK_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.expansion = 0.0;

    // Active / pressed state
    visuals.widgets.active.bg_fill = colors::CYAN_DIM;
    visuals.widgets.active.weak_bg_fill = colors::CYAN_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors::CYAN);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, colors::CYAN_BRIGHT);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.expansion = 0.0;

    // Open combo box / menu trigger
    visuals.widgets.open.bg_fill = colors::BG_ELEVATED;
    visuals.widgets.open.weak_bg_fill = colors::BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, colors::CYAN);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, colors::CYAN_BRIGHT);
    visuals.widgets.open.corner_radius = CornerRadius::same(7);

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.scroll.bar_width = 7.0;
        s.spacing.scroll.handle_min_length = 24.0;
    });
}

/// Maps disk utilization percentage to semantic telemetry accent color.
pub fn capacity_color(pct: f32) -> Color32 {
    if pct >= 88.0 {
        colors::CORAL
    } else if pct >= 70.0 {
        colors::AMBER
    } else {
        colors::CYAN
    }
}

/// Draws the DiskLens orbital emblem inside `rect`.
pub fn paint_orbital_logo(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(8), colors::BG_ELEVATED);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, colors::BORDER_SPECULAR),
        StrokeKind::Inside,
    );

    let center = rect.center();
    let r = rect.width().min(rect.height()) * 0.34;

    // Recessed track ring
    let track_steps = 28;
    let start = 0.75 * PI;
    let total_sweep = 1.5 * PI;
    for i in 0..track_steps {
        let a0 = start + total_sweep * (i as f32 / track_steps as f32);
        let a1 = start + total_sweep * ((i + 1) as f32 / track_steps as f32);
        let p0 = Pos2::new(center.x + a0.cos() * r, center.y + a0.sin() * r);
        let p1 = Pos2::new(center.x + a1.cos() * r, center.y + a1.sin() * r);
        painter.line_segment([p0, p1], Stroke::new(2.2_f32, colors::BG_RAIL));
    }

    // Primary ~200-degree electric-cyan orbital arc
    let cyan_steps = 22;
    let cyan_sweep = 1.12 * PI;
    for i in 0..cyan_steps {
        let a0 = start + cyan_sweep * (i as f32 / cyan_steps as f32);
        let a1 = start + cyan_sweep * ((i + 1) as f32 / cyan_steps as f32);
        let p0 = Pos2::new(center.x + a0.cos() * r, center.y + a0.sin() * r);
        let p1 = Pos2::new(center.x + a1.cos() * r, center.y + a1.sin() * r);
        painter.line_segment([p0, p1], Stroke::new(2.2_f32, colors::CYAN));
    }

    // Hotspot ~60-degree solar-amber orbital arc
    let amber_start = start + cyan_sweep + 0.08;
    let amber_sweep = 0.30 * PI;
    let amber_steps = 8;
    for i in 0..amber_steps {
        let a0 = amber_start + amber_sweep * (i as f32 / amber_steps as f32);
        let a1 = amber_start + amber_sweep * ((i + 1) as f32 / amber_steps as f32);
        let p0 = Pos2::new(center.x + a0.cos() * r, center.y + a0.sin() * r);
        let p1 = Pos2::new(center.x + a1.cos() * r, center.y + a1.sin() * r);
        painter.line_segment([p0, p1], Stroke::new(2.2_f32, colors::AMBER));
    }

    // Inner precision hairline + optical core glow
    painter.circle_stroke(center, r * 0.58, Stroke::new(0.8_f32, colors::BORDER_STRONG));
    painter.circle_filled(center, 3.8, colors::CYAN_DIM);
    painter.circle_filled(center, 2.0, colors::INK_PRIMARY);
}

/// Draws a 270-degree orbital capacity arc gauge centered at `center`.
pub fn paint_orbital_gauge(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    thickness: f32,
    fraction: f32,
    accent: Color32,
) {
    let start_angle = 0.75 * PI; // 135 deg (bottom-left)
    let total_sweep = 1.5 * PI; // 270 deg sweep ending at bottom-right
    let steps = 42;

    // Inner subtle hairline guide
    painter.circle_stroke(
        center,
        (radius - thickness - 2.5).max(4.0),
        Stroke::new(0.8_f32, colors::BORDER_SUBTLE),
    );

    // Recessed background track
    for i in 0..steps {
        let a0 = start_angle + total_sweep * (i as f32 / steps as f32);
        let a1 = start_angle + total_sweep * ((i + 1) as f32 / steps as f32);
        let p0 = Pos2::new(center.x + a0.cos() * radius, center.y + a0.sin() * radius);
        let p1 = Pos2::new(center.x + a1.cos() * radius, center.y + a1.sin() * radius);
        painter.line_segment([p0, p1], Stroke::new(thickness, colors::BG_ELEVATED));
    }

    let frac = fraction.clamp(0.0, 1.0);
    if frac <= 0.005 {
        return;
    }

    let active_sweep = total_sweep * frac;
    let active_steps = ((steps as f32 * frac).ceil() as usize).max(2);
    for i in 0..active_steps {
        let a0 = start_angle + active_sweep * (i as f32 / active_steps as f32);
        let a1 = start_angle + active_sweep * ((i + 1) as f32 / active_steps as f32);
        let p0 = Pos2::new(center.x + a0.cos() * radius, center.y + a0.sin() * radius);
        let p1 = Pos2::new(center.x + a1.cos() * radius, center.y + a1.sin() * radius);
        painter.line_segment([p0, p1], Stroke::new(thickness, accent));
    }

    // Luminous endpoint cap
    let end_angle = start_angle + active_sweep;
    let tip = Pos2::new(
        center.x + end_angle.cos() * radius,
        center.y + end_angle.sin() * radius,
    );
    painter.circle_filled(tip, thickness * 0.62, colors::INK_PRIMARY);
}

/// Draws a crisp 1.5px vector chevron (`>` or `v`).
pub fn paint_chevron(painter: &egui::Painter, center: Pos2, expanded: bool, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    if expanded {
        let p1 = Pos2::new(center.x - 3.5, center.y - 1.8);
        let p2 = Pos2::new(center.x, center.y + 2.2);
        let p3 = Pos2::new(center.x + 3.5, center.y - 1.8);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    } else {
        let p1 = Pos2::new(center.x - 1.8, center.y - 3.5);
        let p2 = Pos2::new(center.x + 2.2, center.y);
        let p3 = Pos2::new(center.x - 1.8, center.y + 3.5);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    }
}

/// Draws a crisp filled sort direction triangle (avoids Unicode glyph boxes).
pub fn paint_sort_triangle(painter: &egui::Painter, center: Pos2, descending: bool, color: Color32) {
    let pts = if descending {
        vec![
            Pos2::new(center.x - 3.5, center.y - 2.0),
            Pos2::new(center.x + 3.5, center.y - 2.0),
            Pos2::new(center.x, center.y + 2.5),
        ]
    } else {
        vec![
            Pos2::new(center.x, center.y - 2.5),
            Pos2::new(center.x + 3.5, center.y + 2.0),
            Pos2::new(center.x - 3.5, center.y + 2.0),
        ]
    };
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draws a sleek geometric folder icon with hotspot or selection accent.
pub fn paint_folder_icon(
    painter: &egui::Painter,
    center: Pos2,
    is_hotspot: bool,
    is_selected: bool,
) {
    let (fill, stroke_col) = if is_hotspot {
        (colors::AMBER_DIM, colors::AMBER)
    } else if is_selected {
        (colors::CYAN_DIM, colors::CYAN_BRIGHT)
    } else {
        (
            Color32::from_rgba_unmultiplied(56, 189, 248, 22),
            colors::INK_SECONDARY,
        )
    };

    let body = Rect::from_center_size(Pos2::new(center.x, center.y + 1.0), Vec2::new(13.0, 8.5));
    let tab = Rect::from_min_max(
        Pos2::new(body.min.x, body.min.y - 2.4),
        Pos2::new(body.min.x + 5.6, body.min.y + 0.5),
    );

    painter.rect_filled(tab, CornerRadius::same(1), fill);
    painter.rect_stroke(
        tab,
        CornerRadius::same(1),
        Stroke::new(1.1_f32, stroke_col),
        StrokeKind::Inside,
    );
    painter.rect_filled(body, CornerRadius::same(2), fill);
    painter.rect_stroke(
        body,
        CornerRadius::same(2),
        Stroke::new(1.1_f32, stroke_col),
        StrokeKind::Inside,
    );
}

/// Draws a crisp vector close/clear `x`.
pub fn paint_clear_x(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [
            Pos2::new(center.x - radius, center.y - radius),
            Pos2::new(center.x + radius, center.y + radius),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - radius, center.y + radius),
            Pos2::new(center.x + radius, center.y - radius),
        ],
        s,
    );
}

/// Draws a minimal sidebar toggle icon (panel outline + left rail divider).
pub fn paint_sidebar_toggle_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let box_rect = rect.shrink(5.5);
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(2),
        Stroke::new(1.3_f32, color),
        StrokeKind::Inside,
    );
    let split_x = box_rect.min.x + box_rect.width() * 0.36;
    painter.line_segment(
        [
            Pos2::new(split_x, box_rect.min.y + 1.0),
            Pos2::new(split_x, box_rect.max.y - 1.0),
        ],
        Stroke::new(1.2_f32, color),
    );
}

/// Draws the Orbital Welcome / Scanning emblem with concentric telemetry rings.
pub fn paint_empty_orbital_emblem(
    painter: &egui::Painter,
    center: Pos2,
    time_secs: f64,
    is_scanning: bool,
) {
    let outer_r = 42.0;
    let mid_r = 28.0;

    // Subtle orthogonal telemetry crosshairs
    let cross_col = Color32::from_rgba_unmultiplied(34, 211, 238, 32);
    painter.line_segment(
        [
            Pos2::new(center.x - outer_r - 10.0, center.y),
            Pos2::new(center.x + outer_r + 10.0, center.y),
        ],
        Stroke::new(1.0_f32, cross_col),
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - outer_r - 10.0),
            Pos2::new(center.x, center.y + outer_r + 10.0),
        ],
        Stroke::new(1.0_f32, cross_col),
    );

    // Outer segmented telemetry ring
    let base_angle = if is_scanning {
        (time_secs * 1.8) as f32
    } else {
        0.35
    };
    for seg in 0..4 {
        let a_start = base_angle + (seg as f32) * (PI * 0.5) + 0.14;
        let a_end = a_start + (PI * 0.5) - 0.28;
        let seg_steps = 12;
        for i in 0..seg_steps {
            let a0 = a_start + (a_end - a_start) * (i as f32 / seg_steps as f32);
            let a1 = a_start + (a_end - a_start) * ((i + 1) as f32 / seg_steps as f32);
            painter.line_segment(
                [
                    Pos2::new(center.x + a0.cos() * outer_r, center.y + a0.sin() * outer_r),
                    Pos2::new(center.x + a1.cos() * outer_r, center.y + a1.sin() * outer_r),
                ],
                Stroke::new(1.6_f32, colors::BORDER_STRONG),
            );
        }
    }

    // Inner continuous orbital ring
    painter.circle_stroke(center, mid_r, Stroke::new(1.4_f32, colors::BORDER_SPECULAR));

    // Active sweeping cyan arc on middle ring
    let arc_start = if is_scanning {
        (time_secs * 3.1) as f32
    } else {
        -0.65
    };
    let arc_sweep = 1.8;
    let arc_steps = 20;
    for i in 0..arc_steps {
        let a0 = arc_start + arc_sweep * (i as f32 / arc_steps as f32);
        let a1 = arc_start + arc_sweep * ((i + 1) as f32 / arc_steps as f32);
        painter.line_segment(
            [
                Pos2::new(center.x + a0.cos() * mid_r, center.y + a0.sin() * mid_r),
                Pos2::new(center.x + a1.cos() * mid_r, center.y + a1.sin() * mid_r),
            ],
            Stroke::new(2.4_f32, colors::CYAN),
        );
    }

    // Core glow + bright pupil
    painter.circle_filled(center, 11.0, colors::CYAN_DIM);
    painter.circle_filled(center, 4.5, colors::CYAN_BRIGHT);
}

/// Draws a crisp geometric coffee cup icon with saucer and steam wisps.
pub fn paint_coffee_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.3_f32, color);
    // Cup body
    let cup = Rect::from_center_size(Pos2::new(center.x - 1.0, center.y + 1.5), Vec2::new(9.5, 7.5));
    painter.rect_stroke(cup, CornerRadius::same(2), s, StrokeKind::Inside);

    // Right handle
    painter.line_segment(
        [
            Pos2::new(cup.max.x, cup.min.y + 1.5),
            Pos2::new(cup.max.x + 2.8, cup.min.y + 1.5),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(cup.max.x + 2.8, cup.min.y + 1.5),
            Pos2::new(cup.max.x + 2.8, cup.max.y - 2.0),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(cup.max.x + 2.8, cup.max.y - 2.0),
            Pos2::new(cup.max.x, cup.max.y - 2.0),
        ],
        s,
    );

    // Saucer base
    painter.line_segment(
        [
            Pos2::new(cup.min.x - 1.5, cup.max.y + 1.8),
            Pos2::new(cup.max.x + 2.0, cup.max.y + 1.8),
        ],
        s,
    );

    // Two delicate steam wisps
    painter.line_segment(
        [
            Pos2::new(cup.center().x - 2.0, cup.min.y - 1.2),
            Pos2::new(cup.center().x - 2.0, cup.min.y - 3.6),
        ],
        Stroke::new(1.1_f32, color),
    );
    painter.line_segment(
        [
            Pos2::new(cup.center().x + 1.5, cup.min.y - 1.2),
            Pos2::new(cup.center().x + 1.5, cup.min.y - 3.6),
        ],
        Stroke::new(1.1_f32, color),
    );
}
