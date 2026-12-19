use gpui_kit::*;

/// Paints a soft, Kopuz-inspired atmospheric ambient wash behind the main workspace.
/// Uses concentric translucent quads/bands so it blends smoothly with zero GPU shader hacks.
pub fn ambient_backdrop(glow: Hsla, mid_glow: Hsla, base: Hsla) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 8.0 || h <= 8.0 {
                return;
            }

            // Base fill
            window.paint_quad(fill(bounds, base));

            // Layered soft radial-like ambient bloom from upper center (Kopuz style)
            let cx = ox + w * 0.44;
            let cy = oy + h * 0.14;
            let layers: &[(f32, f32, f32)] = &[
                (1.15, 0.90, 0.11),
                (0.92, 0.72, 0.10),
                (0.72, 0.56, 0.09),
                (0.54, 0.42, 0.08),
                (0.38, 0.30, 0.07),
            ];
            for &(rw, rh, alpha) in layers {
                let lw = w * rw;
                let lh = h * rh.max(0.45);
                let rect = Bounds::new(
                    point(px(cx - lw * 0.5), px(cy - lh * 0.42)),
                    size(px(lw), px(lh)),
                );
                let radius = (lw.min(lh) * 0.5).max(80.0);
                window.paint_quad(fill(rect, glow.opacity(alpha)).corner_radii(px(radius)));
            }

            // Secondary subtle corner warmth/depth bloom (bottom right)
            let sx = ox + w * 0.88;
            let sy = oy + h * 0.82;
            let sec_layers: &[(f32, f32, f32)] = &[(0.72, 0.65, 0.07), (0.48, 0.45, 0.06)];
            for &(rw, rh, alpha) in sec_layers {
                let lw = w * rw;
                let lh = h * rh;
                let rect = Bounds::new(
                    point(px(sx - lw * 0.5), px(sy - lh * 0.5)),
                    size(px(lw), px(lh)),
                );
                let radius = (lw.min(lh) * 0.5).max(80.0);
                window.paint_quad(fill(rect, mid_glow.opacity(alpha)).corner_radii(px(radius)));
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// Renders a smooth cubic-Bezier frequency response curve for the multi-band EQ.
#[allow(clippy::too_many_arguments)]
pub fn eq_curve_canvas(
    gains: Vec<f32>,
    min_db: f32,
    max_db: f32,
    accent: Hsla,
    grid_color: Hsla,
    zero_line_color: Hsla,
    dimmed: bool,
    height_px: f32,
) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 8.0 || h <= 8.0 || gains.is_empty() {
                return;
            }

            let pad_x = 18.0_f32;
            let pad_y = 14.0_f32;
            let inner_w = (w - pad_x * 2.0).max(1.0);
            let inner_h = (h - pad_y * 2.0).max(1.0);
            let range = (max_db - min_db).max(1.0);

            let y_for_db = |db: f32| -> f32 {
                let norm = ((db - min_db) / range).clamp(0.0, 1.0);
                oy + pad_y + (1.0 - norm) * inner_h
            };

            let x_for_idx = |idx: usize, count: usize| -> f32 {
                if count <= 1 {
                    ox + w * 0.5
                } else {
                    ox + pad_x + (idx as f32 / (count - 1) as f32) * inner_w
                }
            };

            // Horizontal reference grid lines (-6, -3, 0, +3, +6)
            for &db in &[min_db, min_db * 0.5, 0.0, max_db * 0.5, max_db] {
                let y = y_for_db(db);
                let is_zero = db.abs() < 0.01;
                let mut line = if is_zero {
                    PathBuilder::stroke(px(1.2)).dash_array(&[px(5.0), px(4.0)])
                } else {
                    PathBuilder::stroke(px(1.0))
                };
                line.move_to(point(px(ox + pad_x), px(y)));
                line.line_to(point(px(ox + w - pad_x), px(y)));
                if let Ok(path) = line.build() {
                    window.paint_path(path, if is_zero { zero_line_color } else { grid_color });
                }
            }

            // Compute band control points
            let n = gains.len();
            let pts: Vec<(f32, f32)> = gains
                .iter()
                .enumerate()
                .map(|(i, &db)| (x_for_idx(i, n), y_for_db(db)))
                .collect();

            // Vertical band guide ticks
            for &(x, _) in &pts {
                let mut vline = PathBuilder::stroke(px(1.0));
                vline.move_to(point(px(x), px(oy + pad_y)));
                vline.line_to(point(px(x), px(oy + h - pad_y)));
                if let Ok(path) = vline.build() {
                    window.paint_path(path, grid_color.opacity(0.6));
                }
            }

            let curve_color = if dimmed { accent.opacity(0.35) } else { accent };
            let zero_y = y_for_db(0.0);

            // Soft translucent fill between curve and 0 dB line
            if pts.len() >= 2 {
                let mut area = PathBuilder::fill();
                area.move_to(point(px(pts[0].0), px(zero_y)));
                area.line_to(point(px(pts[0].0), px(pts[0].1)));
                for seg in 0..(pts.len() - 1) {
                    let (x0, y0) = pts[seg];
                    let (x1, y1) = pts[seg + 1];
                    let cx_mid = (x0 + x1) * 0.5;
                    area.cubic_bezier_to(
                        point(px(x1), px(y1)),
                        point(px(cx_mid), px(y0)),
                        point(px(cx_mid), px(y1)),
                    );
                }
                let last = pts[pts.len() - 1];
                area.line_to(point(px(last.0), px(zero_y)));
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, curve_color.opacity(0.16));
                }

                // Glow under-stroke
                let mut glow = PathBuilder::stroke(px(6.0));
                glow.move_to(point(px(pts[0].0), px(pts[0].1)));
                for seg in 0..(pts.len() - 1) {
                    let (x0, y0) = pts[seg];
                    let (x1, y1) = pts[seg + 1];
                    let cx_mid = (x0 + x1) * 0.5;
                    glow.cubic_bezier_to(
                        point(px(x1), px(y1)),
                        point(px(cx_mid), px(y0)),
                        point(px(cx_mid), px(y1)),
                    );
                }
                if let Ok(path) = glow.build() {
                    window.paint_path(path, curve_color.opacity(0.22));
                }

                // Crisp main curve stroke
                let mut stroke = PathBuilder::stroke(px(2.4));
                stroke.move_to(point(px(pts[0].0), px(pts[0].1)));
                for seg in 0..(pts.len() - 1) {
                    let (x0, y0) = pts[seg];
                    let (x1, y1) = pts[seg + 1];
                    let cx_mid = (x0 + x1) * 0.5;
                    stroke.cubic_bezier_to(
                        point(px(x1), px(y1)),
                        point(px(cx_mid), px(y0)),
                        point(px(cx_mid), px(y1)),
                    );
                }
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, curve_color);
                }
            }

            // Glowing control point nodes at each band
            for &(x, y) in &pts {
                let outer = Bounds::new(point(px(x - 6.0), px(y - 6.0)), size(px(12.0), px(12.0)));
                window.paint_quad(fill(outer, curve_color.opacity(0.25)).corner_radii(px(6.0)));

                let inner = Bounds::new(point(px(x - 3.5), px(y - 3.5)), size(px(7.0), px(7.0)));
                window.paint_quad(fill(inner, curve_color).corner_radii(px(3.5)));
            }
        },
    )
    .w_full()
    .h(px(height_px))
}

/// Minimalist vector emblem of either Over-Ear Headphones or True Wireless Earbuds
/// with an acoustic halo tinted by the active noise-control mode.
pub fn headset_emblem_sized(
    is_earbuds: bool,
    accent: Hsla,
    fg: Hsla,
    box_px: f32,
) -> impl IntoElement {
    let scale = (box_px / 56.0).clamp(0.45, 1.5);
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;

            // Soft acoustic halo ring
            let halo_s = 52.0 * scale;
            let halo = Bounds::new(
                point(px(cx - halo_s * 0.5), px(cy - halo_s * 0.5)),
                size(px(halo_s), px(halo_s)),
            );
            window.paint_quad(fill(halo, accent.opacity(0.14)).corner_radii(px(halo_s * 0.5)));

            let ring_s = 42.0 * scale;
            let ring_outer = Bounds::new(
                point(px(cx - ring_s * 0.5), px(cy - ring_s * 0.5)),
                size(px(ring_s), px(ring_s)),
            );
            window.paint_quad(
                outline(ring_outer, accent.opacity(0.42), BorderStyle::Solid)
                    .corner_radii(px(ring_s * 0.5)),
            );

            if is_earbuds {
                // Left & right True Wireless earbuds silhouette
                let left_bud = Bounds::new(
                    point(px(cx - 14.0 * scale), px(cy - 9.0 * scale)),
                    size(px(10.0 * scale), px(15.0 * scale)),
                );
                let right_bud = Bounds::new(
                    point(px(cx + 4.0 * scale), px(cy - 9.0 * scale)),
                    size(px(10.0 * scale), px(15.0 * scale)),
                );
                let left_tip = Bounds::new(
                    point(px(cx - 11.0 * scale), px(cy + 4.0 * scale)),
                    size(px(5.0 * scale), px(6.0 * scale)),
                );
                let right_tip = Bounds::new(
                    point(px(cx + 6.0 * scale), px(cy + 4.0 * scale)),
                    size(px(5.0 * scale), px(6.0 * scale)),
                );
                window.paint_quad(fill(left_bud, fg.opacity(0.94)).corner_radii(px(5.0 * scale)));
                window.paint_quad(fill(right_bud, fg.opacity(0.94)).corner_radii(px(5.0 * scale)));
                window.paint_quad(fill(left_tip, accent).corner_radii(px(2.5 * scale)));
                window.paint_quad(fill(right_tip, accent).corner_radii(px(2.5 * scale)));
            } else {
                // Over-ear headphone headband arc
                let mut band = PathBuilder::stroke(px((2.8 * scale).max(1.5)));
                band.move_to(point(px(cx - 13.0 * scale), px(cy + 2.0 * scale)));
                band.cubic_bezier_to(
                    point(px(cx + 13.0 * scale), px(cy + 2.0 * scale)),
                    point(px(cx - 13.0 * scale), px(cy - 18.0 * scale)),
                    point(px(cx + 13.0 * scale), px(cy - 18.0 * scale)),
                );
                if let Ok(path) = band.build() {
                    window.paint_path(path, fg.opacity(0.92));
                }

                // Left & right earcups
                let left_cup = Bounds::new(
                    point(px(cx - 16.5 * scale), px(cy - 1.0 * scale)),
                    size(px(7.0 * scale), px(14.0 * scale)),
                );
                let right_cup = Bounds::new(
                    point(px(cx + 9.5 * scale), px(cy - 1.0 * scale)),
                    size(px(7.0 * scale), px(14.0 * scale)),
                );
                window.paint_quad(fill(left_cup, fg.opacity(0.94)).corner_radii(px(3.5 * scale)));
                window.paint_quad(fill(right_cup, fg.opacity(0.94)).corner_radii(px(3.5 * scale)));

                // Subtle acoustic accent strip on earcups
                let left_accent = Bounds::new(
                    point(px(cx - 15.5 * scale), px(cy + 2.0 * scale)),
                    size(px(2.0 * scale), px(8.0 * scale)),
                );
                let right_accent = Bounds::new(
                    point(px(cx + 13.5 * scale), px(cy + 2.0 * scale)),
                    size(px(2.0 * scale), px(8.0 * scale)),
                );
                window.paint_quad(fill(left_accent, accent).corner_radii(px(1.0 * scale)));
                window.paint_quad(fill(right_accent, accent).corner_radii(px(1.0 * scale)));
            }
        },
    )
    .w(px(box_px))
    .h(px(box_px))
    .flex_shrink_0()
}
