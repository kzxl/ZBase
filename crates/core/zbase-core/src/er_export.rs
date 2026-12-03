use crate::er_diagram::{
    route_er_edges, ErDiagramModel, PortSide, RoutedErEdge, ER_HEADER_HEIGHT, ER_ROW_HEIGHT,
};
use crate::error::DbError;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErExportTheme {
    #[default]
    Dark,
    Light,
    Print,
}

#[derive(Debug, Clone, Copy)]
pub struct ErPalette {
    pub bg: [u8; 3],
    pub grid_dot: [u8; 3],
    pub show_grid: bool,
    pub card_bg: [u8; 3],
    pub card_header_bg: [u8; 3],
    pub card_border: [u8; 3],
    pub title_fg: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_muted: [u8; 3],
    pub edge: [u8; 3],
    pub pk_bg: [u8; 3],
    pub pk_fg: [u8; 3],
    pub fk_bg: [u8; 3],
    pub fk_fg: [u8; 3],
}

pub const fn er_palette(theme: ErExportTheme) -> ErPalette {
    match theme {
        ErExportTheme::Dark => ErPalette {
            bg: [13, 17, 23],
            grid_dot: [38, 46, 58],
            show_grid: true,
            card_bg: [22, 27, 34],
            card_header_bg: [26, 54, 78],
            card_border: [48, 54, 61],
            title_fg: [56, 189, 248],
            text_primary: [230, 237, 243],
            text_muted: [139, 148, 158],
            edge: [56, 189, 248],
            pk_bg: [120, 74, 18],
            pk_fg: [251, 191, 36],
            fk_bg: [16, 74, 112],
            fk_fg: [56, 189, 248],
        },
        ErExportTheme::Light => ErPalette {
            bg: [248, 250, 252],
            grid_dot: [203, 213, 225],
            show_grid: true,
            card_bg: [255, 255, 255],
            card_header_bg: [224, 242, 254],
            card_border: [203, 213, 225],
            title_fg: [3, 105, 161],
            text_primary: [15, 23, 42],
            text_muted: [100, 116, 139],
            edge: [2, 132, 199],
            pk_bg: [254, 243, 199],
            pk_fg: [180, 83, 9],
            fk_bg: [224, 242, 254],
            fk_fg: [3, 105, 161],
        },
        ErExportTheme::Print => ErPalette {
            bg: [255, 255, 255],
            grid_dot: [226, 232, 240],
            show_grid: false,
            card_bg: [255, 255, 255],
            card_header_bg: [241, 245, 249],
            card_border: [100, 116, 139],
            title_fg: [15, 23, 42],
            text_primary: [15, 23, 42],
            text_muted: [71, 85, 105],
            edge: [30, 64, 175],
            pk_bg: [254, 243, 199],
            pk_fg: [146, 64, 14],
            fk_bg: [219, 234, 254],
            fk_fg: [30, 64, 175],
        },
    }
}

/// Computes `(min_x, min_y, width, height)` covering all nodes and routed edges plus `pad`.
pub fn er_content_bounds(
    model: &ErDiagramModel,
    routed: &[RoutedErEdge],
    pad: f32,
) -> (f32, f32, f32, f32) {
    if model.nodes.is_empty() {
        return (0.0, 0.0, 640.0, 360.0);
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for n in &model.nodes {
        min_x = min_x.min(n.x);
        min_y = min_y.min(n.y);
        max_x = max_x.max(n.x + n.w);
        max_y = max_y.max(n.y + n.h);
    }
    for e in routed {
        for &(px, py) in &e.points {
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
        }
    }
    let bx = min_x - pad;
    let by = min_y - pad;
    let bw = (max_x - min_x + pad * 2.0).max(320.0);
    let bh = (max_y - min_y + pad * 2.0).max(200.0);
    (bx, by, bw, bh)
}

pub type LineSeg = ((f32, f32), (f32, f32));

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrowsFootGeometry {
    pub origin_dot: (f32, f32),
    pub foot: [LineSeg; 3],
    pub bar: LineSeg,
}

/// Computes `(origin_dot, foot, bar)` in the same coordinate space as `edge.points`.
pub fn crows_foot_geometry(edge: &RoutedErEdge) -> Option<CrowsFootGeometry> {
    let p_from = *edge.points.first()?;
    let p_to = *edge.points.last()?;

    let dir_from = match edge.from_side {
        PortSide::Right => 1.0f32,
        PortSide::Left => -1.0f32,
    };
    let dir_to = match edge.to_side {
        PortSide::Right => 1.0f32,
        PortSide::Left => -1.0f32,
    };

    // Crow's foot (N) on FK/from side: three rays fanning from `(p_from.x + dir*10, p_from.y)` back to card edge.
    let stem = (p_from.0 + dir_from * 10.0, p_from.1);
    let foot = [
        (stem, (p_from.0, p_from.1 - 4.5)),
        (stem, p_from),
        (stem, (p_from.0, p_from.1 + 4.5)),
    ];

    // One bar (`|`) on PK/to side.
    let bar_x = p_to.0 + dir_to * 8.0;
    let bar = ((bar_x, p_to.1 - 5.0), (bar_x, p_to.1 + 5.0));
    let origin_dot = (p_from.0 + dir_from * 10.0, p_from.1);

    Some(CrowsFootGeometry {
        origin_dot,
        foot,
        bar,
    })
}

pub fn export_erd_svg(model: &ErDiagramModel, theme: ErExportTheme) -> String {
    let pal = er_palette(theme);
    let routed = route_er_edges(model);
    let (bx, by, bw, bh) = er_content_bounds(model, &routed, 24.0);

    let bg_hex = rgb_hex(pal.bg);
    let grid_hex = rgb_hex(pal.grid_dot);
    let card_bg = rgb_hex(pal.card_bg);
    let hdr_bg = rgb_hex(pal.card_header_bg);
    let border_hex = rgb_hex(pal.card_border);
    let title_hex = rgb_hex(pal.title_fg);
    let text_pri = rgb_hex(pal.text_primary);
    let text_mut = rgb_hex(pal.text_muted);
    let edge_hex = rgb_hex(pal.edge);
    let pk_bg = rgb_hex(pal.pk_bg);
    let pk_fg = rgb_hex(pal.pk_fg);
    let fk_bg = rgb_hex(pal.fk_bg);
    let fk_fg = rgb_hex(pal.fk_fg);

    let mut svg = String::with_capacity(4096 + model.nodes.len() * 600);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{bw:.0}\" height=\"{bh:.0}\" viewBox=\"0 0 {bw:.1} {bh:.1}\">"
    );
    if pal.show_grid {
        let _ = writeln!(
            svg,
            "  <defs><pattern id=\"erd-grid\" width=\"24\" height=\"24\" patternUnits=\"userSpaceOnUse\"><circle cx=\"12\" cy=\"12\" r=\"1\" fill=\"{grid_hex}\"/></pattern></defs>"
        );
    }
    let _ = writeln!(svg, "  <rect width=\"100%\" height=\"100%\" fill=\"{bg_hex}\"/>");
    if pal.show_grid {
        let _ = writeln!(svg, "  <rect width=\"100%\" height=\"100%\" fill=\"url(#erd-grid)\"/>");
    }

    // 1. Orthogonal FK edges underneath cards.
    svg.push_str("  <g fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for edge in &routed {
        let mut pts = String::new();
        for (i, &(px, py)) in edge.points.iter().enumerate() {
            if i > 0 {
                pts.push(' ');
            }
            let _ = write!(pts, "{:.1},{:.1}", px - bx, py - by);
        }
        let _ = writeln!(
            svg,
            "    <polyline points=\"{pts}\" stroke=\"{edge_hex}\" stroke-width=\"1.6\"/>"
        );
        if let Some(cf) = crows_foot_geometry(edge) {
            for (a, b) in cf.foot {
                let _ = writeln!(
                    svg,
                    "    <line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{edge_hex}\" stroke-width=\"1.5\"/>",
                    a.0 - bx, a.1 - by, b.0 - bx, b.1 - by
                );
            }
            let _ = writeln!(
                svg,
                "    <line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{edge_hex}\" stroke-width=\"1.8\"/>",
                cf.bar.0 .0 - bx, cf.bar.0 .1 - by, cf.bar.1 .0 - bx, cf.bar.1 .1 - by
            );
            let _ = writeln!(
                svg,
                "    <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"2.6\" fill=\"{edge_hex}\" stroke=\"none\"/>",
                cf.origin_dot.0 - bx, cf.origin_dot.1 - by
            );
        }
    }
    svg.push_str("  </g>\n");

    // 2. Table cards on top.
    svg.push_str("  <g font-family=\"Consolas, 'Cascadia Mono', monospace\">\n");
    for node in &model.nodes {
        let nx = node.x - bx;
        let ny = node.y - by;
        let _ = writeln!(
            svg,
            "    <rect x=\"{nx:.1}\" y=\"{ny:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"6\" fill=\"{card_bg}\" stroke=\"{border_hex}\" stroke-width=\"1\"/>",
            node.w, node.h
        );
        let _ = writeln!(
            svg,
            "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"6\" fill=\"{hdr_bg}\"/>",
            nx + 0.5,
            ny + 0.5,
            node.w - 1.0,
            ER_HEADER_HEIGHT
        );
        let _ = writeln!(
            svg,
            "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"6\" fill=\"{hdr_bg}\"/>",
            nx + 0.5,
            ny + ER_HEADER_HEIGHT - 5.5,
            node.w - 1.0
        );
        let _ = writeln!(
            svg,
            "    <line x1=\"{nx:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{border_hex}\" stroke-width=\"0.8\"/>",
            ny + ER_HEADER_HEIGHT,
            nx + node.w,
            ny + ER_HEADER_HEIGHT
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11.5\" font-weight=\"700\" fill=\"{title_hex}\">{}</text>",
            nx + 8.0,
            ny + 17.0,
            xml_escape(&truncate_chars(&node.title, 26))
        );

        for (ri, (cname, ctype, is_pk, is_fk)) in node.columns.iter().enumerate() {
            let ry = ny + ER_HEADER_HEIGHT + (ri as f32) * ER_ROW_HEIGHT;
            let mut label_x = nx + 8.0;
            if *is_pk || *is_fk {
                let (badge, bbg, bfg) = if *is_pk {
                    ("PK", pk_bg.as_str(), pk_fg.as_str())
                } else {
                    ("FK", fk_bg.as_str(), fk_fg.as_str())
                };
                let _ = writeln!(
                    svg,
                    "    <rect x=\"{label_x:.1}\" y=\"{:.1}\" width=\"20\" height=\"12\" rx=\"3\" fill=\"{bbg}\"/>",
                    ry + 2.5
                );
                let _ = writeln!(
                    svg,
                    "    <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"8.5\" font-weight=\"700\" fill=\"{bfg}\">{badge}</text>",
                    label_x + 4.0,
                    ry + 11.5
                );
                label_x += 24.0;
            }
            let max_name = if *is_pk || *is_fk { 15 } else { 19 };
            let _ = writeln!(
                svg,
                "    <text x=\"{label_x:.1}\" y=\"{:.1}\" font-size=\"10.5\" fill=\"{text_pri}\">{}</text>",
                ry + 12.0,
                xml_escape(&truncate_chars(cname, max_name))
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"9.5\" text-anchor=\"end\" fill=\"{text_mut}\">{}</text>",
                nx + node.w - 8.0,
                ry + 12.0,
                xml_escape(&truncate_chars(ctype, 13))
            );
        }

        if node.total_columns > node.columns.len() {
            let more = node.total_columns - node.columns.len();
            let my = ny + ER_HEADER_HEIGHT + (node.columns.len() as f32) * ER_ROW_HEIGHT + 11.5;
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{my:.1}\" font-size=\"9.5\" fill=\"{text_mut}\">+{more} more columns</text>",
                nx + 8.0
            );
        }
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

pub fn export_erd_svg_file(
    model: &ErDiagramModel,
    theme: ErExportTheme,
    path: &Path,
) -> Result<(), DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let svg = export_erd_svg(model, theme);
    fs::write(path, svg.as_bytes())?;
    Ok(())
}

/// Exports the ER diagram as a standalone vector PDF 1.4 document with searchable/selectable text.
pub fn export_erd_pdf(model: &ErDiagramModel, theme: ErExportTheme) -> Vec<u8> {
    let pal = er_palette(theme);
    let routed = route_er_edges(model);
    let (bx, by, bw, bh) = er_content_bounds(model, &routed, 24.0);
    let page_w = bw;
    let page_h = bh;

    let mut content = String::with_capacity(4096 + model.nodes.len() * 600);
    // Background fill
    let _ = writeln!(
        content,
        "{} rg 0 0 {page_w:.2} {page_h:.2} re f",
        pdf_rgb(pal.bg)
    );

    // Optional dot grid
    if pal.show_grid {
        let _ = writeln!(content, "{} rg", pdf_rgb(pal.grid_dot));
        let mut gx = 12.0f32;
        while gx < page_w {
            let mut gy = 12.0f32;
            while gy < page_h {
                let py = page_h - gy;
                let _ = writeln!(content, "{gx:.2} {py:.2} 1.4 1.4 re f");
                gy += 24.0;
            }
            gx += 24.0;
        }
    }

    // Orthogonal FK edges + Crow's foot
    let _ = writeln!(
        content,
        "1 J 1 j 1.6 w {} RG {} rg",
        pdf_rgb(pal.edge),
        pdf_rgb(pal.edge)
    );
    for edge in &routed {
        if let Some((&first, rest)) = edge.points.split_first() {
            let _ = writeln!(
                content,
                "{:.2} {:.2} m",
                first.0 - bx,
                page_h - (first.1 - by)
            );
            for &(px, py) in rest {
                let _ = writeln!(content, "{:.2} {:.2} l", px - bx, page_h - (py - by));
            }
            content.push_str("S\n");
        }
        if let Some(cf) = crows_foot_geometry(edge) {
            for (a, b) in cf.foot {
                let _ = writeln!(
                    content,
                    "{:.2} {:.2} m {:.2} {:.2} l S",
                    a.0 - bx,
                    page_h - (a.1 - by),
                    b.0 - bx,
                    page_h - (b.1 - by)
                );
            }
            let _ = writeln!(
                content,
                "1.8 w {:.2} {:.2} m {:.2} {:.2} l S 1.6 w",
                cf.bar.0 .0 - bx,
                page_h - (cf.bar.0 .1 - by),
                cf.bar.1 .0 - bx,
                page_h - (cf.bar.1 .1 - by)
            );
            push_pdf_circle(
                &mut content,
                cf.origin_dot.0 - bx,
                page_h - (cf.origin_dot.1 - by),
                2.5,
            );
        }
    }

    // Table cards + text
    for node in &model.nodes {
        let nx = node.x - bx;
        let ny_top = page_h - (node.y - by);
        let ny_bot = ny_top - node.h;

        // Card fill + border
        let _ = writeln!(
            content,
            "{} rg {} RG 1 w",
            pdf_rgb(pal.card_bg),
            pdf_rgb(pal.card_border)
        );
        push_pdf_rounded_rect(&mut content, nx, ny_bot, node.w, node.h, 6.0);
        content.push_str("B\n");

        // Header fill
        let _ = writeln!(content, "{} rg", pdf_rgb(pal.card_header_bg));
        push_pdf_rect(
            &mut content,
            nx + 0.5,
            ny_top - ER_HEADER_HEIGHT,
            node.w - 1.0,
            ER_HEADER_HEIGHT - 0.5,
        );
        content.push_str("f\n");

        // Header divider
        let _ = writeln!(
            content,
            "0.8 w {} RG {:.2} {:.2} m {:.2} {:.2} l S",
            pdf_rgb(pal.card_border),
            nx,
            ny_top - ER_HEADER_HEIGHT,
            nx + node.w,
            ny_top - ER_HEADER_HEIGHT
        );

        // Title text
        let title = pdf_escape(&truncate_chars(&node.title, 26));
        let _ = writeln!(
            content,
            "BT /F2 11 Tf {} rg 1 0 0 1 {:.2} {:.2} Tm ({title}) Tj ET",
            pdf_rgb(pal.title_fg),
            nx + 8.0,
            ny_top - 17.0
        );

        for (ri, (cname, ctype, is_pk, is_fk)) in node.columns.iter().enumerate() {
            let row_top = ny_top - ER_HEADER_HEIGHT - (ri as f32) * ER_ROW_HEIGHT;
            let baseline = row_top - 12.0;
            let mut label_x = nx + 8.0;

            if *is_pk || *is_fk {
                let (badge, bbg, bfg) = if *is_pk {
                    ("PK", pal.pk_bg, pal.pk_fg)
                } else {
                    ("FK", pal.fk_bg, pal.fk_fg)
                };
                let _ = writeln!(content, "{} rg", pdf_rgb(bbg));
                push_pdf_rect(&mut content, label_x, row_top - 14.5, 19.0, 11.5);
                content.push_str("f\n");
                let _ = writeln!(
                    content,
                    "BT /F3 8 Tf {} rg 1 0 0 1 {:.2} {:.2} Tm ({badge}) Tj ET",
                    pdf_rgb(bfg),
                    label_x + 3.5,
                    row_top - 11.5
                );
                label_x += 23.0;
            }

            let max_name = if *is_pk || *is_fk { 15 } else { 19 };
            let cname_esc = pdf_escape(&truncate_chars(cname, max_name));
            let _ = writeln!(
                content,
                "BT /F1 10 Tf {} rg 1 0 0 1 {:.2} {:.2} Tm ({cname_esc}) Tj ET",
                pdf_rgb(pal.text_primary),
                label_x,
                baseline
            );

            let ctype_short = truncate_chars(ctype, 13);
            let type_w = (ctype_short.chars().count() as f32) * 5.4;
            let type_x = (nx + node.w - 8.0 - type_w).max(label_x + 48.0);
            let ctype_esc = pdf_escape(&ctype_short);
            let _ = writeln!(
                content,
                "BT /F1 9 Tf {} rg 1 0 0 1 {type_x:.2} {:.2} Tm ({ctype_esc}) Tj ET",
                pdf_rgb(pal.text_muted),
                baseline
            );
        }

        if node.total_columns > node.columns.len() {
            let more = node.total_columns - node.columns.len();
            let more_y = ny_top - ER_HEADER_HEIGHT - (node.columns.len() as f32) * ER_ROW_HEIGHT - 11.5;
            let _ = writeln!(
                content,
                "BT /F1 9 Tf {} rg 1 0 0 1 {:.2} {more_y:.2} Tm (+{more} more columns) Tj ET",
                pdf_rgb(pal.text_muted),
                nx + 8.0
            );
        }
    }

    assemble_pdf_document(page_w, page_h, content.as_bytes())
}

pub fn export_erd_pdf_file(
    model: &ErDiagramModel,
    theme: ErExportTheme,
    path: &Path,
) -> Result<(), DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let pdf = export_erd_pdf(model, theme);
    fs::write(path, &pdf)?;
    Ok(())
}

fn assemble_pdf_document(page_w: f32, page_h: f32, stream_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(stream_bytes.len() + 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = Vec::with_capacity(8);

    // 1: Catalog
    offsets.push(out.len());
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2: Pages
    offsets.push(out.len());
    out.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    // 3: Page
    offsets.push(out.len());
    let page_obj = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R >> >> /Contents 4 0 R >>\nendobj\n"
    );
    out.extend_from_slice(page_obj.as_bytes());

    // 4: Contents stream
    offsets.push(out.len());
    let stream_hdr = format!("4 0 obj\n<< /Length {} >>\nstream\n", stream_bytes.len());
    out.extend_from_slice(stream_hdr.as_bytes());
    out.extend_from_slice(stream_bytes);
    out.extend_from_slice(b"\nendstream\nendobj\n");

    // 5..7: Standard PDF Type1 fonts
    offsets.push(out.len());
    out.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets.push(out.len());
    out.extend_from_slice(
        b"6 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets.push(out.len());
    out.extend_from_slice(
        b"7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>\nendobj\n",
    );

    let xref_offset = out.len();
    let total_objs = offsets.len() + 1;
    let _ = writeln!(out_str_adapter(&mut out), "xref\n0 {total_objs}");
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets {
        let entry = format!("{off:010} 00000 n \n");
        out.extend_from_slice(entry.as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {total_objs} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    out.extend_from_slice(trailer.as_bytes());
    out
}

struct ByteWriter<'a>(&'a mut Vec<u8>);

impl<'a> std::fmt::Write for ByteWriter<'a> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

#[inline]
fn out_str_adapter(v: &mut Vec<u8>) -> ByteWriter<'_> {
    ByteWriter(v)
}

fn push_pdf_rect(out: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let _ = writeln!(out, "{x:.2} {y:.2} {w:.2} {h:.2} re");
}

fn push_pdf_rounded_rect(out: &mut String, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = r * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    let _ = writeln!(out, "{:.2} {y:.2} m", x + r);
    let _ = writeln!(out, "{:.2} {y:.2} l", x1 - r);
    let _ = writeln!(out, "{:.2} {y:.2} {x1:.2} {:.2} {x1:.2} {:.2} c", x1 - r + k, y + r - k, y + r);
    let _ = writeln!(out, "{x1:.2} {:.2} l", y1 - r);
    let _ = writeln!(out, "{x1:.2} {:.2} {:.2} {y1:.2} {:.2} {y1:.2} c", y1 - r + k, x1 - r + k, x1 - r);
    let _ = writeln!(out, "{:.2} {y1:.2} l", x + r);
    let _ = writeln!(out, "{:.2} {y1:.2} {x:.2} {:.2} {x:.2} {:.2} c", x + r - k, y1 - r + k, y1 - r);
    let _ = writeln!(out, "{x:.2} {:.2} l", y + r);
    let _ = writeln!(out, "{x:.2} {:.2} {:.2} {y:.2} {:.2} {y:.2} c", y + r - k, x + r - k, x + r);
}

fn push_pdf_circle(out: &mut String, cx: f32, cy: f32, r: f32) {
    let k = r * 0.552_284_8;
    let _ = writeln!(out, "{:.2} {cy:.2} m", cx + r);
    let _ = writeln!(out, "{:.2} {:.2} {:.2} {:.2} {cx:.2} {:.2} c", cx + r, cy + k, cx + k, cy + r, cy + r);
    let _ = writeln!(out, "{:.2} {:.2} {:.2} {:.2} {:.2} {cy:.2} c", cx - k, cy + r, cx - r, cy + k, cx - r);
    let _ = writeln!(out, "{:.2} {:.2} {:.2} {:.2} {cx:.2} {:.2} c", cx - r, cy - k, cx - k, cy - r, cy - r);
    let _ = writeln!(out, "{:.2} {:.2} {:.2} {:.2} {:.2} {cy:.2} c f", cx + k, cy - r, cx + r, cy - k, cx + r);
}

#[inline]
fn rgb_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[inline]
fn pdf_rgb(c: [u8; 3]) -> String {
    format!(
        "{:.3} {:.3} {:.3}",
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0
    )
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let ascii = transliterate_to_ascii(ch);
        match ascii {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn transliterate_to_ascii(ch: char) -> char {
    match ch {
        '…' => '.',
        'đ' => 'd',
        'Đ' => 'D',
        'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
        | 'ẩ' | 'ẫ' | 'ậ' => 'a',
        'À' | 'Á' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ẳ' | 'Ẵ' | 'Ặ' | 'Â' | 'Ầ' | 'Ấ'
        | 'Ẩ' | 'Ẫ' | 'Ậ' => 'A',
        'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
        'È' | 'É' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ề' | 'Ế' | 'Ể' | 'Ễ' | 'Ệ' => 'E',
        'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
        'Ì' | 'Í' | 'Ỉ' | 'Ĩ' | 'Ị' => 'I',
        'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
        | 'ở' | 'ỡ' | 'ợ' => 'o',
        'Ò' | 'Ó' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ồ' | 'Ố' | 'Ổ' | 'Ỗ' | 'Ộ' | 'Ơ' | 'Ờ' | 'Ớ'
        | 'Ở' | 'Ỡ' | 'Ợ' => 'O',
        'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
        'Ù' | 'Ú' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ử' | 'Ữ' | 'Ự' => 'U',
        'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
        'Ỳ' | 'Ý' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'Y',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{TableColumnInfo, TableForeignKeyInfo, TableSchemaInfo};
    use crate::er_diagram::build_er_diagram;

    fn sample_model() -> ErDiagramModel {
        let orders = TableSchemaInfo {
            schema: "dbo".into(),
            name: "Orders".into(),
            columns: vec![TableColumnInfo {
                name: "Id".into(),
                sql_type: "int".into(),
                nullable: false,
                is_primary_key: true,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![],
        };
        let items = TableSchemaInfo {
            schema: "dbo".into(),
            name: "OrderItems".into(),
            columns: vec![
                TableColumnInfo {
                    name: "Id".into(),
                    sql_type: "int".into(),
                    nullable: false,
                    is_primary_key: true,
                    default_expr: None,
                },
                TableColumnInfo {
                    name: "OrderId".into(),
                    sql_type: "int".into(),
                    nullable: false,
                    is_primary_key: false,
                    default_expr: None,
                },
            ],
            indexes: vec![],
            foreign_keys: vec![TableForeignKeyInfo {
                name: "FK_Items_Orders".into(),
                column: "OrderId".into(),
                ref_schema: "dbo".into(),
                ref_table: "Orders".into(),
                ref_column: "Id".into(),
            }],
        };
        build_er_diagram(&[orders, items])
    }

    #[test]
    fn exports_valid_svg_and_vector_pdf() {
        let model = sample_model();

        for theme in [ErExportTheme::Dark, ErExportTheme::Light, ErExportTheme::Print] {
            let svg = export_erd_svg(&model, theme);
            assert!(svg.starts_with("<svg "));
            assert!(svg.contains("Orders"));
            assert!(svg.contains("OrderItems"));
            assert!(svg.contains("<polyline "));
            assert!(svg.contains("PK"));
            assert!(svg.contains("FK"));
            assert!(svg.trim_end().ends_with("</svg>"));
        }

        let pdf = export_erd_pdf(&model, ErExportTheme::Print);
        let pdf_str = String::from_utf8_lossy(&pdf);
        assert!(pdf_str.starts_with("%PDF-1.4"));
        assert!(pdf_str.contains("/MediaBox"));
        assert!(pdf_str.contains("/Courier"));
        assert!(pdf_str.contains("Orders"));
        assert!(pdf_str.contains("OrderItems"));
        assert!(pdf_str.contains("xref"));
        assert!(pdf_str.contains("startxref"));
        assert!(pdf_str.trim_end().ends_with("%%EOF"));
    }
}
