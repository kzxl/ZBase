use super::erd_export_png::export_erd_png_file;
use super::profiler_diff::current_tab_result_set;
use super::state::ErDragMode;
use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, NoticeBanner, QueryTabState};
use crate::app::ZBaseApp;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use zbase_core::{
    build_er_diagram_with_options, build_fk_jump_sql, er_content_bounds, export_erd_pdf_file,
    export_erd_svg_file, export_mermaid_erd, generate_model_from_result_set,
    generate_model_from_table, route_er_edges, ColumnType, DbKind, ErDiagramOptions,
    ErExportTheme, ErLayoutMode, ModelLang, TableForeignKeyInfo, TableSchemaInfo,
};
use zero_ui::{AppEvent, KeyCode, Rect, StatusTone, UiContext};

#[inline]
pub(crate) fn er_minimap_rect(viewport: Rect, node_count: usize) -> Option<Rect> {
    if node_count <= 6 || viewport.w < 340.0 || viewport.h < 240.0 {
        return None;
    }
    let mm_w = 156.0;
    let mm_h = 96.0;
    let pad = 10.0;
    Some(Rect::new(
        viewport.x + viewport.w - mm_w - pad,
        viewport.y + viewport.h - mm_h - pad,
        mm_w,
        mm_h,
    ))
}

impl ZBaseApp {
    pub fn open_er_diagram_modal(&mut self) {
        self.overlay = ActiveOverlay::ErDiagramModal;
        self.v2.v3.er_diagram.error = None;
        self.v2.v3.er_diagram.drag_mode = ErDragMode::None;
        self.v2.v3.er_diagram.search_input.set_focused(false);
        self.explorer_filter.set_focused(false);
        self.quick_search.input.set_focused(false);
        self.drawer.clear_param_focus();
        self.clear_sql_vars_focus();
        self.connect_form.clear_all_focus();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(false);
            tab.grid_filter.set_focused(false);
        }
        self.load_er_manual_layout();
        if self.engine.has_worker() {
            self.v2.v3.er_diagram.loading = true;
            self.engine.dispatch_load_er_schema();
        } else {
            let tables = self.engine.load_demo_er_schema_sync();
            self.on_er_schema_loaded(Ok(tables));
        }
    }

    pub fn on_er_schema_loaded(&mut self, res: Result<Vec<TableSchemaInfo>, String>) {
        self.v2.v3.er_diagram.loading = false;
        match res {
            Ok(tables) => {
                self.v2.v3.er_diagram.tables = tables;
                self.v2.v3.er_diagram.selected_node = None;
                self.rebuild_er_model();
                let (vw, vh) = if self.v2.v3.er_diagram.viewport_rect.w > 40.0
                    && self.v2.v3.er_diagram.viewport_rect.h > 40.0
                {
                    (
                        self.v2.v3.er_diagram.viewport_rect.w,
                        self.v2.v3.er_diagram.viewport_rect.h,
                    )
                } else {
                    (960.0, 540.0)
                };
                self.fit_er_view_dims(vw, vh);
                self.v2.v3.er_diagram.error = None;
            }
            Err(err) => {
                self.v2.v3.er_diagram.error = Some(err);
            }
        }
    }

    pub fn rebuild_er_model(&mut self) {
        let er = &mut self.v2.v3.er_diagram;
        let selected_key = er
            .selected_node
            .and_then(|i| er.model.as_ref().and_then(|m| m.nodes.get(i)))
            .map(|n| n.key.clone());

        let opts = ErDiagramOptions {
            layout_mode: er.layout_mode,
            hide_system_tables: er.hide_system_tables,
            only_related: er.only_related,
            search_filter: er.search_input.value.clone(),
            expand_all_columns: er.expand_all_columns,
            expanded_keys: er.expanded_keys.clone(),
            manual_positions: er.manual_positions.clone(),
        };
        let model = build_er_diagram_with_options(&er.tables, &opts);
        er.routed_edges = route_er_edges(&model);
        er.mermaid = export_mermaid_erd(&er.tables);
        er.selected_node = selected_key.and_then(|k| model.nodes.iter().position(|n| n.key == k));
        er.model = Some(model);
    }

    fn er_layout_store_path(&self) -> Option<PathBuf> {
        self.config_path
            .parent()
            .map(|dir| dir.join("erd_layouts.json"))
    }

    pub fn load_er_manual_layout(&mut self) {
        let Some(path) = self.er_layout_store_path() else {
            return;
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return;
        };
        let Ok(all_dbs) = serde_json::from_str::<HashMap<String, HashMap<String, [f32; 2]>>>(&raw)
        else {
            return;
        };
        self.v2.v3.er_diagram.manual_positions = all_dbs
            .get(&self.active_db)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), (v[0], v[1]))).collect())
            .unwrap_or_default();
    }

    pub fn save_er_manual_layout(&self) {
        let Some(path) = self.er_layout_store_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut all_dbs: HashMap<String, HashMap<String, [f32; 2]>> = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        if self.v2.v3.er_diagram.manual_positions.is_empty() {
            all_dbs.remove(&self.active_db);
        } else {
            let entries = self
                .v2
                .v3.er_diagram
                .manual_positions
                .iter()
                .map(|(k, &(x, y))| (k.clone(), [x, y]))
                .collect();
            all_dbs.insert(self.active_db.clone(), entries);
        }
        if let Ok(json) = serde_json::to_string_pretty(&all_dbs) {
            let _ = fs::write(&path, json);
        }
    }

    pub fn er_viewport_size(&self, ctx: &UiContext) -> (f32, f32) {
        if self.v2.v3.er_diagram.viewport_rect.w > 40.0
            && self.v2.v3.er_diagram.viewport_rect.h > 40.0
        {
            return (
                self.v2.v3.er_diagram.viewport_rect.w,
                self.v2.v3.er_diagram.viewport_rect.h,
            );
        }
        let (mw, mh) = if self.v2.v3.er_diagram.fullscreen {
            (
                (ctx.window_size.0 - 12.0).max(860.0),
                (ctx.window_size.1 - 12.0).max(540.0),
            )
        } else {
            (
                (ctx.window_size.0 - 48.0).clamp(860.0, 1680.0),
                (ctx.window_size.1 - 48.0).clamp(540.0, 1020.0),
            )
        };
        ((mw - 32.0).max(320.0), (mh - 132.0).max(220.0))
    }

    pub fn fit_er_view(&mut self, ctx: &UiContext) {
        let (vw, vh) = self.er_viewport_size(ctx);
        self.fit_er_view_dims(vw, vh);
    }

    pub fn fit_er_view_dims(&mut self, vw: f32, vh: f32) {
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            self.v2.v3.er_diagram.zoom = 1.0;
            self.v2.v3.er_diagram.pan_x = 24.0;
            self.v2.v3.er_diagram.pan_y = 24.0;
            return;
        };
        if model.nodes.is_empty() {
            self.v2.v3.er_diagram.zoom = 1.0;
            self.v2.v3.er_diagram.pan_x = 24.0;
            self.v2.v3.er_diagram.pan_y = 24.0;
            return;
        }
        let (bx, by, bw, bh) =
            er_content_bounds(model, &self.v2.v3.er_diagram.routed_edges, 20.0);
        let zoom_x = (vw - 24.0).max(120.0) / bw.max(1.0);
        let zoom_y = (vh - 24.0).max(120.0) / bh.max(1.0);
        let zoom = zoom_x.min(zoom_y).clamp(0.20, 1.25);
        self.v2.v3.er_diagram.zoom = zoom;
        self.v2.v3.er_diagram.pan_x = (vw - bw * zoom) * 0.5 - bx * zoom;
        self.v2.v3.er_diagram.pan_y = (vh - bh * zoom) * 0.5 - by * zoom;
    }

    pub fn zoom_er_at(&mut self, factor: f32, screen_pt: (f32, f32), rect: Rect) {
        let er = &mut self.v2.v3.er_diagram;
        let old_zoom = er.zoom.clamp(0.20, 2.50);
        let new_zoom = (old_zoom * factor).clamp(0.20, 2.50);
        let ratio = new_zoom / old_zoom;
        let lx = screen_pt.0 - rect.x;
        let ly = screen_pt.1 - rect.y;
        er.pan_x = lx - (lx - er.pan_x) * ratio;
        er.pan_y = ly - (ly - er.pan_y) * ratio;
        er.zoom = new_zoom;
    }

    pub fn set_er_layout_mode(&mut self, mode: ErLayoutMode, ctx: &UiContext) {
        self.v2.v3.er_diagram.layout_mode = mode;
        self.v2.v3.er_diagram.manual_positions.clear();
        self.save_er_manual_layout();
        self.rebuild_er_model();
        self.fit_er_view(ctx);
    }

    pub fn reset_er_layout(&mut self, ctx: &UiContext) {
        self.v2.v3.er_diagram.manual_positions.clear();
        self.v2.v3.er_diagram.expanded_keys.clear();
        self.v2.v3.er_diagram.expand_all_columns = false;
        self.save_er_manual_layout();
        self.rebuild_er_model();
        self.fit_er_view(ctx);
    }

    pub fn focus_er_search_match(&mut self, ctx: &UiContext) {
        let query = self
            .v2
            .v3
            .er_diagram
            .search_input
            .value
            .trim()
            .to_ascii_lowercase();
        if query.is_empty() {
            return;
        }
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            return;
        };
        let found = model
            .nodes
            .iter()
            .position(|n| n.title.to_ascii_lowercase().contains(&query));
        let Some(idx) = found else {
            return;
        };
        let (nx, ny, nw, nh) = {
            let n = &model.nodes[idx];
            (n.x, n.y, n.w, n.h)
        };
        let (vw, vh) = self.er_viewport_size(ctx);
        let er = &mut self.v2.v3.er_diagram;
        er.selected_node = Some(idx);
        if er.zoom < 0.75 {
            er.zoom = 0.90;
        }
        er.pan_x = vw * 0.5 - (nx + nw * 0.5) * er.zoom;
        er.pan_y = vh * 0.5 - (ny + nh * 0.5) * er.zoom;
    }

    pub fn handle_er_modal_event(&mut self, event: &AppEvent, ctx: &mut UiContext) -> bool {
        let search_action = AppCommand::FocusErSearch.to_id();
        let canvas_action = AppCommand::ErCanvasInteract.to_id();

        if matches!(
            event,
            AppEvent::PointerDown { action, .. }
            | AppEvent::PointerDrag { action, .. }
            if *action == search_action
        ) || matches!(
            event,
            AppEvent::DoubleClick { action: Some(action), .. } if *action == search_action
        ) {
            self.v2
                .v3
                .er_diagram
                .search_input
                .handle_event_for_action(search_action, event, ctx.modifiers);
            return true;
        }

        if self.v2.v3.er_diagram.search_input.focused {
            match event {
                AppEvent::KeyPress(KeyCode::Escape) => {
                    self.v2.v3.er_diagram.search_input.set_focused(false);
                    ctx.set_focus(None);
                    return true;
                }
                AppEvent::KeyPress(KeyCode::Enter) => {
                    self.focus_er_search_match(ctx);
                    return true;
                }
                AppEvent::KeyPress(_)
                | AppEvent::TextInput(_)
                | AppEvent::ImePreedit { .. }
                | AppEvent::ImeCommit(_) => {
                    self.v2.v3.er_diagram.search_input.handle_event_for_action(
                        search_action,
                        event,
                        ctx.modifiers,
                    );
                    return true;
                }
                _ => {}
            }
        }

        match event {
            AppEvent::KeyPress(KeyCode::Escape) => {
                if self.v2.v3.er_diagram.selected_node.is_some() {
                    self.v2.v3.er_diagram.selected_node = None;
                } else {
                    self.v2.v3.er_diagram.search_input.set_focused(false);
                    self.dispatch(AppCommand::CloseOverlay, ctx);
                }
                true
            }
            AppEvent::KeyPress(KeyCode::Digit0) => {
                self.fit_er_view(ctx);
                true
            }
            AppEvent::KeyPress(KeyCode::Equal | KeyCode::NumpadAdd) => {
                let rect = self.effective_er_rect(ctx);
                self.zoom_er_at(1.15, (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5), rect);
                true
            }
            AppEvent::KeyPress(KeyCode::Minus | KeyCode::NumpadSubtract) => {
                let rect = self.effective_er_rect(ctx);
                self.zoom_er_at(
                    1.0 / 1.15,
                    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5),
                    rect,
                );
                true
            }
            AppEvent::MouseWheel { delta_y, x, y } => {
                let rect = self.effective_er_rect(ctx);
                let factor = if *delta_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                self.zoom_er_at(factor, (*x, *y), rect);
                true
            }
            AppEvent::PointerDown {
                action,
                x,
                y,
                rect,
            } if *action == canvas_action => {
                self.v2.v3.er_diagram.search_input.set_focused(false);
                self.v2.v3.er_diagram.viewport_rect = *rect;

                if let Some(node_count) = self
                    .v2
                    .v3
                    .er_diagram
                    .model
                    .as_ref()
                    .map(|m| m.nodes.len())
                {
                    if let Some(mm) = er_minimap_rect(*rect, node_count) {
                        if mm.contains(*x, *y) {
                            self.jump_er_camera_from_minimap(*x, *y, mm, *rect);
                            return true;
                        }
                    }
                }

                let (wx, wy) = self.er_screen_to_world(*x, *y, *rect);
                if let Some((idx, nx, ny)) = self.hit_er_node_world(wx, wy) {
                    self.v2.v3.er_diagram.selected_node = Some(idx);
                    self.v2.v3.er_diagram.drag_mode = ErDragMode::Node {
                        idx,
                        grab_dx: wx - nx,
                        grab_dy: wy - ny,
                        moved: false,
                    };
                } else {
                    self.v2.v3.er_diagram.drag_mode = ErDragMode::Pan {
                        last_x: *x,
                        last_y: *y,
                        moved: false,
                    };
                }
                true
            }
            AppEvent::PointerDrag {
                action,
                x,
                y,
                rect,
                ..
            } if *action == canvas_action => {
                self.v2.v3.er_diagram.viewport_rect = *rect;
                match self.v2.v3.er_diagram.drag_mode {
                    ErDragMode::Pan { last_x, last_y, .. } => {
                        self.v2.v3.er_diagram.pan_x += *x - last_x;
                        self.v2.v3.er_diagram.pan_y += *y - last_y;
                        self.v2.v3.er_diagram.drag_mode = ErDragMode::Pan {
                            last_x: *x,
                            last_y: *y,
                            moved: true,
                        };
                    }
                    ErDragMode::Node {
                        idx,
                        grab_dx,
                        grab_dy,
                        ..
                    } => {
                        let (wx, wy) = self.er_screen_to_world(*x, *y, *rect);
                        let mut new_x = wx - grab_dx;
                        let mut new_y = wy - grab_dy;
                        if self.v2.v3.er_diagram.snap_to_grid {
                            new_x = (new_x / 16.0).round() * 16.0;
                            new_y = (new_y / 16.0).round() * 16.0;
                        }
                        if let Some(ref mut model) = self.v2.v3.er_diagram.model {
                            if let Some(node) = model.nodes.get_mut(idx) {
                                node.x = new_x;
                                node.y = new_y;
                                self.v2
                                    .v3
                                    .er_diagram
                                    .manual_positions
                                    .insert(node.key.clone(), (new_x, new_y));
                            }
                            self.v2.v3.er_diagram.routed_edges = route_er_edges(model);
                        }
                        self.v2.v3.er_diagram.drag_mode = ErDragMode::Node {
                            idx,
                            grab_dx,
                            grab_dy,
                            moved: true,
                        };
                    }
                    ErDragMode::None => {}
                }
                true
            }
            AppEvent::PointerUp { action, .. } if *action == canvas_action => {
                match self.v2.v3.er_diagram.drag_mode {
                    ErDragMode::Node { moved: true, .. } => {
                        self.save_er_manual_layout();
                    }
                    ErDragMode::Pan { moved: false, .. } => {
                        self.v2.v3.er_diagram.selected_node = None;
                    }
                    _ => {}
                }
                self.v2.v3.er_diagram.drag_mode = ErDragMode::None;
                true
            }
            AppEvent::DoubleClick {
                action: Some(action),
                x,
                y,
            } if *action == canvas_action => {
                let rect = self.effective_er_rect(ctx);
                let (wx, wy) = self.er_screen_to_world(*x, *y, rect);
                let hit_key = self
                    .hit_er_node_world(wx, wy)
                    .and_then(|(idx, _, _)| {
                        self.v2
                            .v3
                            .er_diagram
                            .model
                            .as_ref()
                            .and_then(|m| m.nodes.get(idx))
                            .map(|n| n.key.clone())
                    });
                if let Some(key) = hit_key {
                    let expanded = &mut self.v2.v3.er_diagram.expanded_keys;
                    if !expanded.remove(&key) {
                        expanded.insert(key);
                    }
                    self.rebuild_er_model();
                }
                true
            }
            _ => false,
        }
    }

    fn effective_er_rect(&self, ctx: &UiContext) -> Rect {
        if self.v2.v3.er_diagram.viewport_rect.w > 40.0
            && self.v2.v3.er_diagram.viewport_rect.h > 40.0
        {
            return self.v2.v3.er_diagram.viewport_rect;
        }
        let (vw, vh) = self.er_viewport_size(ctx);
        Rect::new(24.0, 120.0, vw, vh)
    }

    fn er_screen_to_world(&self, sx: f32, sy: f32, rect: Rect) -> (f32, f32) {
        let er = &self.v2.v3.er_diagram;
        let z = er.zoom.max(0.05);
        ((sx - rect.x - er.pan_x) / z, (sy - rect.y - er.pan_y) / z)
    }

    fn hit_er_node_world(&self, wx: f32, wy: f32) -> Option<(usize, f32, f32)> {
        let model = self.v2.v3.er_diagram.model.as_ref()?;
        for (idx, n) in model.nodes.iter().enumerate().rev() {
            if wx >= n.x && wx <= n.x + n.w && wy >= n.y && wy <= n.y + n.h {
                return Some((idx, n.x, n.y));
            }
        }
        None
    }

    fn jump_er_camera_from_minimap(&mut self, sx: f32, sy: f32, mm: Rect, viewport: Rect) {
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            return;
        };
        let (bx, by, bw, bh) =
            er_content_bounds(model, &self.v2.v3.er_diagram.routed_edges, 20.0);
        let rel_x = ((sx - mm.x) / mm.w.max(1.0)).clamp(0.0, 1.0);
        let rel_y = ((sy - mm.y) / mm.h.max(1.0)).clamp(0.0, 1.0);
        let wx = bx + rel_x * bw;
        let wy = by + rel_y * bh;
        let er = &mut self.v2.v3.er_diagram;
        er.pan_x = viewport.w * 0.5 - wx * er.zoom;
        er.pan_y = viewport.h * 0.5 - wy * er.zoom;
    }

    fn current_er_export_theme(&self, ctx: &UiContext) -> ErExportTheme {
        if ctx.theme.is_dark {
            ErExportTheme::Dark
        } else {
            ErExportTheme::Light
        }
    }

    pub fn export_er_svg(&mut self, ctx: &UiContext) {
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            self.notice = Some(NoticeBanner {
                message: "Open ER Diagram first to export SVG.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let default_name = format!("{}_erd.svg", sanitize_filename(&self.active_db));
        let Some(path) = ctx.save_file_dialog(&default_name, "SVG Image", &["svg"]) else {
            return;
        };
        let theme = self.current_er_export_theme(ctx);
        match export_erd_svg_file(model, theme, &path) {
            Ok(()) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported ERD SVG -> {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("SVG export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub fn export_er_png(&mut self, ctx: &UiContext) {
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            self.notice = Some(NoticeBanner {
                message: "Open ER Diagram first to export PNG.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let default_name = format!("{}_erd.png", sanitize_filename(&self.active_db));
        let Some(path) = ctx.save_file_dialog(&default_name, "PNG Image", &["png"]) else {
            return;
        };
        let theme = self.current_er_export_theme(ctx);
        match export_erd_png_file(model, theme, 2.0, &path) {
            Ok((w, h)) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported ERD PNG ({w}x{h}) -> {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("PNG export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub fn export_er_pdf(&mut self, ctx: &UiContext) {
        let Some(ref model) = self.v2.v3.er_diagram.model else {
            self.notice = Some(NoticeBanner {
                message: "Open ER Diagram first to export PDF.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let default_name = format!("{}_erd.pdf", sanitize_filename(&self.active_db));
        let Some(path) = ctx.save_file_dialog(&default_name, "PDF Document", &["pdf"]) else {
            return;
        };
        match export_erd_pdf_file(model, ErExportTheme::Print, &path) {
            Ok(()) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported ERD PDF -> {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("PDF export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub fn copy_er_mermaid(&mut self) {
        let mmd = self.v2.v3.er_diagram.mermaid.clone();
        if mmd.is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Open ER Diagram first to generate Mermaid.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        let _ = zero_ui::clipboard::set_text(&mmd);
        self.notice = Some(NoticeBanner {
            message: format!("Copied Mermaid ERD ({} chars).", mmd.len()),
            tone: StatusTone::Success,
        });
    }

    pub fn jump_to_fk_row(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = current_tab_result_set(tab) else {
            self.notice = Some(NoticeBanner {
                message: "Select a cell in a tabular result set first.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let (row_idx_u64, col_idx) = tab
            .selected_cell
            .unwrap_or((tab.selected_row.unwrap_or(0), 0));
        let Ok(row_idx) = usize::try_from(row_idx_u64) else {
            return;
        };
        let Some(col) = rs.columns.get(col_idx) else {
            return;
        };
        if rs.is_null(row_idx, col_idx) {
            self.notice = Some(NoticeBanner {
                message: "Selected FK cell is NULL.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let val = rs.format_cell_single_line(row_idx, col_idx, 200);
        let is_num = matches!(col.col_type, ColumnType::Int64 | ColumnType::Float64);
        let col_name = col.name.clone();
        let last_sql_lower = tab.last_executed_sql.to_ascii_lowercase();

        if self.v2.v3.er_diagram.tables.is_empty() && !self.engine.has_worker() {
            let tables = self.engine.load_demo_er_schema_sync();
            self.on_er_schema_loaded(Ok(tables));
        }

        let fk = self.resolve_fk_for_column(&col_name, &last_sql_lower);
        let Some(fk) = fk else {
            self.notice = Some(NoticeBanner {
                message: format!("No FK metadata mapped for column '{col_name}'."),
                tone: StatusTone::Info,
            });
            return;
        };

        let mssql = self.active_db_kind == DbKind::Mssql;
        let sql = build_fk_jump_sql(&fk, &val, is_num, mssql);
        let title = format!("FK -> {}", fk.ref_table);
        self.tabs.push(QueryTabState::new(title, sql));
        self.active_tab = self.tabs.len().saturating_sub(1);
        self.trigger_run_query();
    }

    fn resolve_fk_for_column(
        &self,
        col_name: &str,
        sql_lower: &str,
    ) -> Option<TableForeignKeyInfo> {
        if let Some(ref schema) = self.drawer.table_schema {
            if let Some(fk) = schema
                .foreign_keys
                .iter()
                .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            {
                return Some(fk.clone());
            }
        }
        if let Some(tbl) = self
            .v2
            .v3
            .er_diagram
            .tables
            .iter()
            .find(|t| {
                sql_lower.contains(&t.name.to_ascii_lowercase())
                    && t.foreign_keys
                        .iter()
                        .any(|fk| fk.column.eq_ignore_ascii_case(col_name))
            })
        {
            if let Some(fk) = tbl
                .foreign_keys
                .iter()
                .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            {
                return Some(fk.clone());
            }
        }
        self.v2
            .v3
            .er_diagram
            .tables
            .iter()
            .flat_map(|t| t.foreign_keys.iter())
            .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            .cloned()
    }

    pub fn open_codegen_modal(&mut self, from_result: bool) {
        self.v2.v3.codegen.from_result = from_result;
        self.overlay = ActiveOverlay::CodegenModal;
        self.regenerate_codegen();
    }

    pub fn select_codegen_lang(&mut self, lang: ModelLang) {
        self.v2.v3.codegen.lang = lang;
        self.regenerate_codegen();
    }

    pub fn regenerate_codegen(&mut self) {
        let lang = self.v2.v3.codegen.lang;
        if self.v2.v3.codegen.from_result {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                if let Some(rs) = current_tab_result_set(tab) {
                    self.v2.v3.codegen.code =
                        generate_model_from_result_set("QueryRow", rs, lang);
                    return;
                }
            }
        }
        if let Some(ref schema) = self.drawer.table_schema {
            self.v2.v3.codegen.code = generate_model_from_table(schema, lang);
            return;
        }
        if !self.engine.has_worker() {
            if self.v2.v3.er_diagram.tables.is_empty() {
                let tables = self.engine.load_demo_er_schema_sync();
                self.on_er_schema_loaded(Ok(tables));
            }
            if let Some(tbl) = self.v2.v3.er_diagram.tables.first() {
                self.v2.v3.codegen.code = generate_model_from_table(tbl, lang);
                return;
            }
        }
        if let Some(tab) = self.tabs.get(self.active_tab) {
            if let Some(rs) = current_tab_result_set(tab) {
                self.v2.v3.codegen.code = generate_model_from_result_set("QueryRow", rs, lang);
                return;
            }
        }
        self.v2.v3.codegen.code = "// Inspect a table or run a query first.".into();
    }

    pub fn copy_generated_model(&mut self) {
        let code = self.v2.v3.codegen.code.clone();
        let _ = zero_ui::clipboard::set_text(&code);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {} model ({} chars).", self.v2.v3.codegen.lang.label(), code.len()),
            tone: StatusTone::Success,
        });
    }
}

fn sanitize_filename(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "database".into()
    } else {
        clean
    }
}
