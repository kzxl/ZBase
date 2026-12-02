use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::ErDiagramModel;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_empty_state,
    z_error_state, z_skeleton_rows, z_status_pill, Element, StatusTone, UiContext, ZTheme,
};

pub fn view_er_diagram_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::ErDiagramModal) {
        return box_el();
    }
    let v3 = app.tr_v3();

    let body = if app.v2.v3.er_diagram.loading {
        z_skeleton_rows(6, t)
    } else if let Some(ref err) = app.v2.v3.er_diagram.error {
        z_error_state(
            v3.er_diagram,
            err,
            Some(("Retry", AppCommand::OpenErDiagramModal.to_id())),
            t,
        )
    } else if let Some(ref model) = app.v2.v3.er_diagram.model {
        if model.nodes.is_empty() {
            z_empty_state(v3.er_diagram, "No inspected tables in current database.", None, t)
        } else {
            render_er_canvas(model, t)
        }
    } else {
        z_empty_state(v3.er_diagram, "No schema loaded.", None, t)
    };

    let modal = col()
        .w(880.0)
        .h(560.0)
        .p(16.0)
        .gap(10.0)
        .rounded(12.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text(v3.er_diagram).font_size(14.5).bold().color(t.text_primary))
                .child(spacer())
                .child(z_button_primary(
                    v3.copy_mermaid,
                    AppCommand::CopyErMermaid.to_id(),
                    t,
                ))
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(body);

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(48.0))
        .child(modal)
}

fn render_er_canvas(model: &ErDiagramModel, t: &ZTheme) -> Element {
    let edges_paint = model.edges.clone();
    let node_rects: Vec<(f32, f32, f32, f32)> = model
        .nodes
        .iter()
        .map(|n| (n.x, n.y, n.w, n.h))
        .collect();
    let edge_color = t.primary_accent;

    let lines_layer = box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .w(model.canvas_w)
        .h(model.canvas_h)
        .custom_paint(move |p| {
            for edge in &edges_paint {
                let (Some(&(fx, fy, fw, fh)), Some(&(tx, ty, tw, th))) =
                    (node_rects.get(edge.from_idx), node_rects.get(edge.to_idx))
                else {
                    continue;
                };
                let p1 = if fx + fw < tx {
                    (fx + fw, fy + fh * 0.5)
                } else {
                    (fx, fy + fh * 0.5)
                };
                let p2 = if tx + tw < fx {
                    (tx + tw, ty + th * 0.5)
                } else {
                    (tx, ty + th * 0.5)
                };
                let mid_x = (p1.0 + p2.0) * 0.5;
                p.line(p1, (mid_x, p1.1), 1.8, edge_color);
                p.line((mid_x, p1.1), (mid_x, p2.1), 1.8, edge_color);
                p.line((mid_x, p2.1), p2, 1.8, edge_color);
                p.circle_fill(p1, 3.0, edge_color);
                p.circle_fill(p2, 4.0, edge_color);
            }
        });

    let mut stage = box_el()
        .w(model.canvas_w)
        .h(model.canvas_h)
        .bg(t.bg_input)
        .rounded(8.0)
        .border(1.0, t.border_subtle)
        .clip()
        .child(lines_layer);

    for node in &model.nodes {
        let mut card = col()
            .absolute()
            .left(node.x)
            .top(node.y)
            .w(node.w)
            .h(node.h)
            .rounded(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .clip()
            .child(
                row()
                    .w_full()
                    .h(26.0)
                    .px(8.0)
                    .bg(t.selection_bg)
                    .border_bottom(1.0, t.border_subtle)
                    .items_center()
                    .child(
                        text(&node.title)
                            .font_size(11.5)
                            .bold()
                            .mono()
                            .truncate()
                            .color(t.primary_accent),
                    ),
            );
        for (cname, ctype, is_pk, is_fk) in &node.columns {
            let tag = if *is_pk {
                Some(("PK", StatusTone::Warning))
            } else if *is_fk {
                Some(("FK", StatusTone::Info))
            } else {
                None
            };
            let mut r = row().w_full().h(17.0).px(8.0).gap(4.0).items_center();
            if let Some((lbl, tone)) = tag {
                r = r.child(box_el().no_shrink().child(z_status_pill(lbl, tone, t)));
            }
            r = r
                .child(
                    text(cname)
                        .font_size(10.5)
                        .mono()
                        .flex_1()
                        .min_w(0.0)
                        .truncate()
                        .color(t.text_primary),
                )
                .child(
                    text(ctype)
                        .font_size(9.5)
                        .mono()
                        .no_shrink()
                        .color(t.text_muted),
                );
            card = card.child(r);
        }
        stage = stage.child(card);
    }

    let mut legend = row().w_full().gap(8.0).items_center().clip();
    for edge in model.edges.iter().take(6) {
        let from_t = model.nodes.get(edge.from_idx).map(|n| n.title.as_str()).unwrap_or("?");
        let to_t = model.nodes.get(edge.to_idx).map(|n| n.title.as_str()).unwrap_or("?");
        legend = legend.child(z_status_pill(
            &format!("{from_t} -> {to_t} ({})", edge.label),
            StatusTone::Info,
            t,
        ));
    }

    col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .gap(8.0)
        .child(col().w_full().flex_1().min_h(0.0).clip().child(stage))
        .when(!model.edges.is_empty(), |c| c.child(legend))
}
