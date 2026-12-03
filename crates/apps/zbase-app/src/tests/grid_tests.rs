use crate::app::command::AppCommand;
use crate::app::grid_ops::{MAX_COL_W, MIN_COL_W};
use crate::app::state::{ExplorerItem, QueryExecState, ResultTabView};
use crate::app::ZBaseApp;
use zbase_core::{CatalogNode, CatalogNodeKind, ColumnData, ColumnSchema, ColumnType, QueryOutput, ResultSet};
use zero_ui::{
    run_headless_smoke_test, DrawList, Rect, StatusTone, TextMeasurer, TextOverflow, UiContext,
    UiTree, ZApplication, ZTheme,
};

fn wide_sample_output() -> QueryOutput {
    let mut columns = Vec::new();
    let mut data = Vec::new();
    for c in 0..12usize {
        if c == 0 {
            columns.push(ColumnSchema {
                name: "CacheId".into(),
                col_type: ColumnType::Int64,
            });
            data.push(ColumnData::from_i64(vec![Some(3), Some(4), Some(7)]));
        } else if c == 3 {
            columns.push(ColumnSchema {
                name: "CachedResponse".into(),
                col_type: ColumnType::Text,
            });
            data.push(ColumnData::from_text(vec![
                Some("Line 1\r\nLine 2\tAxit sunfuric là hợp chất vô cơ mạnh".into()),
                None,
                Some("Short OK".into()),
            ]));
        } else {
            columns.push(ColumnSchema {
                name: format!("Col_{c:02}"),
                col_type: ColumnType::Text,
            });
            data.push(ColumnData::from_text(vec![
                Some(format!("2026-11-18 16:56:2{c}.123")),
                None,
                Some(format!("Val_{c}")),
            ]));
        }
    }
    QueryOutput {
        result_sets: vec![ResultSet { columns, data }],
        messages: Vec::new(),
        affected_rows: 3,
        elapsed_ms: 12,
    }
}

#[test]
fn grid_commands_are_bijective_including_cell_coordinates() {
    let cmds = [
        AppCommand::CopySelectedCell,
        AppCommand::CopySelectedRowWithHeaders,
        AppCommand::ResultHScrollTrack,
        AppCommand::ResultHScrollLeft,
        AppCommand::ResultHScrollRight,
        AppCommand::SelectResultCell(0, 0),
        AppCommand::SelectResultCell(5, 11),
        AppCommand::SelectResultCell(29, 31),
        AppCommand::ResizeResultCol(0),
        AppCommand::ResizeResultCol(14),
    ];
    for cmd in cmds {
        assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
    }
}

#[test]
fn ssms_grid_autofit_resize_hscroll_cell_copy_and_headless_render() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.tabs[0].exec_state = QueryExecState::Ready(wide_sample_output());
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();

    assert_eq!(app.tabs[0].col_widths.len(), 12);
    assert!(app.tabs[0].col_widths[0] >= MIN_COL_W);
    assert!(app.tabs[0].col_widths[3] > app.tabs[0].col_widths[0]);

    // Horizontal scroll clamps cleanly across wide 12-column result set.
    let rs = app.tabs[0].active_result_set().expect("wide rs");
    let (s0, e0) = app.visible_col_range_for_cols(&rs.columns, &app.tabs[0], 1100.0, false);
    assert_eq!(s0, 0);
    assert!(e0 < 12);

    app.dispatch(AppCommand::ResultHScrollRight, &mut ctx);
    assert_eq!(app.tabs[0].scroll_col, 1);
    app.dispatch(AppCommand::ResultHScrollLeft, &mut ctx);
    assert_eq!(app.tabs[0].scroll_col, 0);
    app.dispatch_drag(
        AppCommand::ResultHScrollTrack,
        600.0,
        10.0,
        Rect::new(100.0, 0.0, 500.0, 14.0),
        &ctx,
    );
    assert_eq!(app.tabs[0].scroll_col, 11);
    app.tabs[0].scroll_col = 0;

    // Column resize clamps within [MIN_COL_W, MAX_COL_W].
    app.dispatch_drag(
        AppCommand::ResizeResultCol(0),
        10.0,
        100.0,
        Rect::new(0.0, 0.0, 4.0, 26.0),
        &ctx,
    );
    assert_eq!(app.tabs[0].col_widths[0], MIN_COL_W);
    app.dispatch_drag(
        AppCommand::ResizeResultCol(0),
        5000.0,
        100.0,
        Rect::new(0.0, 0.0, 4.0, 26.0),
        &ctx,
    );
    assert_eq!(app.tabs[0].col_widths[0], MAX_COL_W);

    // Selecting cell highlights cell + updates preview + CopyCell/CopyWithHeaders; SelectRow clears cell.
    app.dispatch(AppCommand::SelectResultCell(0, 3), &mut ctx);
    assert_eq!(app.tabs[0].selected_row, Some(0));
    assert_eq!(app.tabs[0].selected_cell, Some((0, 3)));
    app.dispatch(AppCommand::CopySelectedCell, &mut ctx);
    let notice = app.notice.as_ref().expect("copy cell notice");
    assert_eq!(notice.tone, StatusTone::Success);
    assert!(notice.message.contains("Copied cell (R1, CachedResponse)"));

    app.dispatch(AppCommand::CopySelectedRowWithHeaders, &mut ctx);
    let hdr_notice = app.notice.as_ref().expect("copy hdr notice");
    assert_eq!(hdr_notice.tone, StatusTone::Success);
    assert!(hdr_notice.message.contains("with headers"));

    // Headless smoke render with wide table, NULL row, multiline text, and active cell.
    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 30 && quads > 10 && texts > 10);

    app.dispatch(AppCommand::SelectResultRow(1), &mut ctx);
    assert_eq!(app.tabs[0].selected_row, Some(1));
    assert_eq!(app.tabs[0].selected_cell, None);
}

struct WrapMeasurer;

impl TextMeasurer for WrapMeasurer {
    fn measure(
        &mut self,
        txt: &str,
        font_size: f32,
        _bold: bool,
        _mono: bool,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        let char_w = (font_size * 0.62).max(5.5);
        let line_h = (font_size * 1.35).ceil();
        let raw_w = (txt.chars().count() as f32 * char_w).max(char_w);
        match max_width {
            Some(mw) if raw_w > mw && mw > 4.0 => {
                let lines = (raw_w / mw).ceil();
                (mw, lines * line_h)
            }
            _ => (raw_w, line_h),
        }
    }
}

#[test]
fn sidebar_long_table_names_stay_inside_list_and_never_overlap_scrollbar() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    ctx.window_size = (1280.0, 720.0);
    app.bootstrap(&mut ctx);

    let mut nodes = vec![CatalogNode {
        id: "folder:tables".into(),
        parent_id: None,
        label: "Tables".into(),
        kind: CatalogNodeKind::Folder,
        badge: None,
        has_children: true,
    }];
    for i in 0..30usize {
        let label = if i % 2 == 0 {
            "tbAST_Equipment".to_string()
        } else {
            format!("tbAST_Equipment_Maintenance_Detail_VeryLongName_{i:02}")
        };
        nodes.push(CatalogNode {
            id: format!("tbl:{i}"),
            parent_id: Some("folder:tables".into()),
            label,
            kind: CatalogNodeKind::Table,
            badge: Some("dbo".into()),
            has_children: false,
        });
    }
    app.rebuild_explorer_nodes(&nodes);

    let mut tree = UiTree::new();
    let mut measurer = WrapMeasurer;
    tree.build_and_layout(app.view(&ctx), 1280.0, 720.0, &mut measurer);
    let mut dl = DrawList::default();
    tree.collect_draw_list(Rect::new(0.0, 0.0, 1280.0, 720.0), None, false, &mut dl);

    let scroll_track = tree
        .action_rect(AppCommand::ExplorerScrollTrack.to_id())
        .expect("explorer scrollbar track present");

    let table_labels: Vec<_> = dl
        .texts
        .iter()
        .filter(|t| t.text.starts_with("tbAST_Equipment"))
        .collect();
    assert!(!table_labels.is_empty());
    for lbl in &table_labels {
        assert_eq!(lbl.text_overflow, TextOverflow::Ellipsis);
        assert!(
            lbl.rect.x + lbl.rect.w <= scroll_track.x + 0.5,
            "table label '{}' overlapped scrollbar: right={} track_x={}",
            lbl.text,
            lbl.rect.x + lbl.rect.w,
            scroll_track.x
        );
        assert!(lbl.rect.h <= 17.0, "label wrapped to h={}", lbl.rect.h);
    }

    let t_pills: Vec<_> = dl.texts.iter().filter(|t| t.text == "T").collect();
    assert!(t_pills.len() >= 4);
    let first_x = t_pills[0].rect.x;
    for pill in &t_pills {
        assert!(
            (pill.rect.x - first_x).abs() < 0.5,
            "T pill shifted horizontally: {} vs {first_x}",
            pill.rect.x
        );
    }
    let _ = std::mem::size_of::<ExplorerItem>();
}

#[test]
fn result_grid_long_cells_stay_single_line_and_vertically_aligned() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    ctx.window_size = (1280.0, 720.0);
    app.bootstrap(&mut ctx);

    let out = QueryOutput {
        result_sets: vec![ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "DocId".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "Title".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(10), Some(10)]),
                ColumnData::from_text(vec![
                    Some("short.pdf".into()),
                    Some("MDS.PPE.WI386 v1.4_HDCV_Dam bao chat luong tai lieu kiem tra dai nhieu ky tu.pdf".into()),
                ]),
            ],
        }],
        messages: Vec::new(),
        affected_rows: 2,
        elapsed_ms: 5,
    };
    app.tabs[0].exec_state = QueryExecState::Ready(out);
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();
    app.tabs[0].col_widths = vec![64.0, 210.0];

    let mut tree = UiTree::new();
    let mut measurer = WrapMeasurer;
    tree.build_and_layout(app.view(&ctx), 1280.0, 720.0, &mut measurer);
    let mut dl = DrawList::default();
    tree.collect_draw_list(Rect::new(0.0, 0.0, 1280.0, 720.0), None, false, &mut dl);

    let r0 = dl
        .texts
        .iter()
        .find(|t| t.text == "short.pdf")
        .expect("row 0 cell");
    let r1 = dl
        .texts
        .iter()
        .find(|t| t.text.starts_with("MDS.PPE.WI386"))
        .expect("row 1 cell");

    assert!((r0.rect.h - 16.0).abs() < 0.5, "row 0 height {}", r0.rect.h);
    assert!((r1.rect.h - 16.0).abs() < 0.5, "row 1 height {}", r1.rect.h);
    let dy = r1.rect.y - r0.rect.y;
    assert!(
        (dy - 24.0).abs() < 0.5,
        "long cell misaligned vertically: expected dy=24.0, got {dy} (r0.y={}, r1.y={})",
        r0.rect.y,
        r1.rect.y
    );
}

#[test]
fn select_result_row_beyond_1000_maps_visible_row_without_action_id_collision() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let total_rows = 2_500usize;
    let ids: Vec<Option<i64>> = (0..total_rows as i64).map(Some).collect();
    let labels: Vec<Option<String>> = (0..total_rows).map(|i| Some(format!("Row-{i:04}"))).collect();
    let out = QueryOutput {
        result_sets: vec![ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "Id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "Label".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![ColumnData::from_i64(ids), ColumnData::from_text(labels)],
        }],
        messages: Vec::new(),
        affected_rows: total_rows as u64,
        elapsed_ms: 1,
    };

    app.tabs[0].exec_state = QueryExecState::Ready(out);
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();
    app.tabs[0].scroll_row = 2_050;

    let cmd = AppCommand::SelectResultRow(3);
    assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
    app.dispatch(cmd, &mut ctx);
    assert_eq!(app.tabs[0].selected_row, Some(2_053));
    assert_eq!(app.tabs[0].selected_cell, None);
}

#[test]
fn quick_stats_cache_updates_on_cell_select_and_filter_without_per_frame_rescan() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let out = QueryOutput {
        result_sets: vec![ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "Region".into(),
                    col_type: ColumnType::Text,
                },
                ColumnSchema {
                    name: "Amount".into(),
                    col_type: ColumnType::Float64,
                },
            ],
            data: vec![
                ColumnData::from_text(vec![
                    Some("HN".into()),
                    Some("HCM".into()),
                    Some("HN".into()),
                    None,
                ]),
                ColumnData::from_f64(vec![Some(10.0), Some(20.0), Some(30.0), None]),
            ],
        }],
        messages: Vec::new(),
        affected_rows: 4,
        elapsed_ms: 1,
    };

    app.tabs[0].exec_state = QueryExecState::Ready(out);
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();

    app.dispatch(AppCommand::SelectResultCell(0, 1), &mut ctx);
    let (cached_col, stats_opt) = app.tabs[0]
        .cached_quick_stats
        .clone()
        .expect("cached quick stats populated");
    assert_eq!(cached_col, 1);
    let stats = stats_opt.expect("stats present");
    assert_eq!(stats.count, 3);
    assert_eq!(stats.null_count, 1);
    assert_eq!(stats.sum, Some(60.0));

    app.tabs[0].grid_filter.value = "hn".into();
    app.tabs[0].rebuild_grid_view_indices();
    let (cached_col2, stats_opt2) = app.tabs[0]
        .cached_quick_stats
        .clone()
        .expect("cached quick stats refreshed after filter");
    assert_eq!(cached_col2, 1);
    let stats2 = stats_opt2.expect("filtered stats present");
    assert_eq!(stats2.count, 2);
    assert_eq!(stats2.null_count, 0);
    assert_eq!(stats2.sum, Some(40.0));
}

#[test]
fn zero_alloc_filter_matches_numeric_null_and_utf8_text() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let out = QueryOutput {
        result_sets: vec![ResultSet {
            columns: vec![
                ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "Price".into(), col_type: ColumnType::Float64 },
                ColumnSchema { name: "Active".into(), col_type: ColumnType::Bool },
                ColumnSchema { name: "Note".into(), col_type: ColumnType::Text },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(1024), None, Some(7)]),
                ColumnData::from_f64(vec![Some(12.345), Some(99.0), None]),
                ColumnData::from_bool(vec![Some(true), Some(false), None]),
                ColumnData::from_text(vec![
                    Some("Hóa đơn tháng 12".into()),
                    Some("Khác".into()),
                    Some("Alpha\nBeta".into()),
                ]),
            ],
        }],
        messages: Vec::new(),
        affected_rows: 3,
        elapsed_ms: 1,
    };

    app.tabs[0].exec_state = QueryExecState::Ready(out);
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();

    app.tabs[0].grid_filter.value = "12.3450".into();
    app.tabs[0].rebuild_grid_view_indices();
    assert_eq!(app.tabs[0].filtered_indices.as_deref(), Some(&[0][..]));

    app.tabs[0].grid_filter.value = "hóa đơn".into();
    app.tabs[0].rebuild_grid_view_indices();
    assert_eq!(app.tabs[0].filtered_indices.as_deref(), Some(&[0][..]));

    app.tabs[0].grid_filter.value = "alpha beta".into();
    app.tabs[0].rebuild_grid_view_indices();
    assert_eq!(app.tabs[0].filtered_indices.as_deref(), Some(&[2][..]));

    app.tabs[0].grid_filter.value = "NULL".into();
    app.tabs[0].rebuild_grid_view_indices();
    assert_eq!(app.tabs[0].filtered_indices.as_deref(), Some(&[1, 2][..]));
}

#[test]
fn virtual_grid_10m_rows_f64_scroll_goto_dynamic_gutter_and_selection() {
    use std::sync::{Arc, Mutex};
    use zbase_core::{DbKind, RemotePagedStore, RemoteTableSpec, VirtualGridSource};
    use zero_ui::{AppEvent, KeyCode};

    assert!(crate::app::grid_ops::dynamic_gutter_width(10_000_000) >= 84.0);

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let cols = vec![
        ColumnSchema {
            name: "id".into(),
            col_type: ColumnType::Int64,
        },
        ColumnSchema {
            name: "label".into(),
            col_type: ColumnType::Text,
        },
    ];
    let first_page = ResultSet {
        columns: cols.clone(),
        data: vec![
            ColumnData::from_i64(vec![Some(1), Some(2)]),
            ColumnData::from_text(vec![Some("alpha".into()), Some("beta".into())]),
        ],
    };
    let spec = RemoteTableSpec {
        schema: "dbo".into(),
        table: "big_ledger".into(),
        db_kind: DbKind::Mssql,
        pk_columns: vec!["id".into()],
    };
    let store = RemotePagedStore::new(spec, cols, 10_000_000, Some(first_page));
    let source = VirtualGridSource::RemotePaged(Arc::new(Mutex::new(store)));
    app.apply_virtual_table_opened(0, source);
    assert_eq!(app.active_row_count_u64(), 10_000_000);

    // f64 scrollbar drag near the bottom of 10M rows reaches >9.9M without f32 ULP quantization.
    app.dispatch_drag(
        AppCommand::ResultScrollTrack,
        5.0,
        396.0,
        Rect::new(0.0, 0.0, 10.0, 400.0),
        &ctx,
    );
    assert!(
        app.tabs[0].scroll_row > 9_800_000,
        "expected scroll_row near bottom, got {}",
        app.tabs[0].scroll_row
    );

    // Ctrl+G Go-to-Row jumps to exact 1-based row with comma formatting.
    app.dispatch(AppCommand::ToggleGoToRow, &mut ctx);
    assert!(app.tabs[0].go_to_row_open);
    app.update(AppEvent::TextInput("9,999,980".into()), &mut ctx);
    app.update(AppEvent::KeyPress(KeyCode::Enter), &mut ctx);
    assert!(!app.tabs[0].go_to_row_open);
    assert_eq!(app.tabs[0].selected_row, Some(9_999_979));

    // Clicking visible row 3 when scrolled to 9_999_970 selects exact u64 row 9_999_973.
    app.tabs[0].scroll_row = 9_999_970;
    app.dispatch(AppCommand::SelectResultRow(3), &mut ctx);
    assert_eq!(app.tabs[0].selected_row, Some(9_999_973));

    // Render full workspace UI while scrolled near 10M with skeleton placeholders for unloaded page.
    let (nodes, quads, texts, _) = zero_ui::run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20 && quads > 5 && texts > 5);
}
