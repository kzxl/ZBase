use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::v3::erd_codegen::er_minimap_rect;
use crate::app::v3::state::{ErDiagramState, ErDragMode};
use crate::app::ZBaseApp;
use std::collections::HashSet;
use zbase_core::{
    crows_foot_geometry, er_content_bounds, ErDiagramModel, ErLayoutMode, RoutedErEdge,
    ER_HEADER_HEIGHT, ER_ROW_HEIGHT,
};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_empty_state, z_error_state, z_skeleton_rows, z_status_pill, z_text_input_state,
    z_toggle_button, Color, CursorKind, Element, PaintCtx, Rect, StatusTone, TextAlign,
    TextOverflow, UiContext, ZTheme,
};

pub fn view_er_diagram_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::ErDiagramModal) {
        return box_el();
    }
    let v3 = app.tr_v3();
    let er = &app.v2.v3.er_diagram;

    let (modal_w, modal_h, top_gap) = if er.fullscreen {
        (
            (ctx.window_size.0 - 12.0).max(860.0),
            (ctx.window_size.1 - 12.0).max(540.0),
            6.0,
        )
    } else {
        (
            (ctx.window_size.0 - 48.0).clamp(860.0, 1680.0),
            (ctx.window_size.1 - 48.0).clamp(540.0, 1020.0),
            24.0,
        )
    };

    let (tbl_count, fk_count) = er
        .model
        .as_ref()
        .map(|m| (m.nodes.len(), m.edges.len()))
        .unwrap_or((0, 0));

    let row1 = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(text(v3.er_diagram).font_size(14.5).bold().color(t.text_primary))
        .child(z_status_pill(
            &format!("{tbl_count} tables · {fk_count} FKs"),
            StatusTone::Info,
            t,
        ))
        .child(box_el().w(180.0).child(z_text_input_state(
            &er.search_input,
            "Find table...",
            AppCommand::FocusErSearch.to_id(),
            t,
        )))
        .child(spacer())
        .child(z_button_secondary(
            v3.copy_mermaid,
            AppCommand::CopyErMermaid.to_id(),
            t,
        ))
        .child(z_button_secondary(
            "SVG",
            AppCommand::ExportErSvg.to_id(),
            t,
        ))
        .child(z_button_primary(
            "PNG",
            AppCommand::ExportErPng.to_id(),
            t,
        ))
        .child(z_button_secondary(
            "PDF",
            AppCommand::ExportErPdf.to_id(),
            t,
        ))
        .child(z_toggle_button(
            if er.fullscreen { "Restore" } else { "Max" },
            er.fullscreen,
            AppCommand::ToggleErFullscreen.to_id(),
            t,
        ))
        .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t));

    let mut row2 = row().w_full().items_center().gap(6.0);
    for mode in ErLayoutMode::ALL {
        row2 = row2.child(z_toggle_button(
            mode.label(),
            er.layout_mode == mode,
            AppCommand::SetErLayoutMode(mode).to_id(),
            t,
        ));
    }
    row2 = row2
        .child(box_el().w(1.0).h(18.0).bg(t.border_subtle))
        .child(z_toggle_button(
            "Hide Sys",
            er.hide_system_tables,
            AppCommand::ToggleErHideSystem.to_id(),
            t,
        ))
        .child(z_toggle_button(
            "FK Only",
            er.only_related,
            AppCommand::ToggleErOnlyRelated.to_id(),
            t,
        ))
        .child(z_toggle_button(
            "Snap 16",
            er.snap_to_grid,
            AppCommand::ToggleErSnapGrid.to_id(),
            t,
        ))
        .child(z_toggle_button(
            "All Cols",
            er.expand_all_columns,
            AppCommand::ToggleErExpandAll.to_id(),
            t,
        ))
        .child(z_button_ghost(
            "Reset",
            AppCommand::ErResetLayout.to_id(),
            t,
        ))
        .child(spacer())
        .child(z_button_secondary("-", AppCommand::ErZoomOut.to_id(), t))
        .child(z_button_ghost(
            &format!("{:.0}%", er.zoom * 100.0),
            AppCommand::ErZoomReset.to_id(),
            t,
        ))
        .child(z_button_secondary("+", AppCommand::ErZoomIn.to_id(), t))
        .child(z_button_secondary("Fit", AppCommand::ErFitView.to_id(), t));

    let body = if er.loading {
        z_skeleton_rows(6, t)
    } else if let Some(ref err) = er.error {
        z_error_state(
            v3.er_diagram,
            err,
            Some(("Retry", AppCommand::OpenErDiagramModal.to_id())),
            t,
        )
    } else if let Some(ref model) = er.model {
        if model.nodes.is_empty() {
            z_empty_state(
                v3.er_diagram,
                "No tables match current ER filters.",
                Some(("Reset", AppCommand::ErResetLayout.to_id())),
                t,
            )
        } else {
            render_er_canvas(model, er, t)
        }
    } else {
        z_empty_state(v3.er_diagram, "No schema loaded.", None, t)
    };

    let footer_text = build_footer_status(er);
    let footer = row()
        .w_full()
        .h(20.0)
        .items_center()
        .child(
            text(footer_text)
                .font_size(11.0)
                .mono()
                .truncate()
                .color(t.text_muted),
        );

    let modal = col()
        .w(modal_w)
        .h(modal_h)
        .p(14.0)
        .gap(8.0)
        .rounded(12.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(row1)
        .child(row2)
        .child(body)
        .child(footer);

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(top_gap))
        .child(modal)
}

fn build_footer_status(er: &ErDiagramState) -> String {
    if let (Some(sel), Some(ref model)) = (er.selected_node, &er.model) {
        if let Some(node) = model.nodes.get(sel) {
            let rels: Vec<String> = model
                .edges
                .iter()
                .filter(|e| e.from_idx == sel || e.to_idx == sel)
                .take(4)
                .map(|e| {
                    let from_t = model.nodes.get(e.from_idx).map(|n| n.title.as_str()).unwrap_or("?");
                    let to_t = model.nodes.get(e.to_idx).map(|n| n.title.as_str()).unwrap_or("?");
                    format!("{from_t} -> {to_t} ({})", e.label)
                })
                .collect();
            if rels.is_empty() {
                return format!(
                    "Selected: {} ({} cols) · No FK links · Drag card to arrange · Esc to clear",
                    node.title, node.total_columns
                );
            }
            return format!(
                "Selected: {} ({} cols) · {} · Esc to clear",
                node.title,
                node.total_columns,
                rels.join(" | ")
            );
        }
    }
    "Drag card to arrange · Drag background to pan · Scroll to zoom · Double-click card to expand columns · 0 to Fit".into()
}

fn render_er_canvas(model: &ErDiagramModel, er: &ErDiagramState, t: &ZTheme) -> Element {
    let pan = (er.pan_x, er.pan_y);
    let zoom = er.zoom.clamp(0.20, 2.50);
    let selected = er.selected_node;
    let search_q = er.search_input.value.trim().to_ascii_lowercase();
    let focused_set = build_focus_set(model, selected);

    let bg_edges: Vec<RoutedErEdge> = er
        .routed_edges
        .iter()
        .filter(|e| !selected.is_some_and(|s| e.from_idx == s || e.to_idx == s))
        .cloned()
        .collect();
    let fg_edges: Vec<RoutedErEdge> = er
        .routed_edges
        .iter()
        .filter(|e| selected.is_some_and(|s| e.from_idx == s || e.to_idx == s))
        .cloned()
        .collect();

    let theme_bg_grid = if t.is_dark {
        Color::rgba_u8(148, 163, 184, 34)
    } else {
        Color::rgba_u8(100, 116, 139, 44)
    };
    let edge_color = t.primary_accent;
    let dim_edge_color = if selected.is_some() {
        t.primary_accent.with_alpha(0.18)
    } else {
        t.primary_accent.with_alpha(0.68)
    };

    // Layer z=93: Dot grid + unselected FK edges
    let bg_layer = box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(93)
        .custom_paint(move |p| {
            draw_dot_grid(p, pan, zoom, theme_bg_grid);
            for edge in &bg_edges {
                draw_routed_edge(p, edge, pan, zoom, 1.5, dim_edge_color, false);
            }
        });

    // Layer z=94: Table cards (rendered strictly ABOVE background edges!)
    let nodes_paint = model.nodes.clone();
    let focus_nodes = focused_set.clone();
    let search_nodes = search_q.clone();
    let theme_cards = *t;

    let cards_layer = box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(94)
        .custom_paint(move |p| {
            let vp = Rect::new(0.0, 0.0, p.rect.w, p.rect.h);
            for (idx, node) in nodes_paint.iter().enumerate() {
                let sx = pan.0 + node.x * zoom;
                let sy = pan.1 + node.y * zoom;
                let sw = node.w * zoom;
                let sh = node.h * zoom;
                let screen_rect = Rect::new(sx, sy, sw, sh);
                if !screen_rect.intersects(&vp) {
                    continue;
                }

                let is_selected = selected == Some(idx);
                let is_search_hit = !search_nodes.is_empty()
                    && node.title.to_ascii_lowercase().contains(&search_nodes);
                let dimmed = focus_nodes
                    .as_ref()
                    .is_some_and(|set| !set.contains(&idx));
                let alpha = if dimmed { 0.28 } else { 1.0 };

                let border_color = if is_selected || is_search_hit {
                    theme_cards.primary_accent.with_alpha(alpha)
                } else {
                    theme_cards.border_default.with_alpha(alpha)
                };
                let border_w = if is_selected {
                    2.0
                } else if is_search_hit {
                    1.6
                } else {
                    1.0
                };
                let radius = (6.0 * zoom).clamp(2.0, 8.0);
                p.rect_border(
                    screen_rect,
                    theme_cards.bg_card.with_alpha(alpha),
                    border_w,
                    border_color,
                    radius,
                );

                let hdr_h = (ER_HEADER_HEIGHT * zoom).min(sh);
                p.rect(
                    Rect::new(sx + 1.0, sy + 1.0, (sw - 2.0).max(1.0), (hdr_h - 1.0).max(1.0)),
                    theme_cards.selection_bg.with_alpha(alpha),
                    (radius - 1.0).max(0.0),
                );
                p.line(
                    (sx, sy + hdr_h),
                    (sx + sw, sy + hdr_h),
                    1.0,
                    theme_cards.border_subtle.with_alpha(alpha),
                );

                let title_fs = (11.5 * zoom).clamp(7.5, 16.0);
                p.text_aligned(
                    Rect::new(
                        sx + 6.0 * zoom,
                        sy + 2.0 * zoom,
                        (sw - 12.0 * zoom).max(1.0),
                        (hdr_h - 4.0 * zoom).max(8.0),
                    ),
                    &node.title,
                    title_fs,
                    theme_cards.primary_accent.with_alpha(alpha),
                    true,
                    true,
                    TextAlign::Left,
                    TextOverflow::Ellipsis,
                );

                // Semantic Zoom LOD
                if zoom < 0.36 {
                    let info_fs = (9.5 * zoom.max(0.65)).clamp(7.0, 11.0);
                    p.text_aligned(
                        Rect::new(
                            sx + 6.0 * zoom,
                            sy + hdr_h + 4.0 * zoom,
                            (sw - 12.0 * zoom).max(1.0),
                            14.0,
                        ),
                        &format!("{} cols", node.total_columns),
                        info_fs,
                        theme_cards.text_muted.with_alpha(alpha),
                        false,
                        true,
                        TextAlign::Left,
                        TextOverflow::Ellipsis,
                    );
                    continue;
                }

                let row_h = ER_ROW_HEIGHT * zoom;
                let pk_only_lod = zoom < 0.55;
                let mut vis_row = 0usize;
                for (cname, ctype, is_pk, is_fk) in &node.columns {
                    if pk_only_lod && !*is_pk && !*is_fk {
                        continue;
                    }
                    let ry = sy + hdr_h + (vis_row as f32) * row_h;
                    if ry + row_h > sy + sh - 2.0 {
                        break;
                    }
                    vis_row += 1;

                    let mut lx = sx + 7.0 * zoom;
                    if *is_pk || *is_fk {
                        let (lbl, pill_bg, pill_fg) = if *is_pk {
                            (
                                "PK",
                                theme_cards.warning.with_alpha(0.22 * alpha),
                                theme_cards.warning.with_alpha(alpha),
                            )
                        } else {
                            (
                                "FK",
                                theme_cards.primary_accent.with_alpha(0.22 * alpha),
                                theme_cards.primary_accent.with_alpha(alpha),
                            )
                        };
                        let pw = 20.0 * zoom;
                        let ph = (12.0 * zoom).max(8.0);
                        p.rect(
                            Rect::new(lx, ry + (row_h - ph) * 0.5, pw, ph),
                            pill_bg,
                            3.0 * zoom,
                        );
                        p.text_aligned(
                            Rect::new(lx, ry + (row_h - ph) * 0.5, pw, ph),
                            lbl,
                            (8.5 * zoom).clamp(6.0, 11.0),
                            pill_fg,
                            true,
                            true,
                            TextAlign::Center,
                            TextOverflow::Clip,
                        );
                        lx += pw + 4.0 * zoom;
                    }

                    let type_w = if pk_only_lod { 0.0 } else { 78.0 * zoom };
                    let name_w = (sx + sw - 7.0 * zoom - lx - type_w).max(16.0);
                    p.text_aligned(
                        Rect::new(lx, ry, name_w, row_h.max(10.0)),
                        cname,
                        (10.5 * zoom).clamp(6.5, 14.0),
                        theme_cards.text_primary.with_alpha(alpha),
                        false,
                        true,
                        TextAlign::Left,
                        TextOverflow::Ellipsis,
                    );
                    if !pk_only_lod {
                        p.text_aligned(
                            Rect::new(
                                sx + sw - 7.0 * zoom - type_w,
                                ry,
                                type_w,
                                row_h.max(10.0),
                            ),
                            ctype,
                            (9.5 * zoom).clamp(6.0, 13.0),
                            theme_cards.text_muted.with_alpha(alpha),
                            false,
                            true,
                            TextAlign::Right,
                            TextOverflow::Ellipsis,
                        );
                    }
                }

                if !pk_only_lod && node.total_columns > node.columns.len() {
                    let more = node.total_columns - node.columns.len();
                    let my = sy + hdr_h + (vis_row as f32) * row_h;
                    if my + 10.0 <= sy + sh {
                        p.text_aligned(
                            Rect::new(
                                sx + 7.0 * zoom,
                                my,
                                (sw - 14.0 * zoom).max(16.0),
                                (14.0 * zoom).max(10.0),
                            ),
                            &format!("+{more} more (dbl-click)"),
                            (9.5 * zoom).clamp(6.5, 12.0),
                            theme_cards.text_muted.with_alpha(alpha),
                            false,
                            true,
                            TextAlign::Left,
                            TextOverflow::Ellipsis,
                        );
                    }
                }
            }
        });

    // Layer z=95: Highlighted FK edges + floating FK label + Minimap
    let minimap_model = model.clone();
    let minimap_edges = er.routed_edges.clone();
    let theme_overlay = *t;
    let fg_layer = box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(95)
        .custom_paint(move |p| {
            for edge in &fg_edges {
                draw_routed_edge(p, edge, pan, zoom, 2.2, edge_color, true);
                if edge.points.len() >= 2 && zoom >= 0.45 {
                    let mid = edge.points[edge.points.len() / 2];
                    let prev = edge.points[edge.points.len() / 2 - 1];
                    let lx = pan.0 + ((mid.0 + prev.0) * 0.5) * zoom;
                    let ly = pan.1 + ((mid.1 + prev.1) * 0.5) * zoom;
                    let pill_w = ((edge.label.chars().count() as f32) * 6.2 + 12.0).clamp(60.0, 220.0);
                    let pill_rect = Rect::new(lx - pill_w * 0.5, ly - 9.0, pill_w, 18.0);
                    p.rect_border(
                        pill_rect,
                        theme_overlay.bg_card.with_alpha(0.94),
                        1.0,
                        edge_color,
                        4.0,
                    );
                    p.text_aligned(
                        pill_rect,
                        &edge.label,
                        9.5,
                        theme_overlay.text_primary,
                        false,
                        true,
                        TextAlign::Center,
                        TextOverflow::Ellipsis,
                    );
                }
            }

            let local_vp = Rect::new(0.0, 0.0, p.rect.w, p.rect.h);
            if let Some(mm) = er_minimap_rect(local_vp, minimap_model.nodes.len()) {
                draw_minimap(p, &minimap_model, &minimap_edges, pan, zoom, selected, mm, &theme_overlay);
            }
        });

    let cursor = if matches!(er.drag_mode, ErDragMode::Pan { .. }) {
        CursorKind::Grabbing
    } else {
        CursorKind::Grab
    };

    box_el()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .rounded(8.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .cursor(cursor)
        .on_click(AppCommand::ErCanvasInteract.to_id())
        .on_drag(AppCommand::ErCanvasInteract.to_id())
        .clip()
        .child(bg_layer)
        .child(cards_layer)
        .child(fg_layer)
}

fn build_focus_set(model: &ErDiagramModel, selected: Option<usize>) -> Option<HashSet<usize>> {
    let sel = selected?;
    let mut set = HashSet::new();
    set.insert(sel);
    for e in &model.edges {
        if e.from_idx == sel {
            set.insert(e.to_idx);
        } else if e.to_idx == sel {
            set.insert(e.from_idx);
        }
    }
    Some(set)
}

fn draw_dot_grid(p: &mut PaintCtx<'_>, pan: (f32, f32), zoom: f32, color: Color) {
    let step = (24.0 * zoom).clamp(14.0, 48.0);
    let ox = pan.0.rem_euclid(step);
    let oy = pan.1.rem_euclid(step);
    let mut x = ox;
    while x < p.rect.w {
        let mut y = oy;
        while y < p.rect.h {
            p.rect(Rect::new(x, y, 1.5, 1.5), color, 0.75);
            y += step;
        }
        x += step;
    }
}

fn draw_routed_edge(
    p: &mut PaintCtx<'_>,
    edge: &RoutedErEdge,
    pan: (f32, f32),
    zoom: f32,
    width: f32,
    color: Color,
    highlight: bool,
) {
    let screen_pts: Vec<(f32, f32)> = edge
        .points
        .iter()
        .map(|&(wx, wy)| (pan.0 + wx * zoom, pan.1 + wy * zoom))
        .collect();
    if screen_pts.len() < 2 {
        return;
    }
    p.polyline(&screen_pts, width, color, false);

    if let Some(cf) = crows_foot_geometry(edge) {
        let to_s = |pt: (f32, f32)| (pan.0 + pt.0 * zoom, pan.1 + pt.1 * zoom);
        for (a, b) in cf.foot {
            p.line(to_s(a), to_s(b), (width * 0.9).max(1.2), color);
        }
        p.line(to_s(cf.bar.0), to_s(cf.bar.1), (width * 1.1).max(1.4), color);
        p.circle_fill(
            to_s(cf.origin_dot),
            if highlight { 3.2 } else { 2.4 } * zoom.clamp(0.7, 1.3),
            color,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_minimap(
    p: &mut PaintCtx<'_>,
    model: &ErDiagramModel,
    edges: &[RoutedErEdge],
    pan: (f32, f32),
    zoom: f32,
    selected: Option<usize>,
    mm: Rect,
    t: &ZTheme,
) {
    p.rect_border(
        mm,
        t.bg_card.with_alpha(0.92),
        1.0,
        t.border_default,
        6.0,
    );
    let (bx, by, bw, bh) = er_content_bounds(model, edges, 20.0);
    let inner_pad = 6.0;
    let sx = (mm.w - inner_pad * 2.0) / bw.max(1.0);
    let sy = (mm.h - inner_pad * 2.0) / bh.max(1.0);
    let s = sx.min(sy);
    let ox = mm.x + (mm.w - bw * s) * 0.5 - bx * s;
    let oy = mm.y + (mm.h - bh * s) * 0.5 - by * s;

    for (idx, n) in model.nodes.iter().enumerate() {
        let r = Rect::new(ox + n.x * s, oy + n.y * s, (n.w * s).max(3.0), (n.h * s).max(2.0));
        let col = if selected == Some(idx) {
            t.primary_accent
        } else {
            t.text_muted.with_alpha(0.55)
        };
        p.rect(r, col, 1.0);
    }

    // Current viewport indicator inside minimap
    let inv_z = 1.0 / zoom.max(0.05);
    let vx0 = -pan.0 * inv_z;
    let vy0 = -pan.1 * inv_z;
    let vw = p.rect.w * inv_z;
    let vh = p.rect.h * inv_z;
    let vp_rect = Rect::new(
        (ox + vx0 * s).max(mm.x + 2.0),
        (oy + vy0 * s).max(mm.y + 2.0),
        (vw * s).min(mm.w - 4.0).max(8.0),
        (vh * s).min(mm.h - 4.0).max(8.0),
    );
    p.rect_border(vp_rect, Color::TRANSPARENT, 1.2, t.primary_accent, 2.0);
}
