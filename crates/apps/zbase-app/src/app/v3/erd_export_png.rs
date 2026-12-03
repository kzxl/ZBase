use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
};
use std::fs;
use std::path::Path;
use tiny_skia::{
    Color as SkiaColor, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect as SkiaRect,
    Stroke, Transform,
};
use zbase_core::{
    crows_foot_geometry, er_content_bounds, er_palette, route_er_edges, ErDiagramModel,
    ErExportTheme, ER_HEADER_HEIGHT, ER_ROW_HEIGHT,
};

const MAX_PNG_DIM: f32 = 8192.0;

pub fn export_erd_png_bytes(
    model: &ErDiagramModel,
    theme: ErExportTheme,
    requested_scale: f32,
) -> Result<(Vec<u8>, u32, u32), String> {
    let pal = er_palette(theme);
    let routed = route_er_edges(model);
    let (bx, by, bw, bh) = er_content_bounds(model, &routed, 24.0);

    let max_scale_w = MAX_PNG_DIM / bw.max(1.0);
    let max_scale_h = MAX_PNG_DIM / bh.max(1.0);
    let scale = requested_scale.clamp(1.0, 3.0).min(max_scale_w).min(max_scale_h).max(0.25);

    let px_w = ((bw * scale).ceil() as u32).clamp(1, MAX_PNG_DIM as u32);
    let px_h = ((bh * scale).ceil() as u32).clamp(1, MAX_PNG_DIM as u32);

    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| format!("Failed to allocate {px_w}x{px_h} PNG buffer"))?;
    pixmap.fill(skia_color(pal.bg, 255));

    // Dot grid
    if pal.show_grid {
        let mut paint = solid_paint(pal.grid_dot, 255);
        let mut gx = 12.0f32;
        while gx < bw {
            let mut gy = 12.0f32;
            while gy < bh {
                if let Some(dot) = SkiaRect::from_xywh(gx * scale, gy * scale, 1.5 * scale, 1.5 * scale) {
                    pixmap.fill_rect(dot, &paint, Transform::identity(), None);
                }
                gy += 24.0;
            }
            gx += 24.0;
        }
        paint.anti_alias = true;
    }

    // Orthogonal FK edges underneath cards
    let edge_paint = solid_paint(pal.edge, 255);
    let mut edge_stroke = Stroke {
        width: 1.7 * scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    for edge in &routed {
        if let Some((&first, rest)) = edge.points.split_first() {
            let mut pb = PathBuilder::new();
            pb.move_to((first.0 - bx) * scale, (first.1 - by) * scale);
            for &(px, py) in rest {
                pb.line_to((px - bx) * scale, (py - by) * scale);
            }
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &edge_paint, &edge_stroke, Transform::identity(), None);
            }
        }
        if let Some(cf) = crows_foot_geometry(edge) {
            edge_stroke.width = 1.5 * scale;
            for (a, b) in cf.foot {
                let mut pb = PathBuilder::new();
                pb.move_to((a.0 - bx) * scale, (a.1 - by) * scale);
                pb.line_to((b.0 - bx) * scale, (b.1 - by) * scale);
                if let Some(path) = pb.finish() {
                    pixmap.stroke_path(&path, &edge_paint, &edge_stroke, Transform::identity(), None);
                }
            }
            edge_stroke.width = 1.9 * scale;
            let mut bar_pb = PathBuilder::new();
            bar_pb.move_to((cf.bar.0 .0 - bx) * scale, (cf.bar.0 .1 - by) * scale);
            bar_pb.line_to((cf.bar.1 .0 - bx) * scale, (cf.bar.1 .1 - by) * scale);
            if let Some(path) = bar_pb.finish() {
                pixmap.stroke_path(&path, &edge_paint, &edge_stroke, Transform::identity(), None);
            }
            if let Some(circle) = PathBuilder::from_circle(
                (cf.origin_dot.0 - bx) * scale,
                (cf.origin_dot.1 - by) * scale,
                2.6 * scale,
            ) {
                pixmap.fill_path(&circle, &edge_paint, FillRule::Winding, Transform::identity(), None);
            }
            edge_stroke.width = 1.7 * scale;
        }
    }

    let mut font_system = create_erd_font_system();
    let mut swash_cache = SwashCache::new();
    let card_bg_paint = solid_paint(pal.card_bg, 255);
    let hdr_bg_paint = solid_paint(pal.card_header_bg, 255);
    let border_paint = solid_paint(pal.card_border, 255);
    let border_stroke = Stroke {
        width: 1.0 * scale,
        ..Stroke::default()
    };
    let pk_bg_paint = solid_paint(pal.pk_bg, 255);
    let fk_bg_paint = solid_paint(pal.fk_bg, 255);

    for node in &model.nodes {
        let nx = (node.x - bx) * scale;
        let ny = (node.y - by) * scale;
        let nw = node.w * scale;
        let nh = node.h * scale;
        let hdr_h = ER_HEADER_HEIGHT * scale;

        if let Some(card_path) = rounded_rect_path(nx, ny, nw, nh, 6.0 * scale) {
            pixmap.fill_path(&card_path, &card_bg_paint, FillRule::Winding, Transform::identity(), None);
        }
        if let Some(hdr_rect) = SkiaRect::from_xywh(nx + scale, ny + scale, (nw - 2.0 * scale).max(1.0), hdr_h - scale) {
            pixmap.fill_rect(hdr_rect, &hdr_bg_paint, Transform::identity(), None);
        }
        if let Some(card_path) = rounded_rect_path(nx, ny, nw, nh, 6.0 * scale) {
            pixmap.stroke_path(&card_path, &border_paint, &border_stroke, Transform::identity(), None);
        }
        if let Some(div_rect) = SkiaRect::from_xywh(nx, ny + hdr_h, nw, (0.8 * scale).max(1.0)) {
            pixmap.fill_rect(div_rect, &border_paint, Transform::identity(), None);
        }

        draw_text_on_pixmap(
            &mut pixmap,
            &mut font_system,
            &mut swash_cache,
            &truncate_chars(&node.title, 26),
            nx + 8.0 * scale,
            ny + 5.5 * scale,
            11.5 * scale,
            pal.title_fg,
            true,
            true,
        );

        for (ri, (cname, ctype, is_pk, is_fk)) in node.columns.iter().enumerate() {
            let ry = ny + hdr_h + (ri as f32) * ER_ROW_HEIGHT * scale;
            let mut lx = nx + 8.0 * scale;
            if *is_pk || *is_fk {
                let (badge, bpaint, bfg) = if *is_pk {
                    ("PK", &pk_bg_paint, pal.pk_fg)
                } else {
                    ("FK", &fk_bg_paint, pal.fk_fg)
                };
                if let Some(pill) = rounded_rect_path(lx, ry + 2.5 * scale, 19.0 * scale, 11.5 * scale, 3.0 * scale) {
                    pixmap.fill_path(&pill, bpaint, FillRule::Winding, Transform::identity(), None);
                }
                draw_text_on_pixmap(
                    &mut pixmap,
                    &mut font_system,
                    &mut swash_cache,
                    badge,
                    lx + 3.0 * scale,
                    ry + 3.0 * scale,
                    8.5 * scale,
                    bfg,
                    true,
                    true,
                );
                lx += 23.0 * scale;
            }

            let max_name = if *is_pk || *is_fk { 15 } else { 19 };
            draw_text_on_pixmap(
                &mut pixmap,
                &mut font_system,
                &mut swash_cache,
                &truncate_chars(cname, max_name),
                lx,
                ry + 2.0 * scale,
                10.5 * scale,
                pal.text_primary,
                false,
                true,
            );

            let ctype_short = truncate_chars(ctype, 13);
            let est_type_w = (ctype_short.chars().count() as f32) * 5.6 * scale;
            let type_x = (nx + nw - 8.0 * scale - est_type_w).max(lx + 44.0 * scale);
            draw_text_on_pixmap(
                &mut pixmap,
                &mut font_system,
                &mut swash_cache,
                &ctype_short,
                type_x,
                ry + 2.5 * scale,
                9.5 * scale,
                pal.text_muted,
                false,
                true,
            );
        }

        if node.total_columns > node.columns.len() {
            let more = node.total_columns - node.columns.len();
            let my = ny + hdr_h + (node.columns.len() as f32) * ER_ROW_HEIGHT * scale + 2.0 * scale;
            draw_text_on_pixmap(
                &mut pixmap,
                &mut font_system,
                &mut swash_cache,
                &format!("+{more} more columns"),
                nx + 8.0 * scale,
                my,
                9.5 * scale,
                pal.text_muted,
                false,
                true,
            );
        }
    }

    // Un-premultiply RGBA for standard PNG output.
    let mut rgba = pixmap.take();
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for px in pixels {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = ((px[0] as f32 / af).min(255.0)) as u8;
            px[1] = ((px[1] as f32 / af).min(255.0)) as u8;
            px[2] = ((px[2] as f32 / af).min(255.0)) as u8;
        }
    }

    let mut png_bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut png_bytes, px_w, px_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("PNG header write failed: {e}"))?;
    writer
        .write_image_data(&rgba)
        .map_err(|e| format!("PNG pixel encode failed: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("PNG finalize failed: {e}"))?;

    Ok((png_bytes, px_w, px_h))
}

pub fn export_erd_png_file(
    model: &ErDiagramModel,
    theme: ErExportTheme,
    scale: f32,
    path: &Path,
) -> Result<(u32, u32), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create parent dir failed: {e}"))?;
    }
    let (bytes, w, h) = export_erd_png_bytes(model, theme, scale)?;
    fs::write(path, &bytes).map_err(|e| format!("Write PNG failed: {e}"))?;
    Ok((w, h))
}

#[inline]
fn skia_color(rgb: [u8; 3], a: u8) -> SkiaColor {
    SkiaColor::from_rgba8(rgb[0], rgb[1], rgb[2], a)
}

fn solid_paint(rgb: [u8; 3], a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb[0], rgb[1], rgb[2], a);
    p.anti_alias = true;
    p
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn create_erd_font_system() -> FontSystem {
    #[cfg(target_os = "windows")]
    {
        let mut db = cosmic_text::fontdb::Database::new();
        let windir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"));
        let fonts_dir = windir.join("Fonts");
        for file in ["consola.ttf", "consolab.ttf", "segoeui.ttf", "segoeuib.ttf"] {
            let p = fonts_dir.join(file);
            if p.exists() {
                let _ = db.load_font_file(&p);
            }
        }
        db.set_sans_serif_family("Segoe UI");
        db.set_monospace_family("Consolas");
        if db.faces().count() >= 2 {
            return FontSystem::new_with_locale_and_db("en-US".to_string(), db);
        }
    }
    FontSystem::new()
}

#[allow(clippy::too_many_arguments)]
fn draw_text_on_pixmap(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    x: f32,
    y: f32,
    font_px: f32,
    color: [u8; 3],
    bold: bool,
    mono: bool,
) {
    if text.is_empty() {
        return;
    }
    let line_h = (font_px * 1.35).ceil().max(8.0);
    let mut buf = Buffer::new(font_system, Metrics::new(font_px, line_h));
    let mut attrs = Attrs::new().family(if mono {
        Family::Monospace
    } else {
        Family::SansSerif
    });
    if bold {
        attrs = attrs.weight(Weight::SEMIBOLD);
    }
    let shaping = if text.is_ascii() {
        Shaping::Basic
    } else {
        Shaping::Advanced
    };
    buf.set_text(font_system, text, attrs, shaping);
    buf.shape_until_scroll(font_system, false);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    for run in buf.layout_runs() {
        let line_y = y + run.line_y;
        for glyph in run.glyphs.iter() {
            let physical = glyph.physical((x, line_y), 1.0);
            let Some(img) = swash_cache.get_image_uncached(font_system, physical.cache_key) else {
                continue;
            };
            let gw = img.placement.width as i32;
            let gh = img.placement.height as i32;
            let gx0 = physical.x + img.placement.left;
            let gy0 = physical.y - img.placement.top;

            for gy in 0..gh {
                let dy = gy0 + gy;
                if dy < 0 || dy >= ph {
                    continue;
                }
                for gx in 0..gw {
                    let dx = gx0 + gx;
                    if dx < 0 || dx >= pw {
                        continue;
                    }
                    let alpha = match img.content {
                        SwashContent::Mask => img.data[(gy * gw + gx) as usize],
                        SwashContent::SubpixelMask => {
                            let si = ((gy * gw + gx) as usize) * 3;
                            ((img.data[si] as u16 + img.data[si + 1] as u16 + img.data[si + 2] as u16)
                                / 3) as u8
                        }
                        SwashContent::Color => img.data[((gy * gw + gx) as usize) * 4 + 3],
                    };
                    if alpha == 0 {
                        continue;
                    }
                    let di = ((dy * pw + dx) as usize) * 4;
                    blend_pixel(&mut data[di..di + 4], color, alpha);
                }
            }
        }
    }
}

#[inline]
fn blend_pixel(dst: &mut [u8], rgb: [u8; 3], alpha: u8) {
    let sa = alpha as u16;
    let inv = 255 - sa;
    dst[0] = ((rgb[0] as u16 * sa + dst[0] as u16 * inv) / 255) as u8;
    dst[1] = ((rgb[1] as u16 * sa + dst[1] as u16 * inv) / 255) as u8;
    dst[2] = ((rgb[2] as u16 * sa + dst[2] as u16 * inv) / 255) as u8;
    dst[3] = 255;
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
