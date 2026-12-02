use crate::app::command::AppCommand;
use crate::app::grid_ops::{MAX_COL_W, MIN_COL_W};
use crate::app::state::{QueryExecState, ResultTabView};
use crate::app::ZBaseApp;
use zbase_core::{ColumnData, ColumnSchema, ColumnType, QueryOutput, ResultSet};
use zero_ui::{run_headless_smoke_test, Rect, StatusTone, UiContext, ZTheme};

fn wide_sample_output() -> QueryOutput {
    let mut columns = Vec::new();
    let mut data = Vec::new();
    for c in 0..12usize {
        if c == 0 {
            columns.push(ColumnSchema {
                name: "CacheId".into(),
                col_type: ColumnType::Int64,
            });
            data.push(ColumnData::Int64(vec![Some(3), Some(4), Some(7)]));
        } else if c == 3 {
            columns.push(ColumnSchema {
                name: "CachedResponse".into(),
                col_type: ColumnType::Text,
            });
            data.push(ColumnData::Text(vec![
                Some("Line 1\r\nLine 2\tAxit sunfuric là hợp chất vô cơ mạnh".into()),
                None,
                Some("Short OK".into()),
            ]));
        } else {
            columns.push(ColumnSchema {
                name: format!("Col_{c:02}"),
                col_type: ColumnType::Text,
            });
            data.push(ColumnData::Text(vec![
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
    let (s0, e0) = app.visible_col_range(rs, &app.tabs[0], 1100.0, false);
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
