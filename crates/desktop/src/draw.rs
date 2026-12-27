//! Painting primitives and the card / unit renderers. Everything is drawn by hand with meshes so
//! cards can tilt (exhausted units), glow, scale and fade.

use crate::art;
use egui::epaint::{CubicBezierShape, Mesh, PathStroke, TextShape};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, TextureId, Vec2};
use rb_engine::*;
use std::f32::consts::TAU;

// ---------------------------------------------------------------- palette
// Art direction: the League client's hextech shell around Riot's flat, high-contrast content.
// Near-black navy ground, hextech gold as the metal of frames and ornament, cream text, teal
// for magic and "you", domain colours carried by the cards, and Riftbound orange kept for one
// job: the action you take next. See docs/DESIGN.md.
pub const BG0: Color32 = Color32::from_rgb(9, 10, 11); // ground: near-black slate
pub const LINE: Color32 = Color32::from_rgb(70, 60, 38); // hairlines, idle edges: dark gold
pub const GOLD: Color32 = Color32::from_rgb(200, 170, 110); // hextech metal (#C8AA6E)
pub const GOLD_DK: Color32 = Color32::from_rgb(120, 90, 40); // shadowed metal (#785A28)
pub const GOLD2: Color32 = Color32::from_rgb(240, 222, 178); // pale gold: display type, selected state
pub const TXT: Color32 = Color32::from_rgb(240, 230, 210); // cream reading text (#F0E6D2)
pub const DIM: Color32 = Color32::from_rgb(196, 190, 174); // secondary text (client grey-gold, lifted for contrast)
pub const ME: Color32 = Color32::from_rgb(10, 200, 185); // you, magic (#0AC8B9)
pub const OPP: Color32 = Color32::from_rgb(255, 152, 158); // opponent, errors
pub const OK: Color32 = Color32::from_rgb(112, 214, 128); // playable / available
pub const WARN: Color32 = Color32::from_rgb(246, 192, 82); // targeting, needs attention
pub const HIDE: Color32 = Color32::from_rgb(150, 196, 250); // hidden cards
pub const ACCENT: Color32 = Color32::from_rgb(255, 105, 0); // Riftbound orange: the next action only
pub const ON_ACCENT: Color32 = Color32::from_rgb(12, 4, 0);
/// Rarity metals of the printed frames (common bronze, uncommon silver, rare/epic gold).
pub const BRONZE: Color32 = Color32::from_rgb(178, 122, 76);
pub const SILVER: Color32 = Color32::from_rgb(178, 192, 200);

pub fn dom_color(d: Option<Dom>) -> Color32 {
    match d {
        Some(d) => {
            let [r, g, b] = d.rgb();
            Color32::from_rgb(r, g, b)
        }
        None => Color32::from_rgb(96, 110, 140),
    }
}
/// Frame metal by rarity, as printed: common bronze, uncommon silver, rare and epic gold.
pub fn metal(rarity: &str) -> Color32 {
    match rarity {
        "Common" => BRONZE,
        "Uncommon" => SILVER,
        "Rare" | "Epic" => GOLD,
        _ => GOLD,
    }
}
pub fn metal_of(id: Cid) -> Color32 {
    let cat = rb_engine::catalog::catalog();
    cat.index_of_cid(id).map(|i| metal(&cat.get(i).rarity)).unwrap_or(GOLD)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}
pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}
pub fn card_colors(d: &CardDef) -> (Color32, Color32) {
    let a = dom_color(d.domain.or(d.domains[0]));
    let b = d.domains[1].map(|x| dom_color(Some(x))).unwrap_or_else(|| mix(a, BG0, 0.62));
    (a, b)
}

// ---------------------------------------------------------------- fonts
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
/// Inter Tight Bold: titles, names of battlefields and decks.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
/// Inter Tight Bold: the one large title on a screen.
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
/// Figures (costs, Might, scores): Inter Bold, lining and clear at small sizes.
pub fn figure(size: f32) -> FontId {
    bold(size)
}
/// Inter Tight SemiBold: button labels and small uppercase labels.
pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ui".into()))
}

// ---------------------------------------------------------------- geometry
pub fn rot(p: Pos2, c: Pos2, a: f32) -> Pos2 {
    if a == 0.0 {
        return p;
    }
    let (s, co) = a.sin_cos();
    let v = p - c;
    c + vec2(v.x * co - v.y * s, v.x * s + v.y * co)
}
/// Rounded-rect outline (clockwise), rotated by `a` around the rect centre.
pub fn rr_points(r: Rect, rad: f32, a: f32) -> Vec<Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut pts = vec![];
    let corners = [
        (r.right_top() + vec2(-rad, rad), -TAU / 4.0),
        (r.right_bottom() + vec2(-rad, -rad), 0.0),
        (r.left_bottom() + vec2(rad, -rad), TAU / 4.0),
        (r.left_top() + vec2(rad, rad), TAU / 2.0),
    ];
    for (c, start) in corners {
        for i in 0..=6 {
            let t = start + (i as f32 / 6.0) * (TAU / 4.0);
            pts.push(c + vec2(t.cos(), t.sin()) * rad);
        }
    }
    let c = r.center();
    pts.into_iter().map(|p| rot(p, c, a)).collect()
}
/// Filled rounded rect with a vertical gradient (top→bottom), optionally rotated.
pub fn grad_rr(p: &Painter, r: Rect, rad: f32, a: f32, top: Color32, bot: Color32) {
    let pts = rr_points(r, rad, a);
    let c = r.center();
    let mut m = Mesh::default();
    let col = |q: Pos2| {
        let u = rot(q, c, -a);
        mix(top, bot, ((u.y - r.top()) / r.height()).clamp(0.0, 1.0))
    };
    m.colored_vertex(c, mix(top, bot, 0.5));
    for q in &pts {
        m.colored_vertex(*q, col(*q));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(m));
}
pub fn outline_rr(p: &Painter, r: Rect, rad: f32, a: f32, stroke: Stroke) {
    let mut pts = rr_points(r, rad, a);
    pts.push(pts[0]);
    p.add(Shape::line(pts, PathStroke::from(stroke)));
}
/// Soft outer glow made of fading outlines.
pub fn glow(p: &Painter, r: Rect, rad: f32, a: f32, color: Color32, size: f32, strength: f32) {
    let steps = 7;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let e = size * t;
        outline_rr(
            p,
            r.expand(e),
            rad + e,
            a,
            Stroke::new(size / steps as f32 * 1.6, alpha(color, (1.0 - t).powf(1.6) * 0.55 * strength)),
        );
    }
}
pub fn shadow(p: &Painter, r: Rect, rad: f32, a: f32, strength: f32) {
    for i in 0..6 {
        let e = 1.0 + i as f32 * 2.2;
        let rr = r.translate(vec2(0.0, 5.0)).expand(e);
        p.add(Shape::convex_polygon(rr_points(rr, rad + e, a), alpha(Color32::BLACK, 0.055 * strength), Stroke::NONE));
    }
}
/// Text centred/anchored at `pos`, rotated by `a` around the anchor point.
pub fn text_rot(p: &Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32, a: f32) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), font, color);
    let off = anchor.pos_in_rect(&Rect::from_min_size(Pos2::ZERO, g.size())).to_vec2();
    let tl = pos + rot(Pos2::ZERO - off, Pos2::ZERO, a).to_vec2();
    let size = g.size();
    p.add(TextShape::new(tl, g, color).with_angle(a));
    Rect::from_min_size(pos - off, size)
}
pub fn text_wrap(
    p: &Painter,
    pos: Pos2,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
    a: f32,
    center: Pos2,
) -> f32 {
    let g = p.layout(text.to_string(), font, color, width);
    let h = g.size().y;
    let tl = rot(pos, center, a);
    p.add(TextShape::new(tl, g, color).with_angle(a));
    h
}
/// Wrap text into lines of even length, so a paragraph never ends on a stranded word.
pub fn balanced(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let g = p.layout(text.to_string(), font.clone(), color, max_w);
    let rows = g.rows.len();
    if rows < 2 {
        return g;
    }
    let one = p.layout_no_wrap(text.to_string(), font.clone(), color).size().x;
    // shrink the measure toward an even split until the line count would grow
    let mut w = (one / rows as f32 + 24.0).min(max_w);
    loop {
        let t = p.layout(text.to_string(), font.clone(), color, w);
        if t.rows.len() <= rows {
            return t;
        }
        w += 12.0;
        if w >= max_w {
            return g;
        }
    }
}
pub fn gem(p: &Painter, c: Pos2, r: f32, fill: Color32, ring: Color32) {
    p.circle_filled(c + vec2(0.0, 1.5), r + 1.0, alpha(Color32::BLACK, 0.45));
    p.circle_filled(c, r, ring);
    p.circle_filled(c, r - 2.0, fill);
    p.circle_filled(c - vec2(r * 0.3, r * 0.35), r * 0.38, alpha(Color32::WHITE, 0.18));
}
pub fn hexagon(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..6)
        .map(|i| {
            let t = TAU / 6.0 * i as f32 - TAU / 4.0;
            c + vec2(t.cos(), t.sin()) * r
        })
        .collect()
}
pub fn arrow_curve(p: &Painter, from: Pos2, to: Pos2, color: Color32, t: f64) {
    let mid = pos2((from.x + to.x) / 2.0, from.y.min(to.y) - 80.0 - (from - to).length() * 0.15);
    let c1 = from + (mid - from) * 0.8;
    let c2 = to + (mid - to) * 0.8;
    let pts = [from, c1, c2, to];
    p.add(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(9.0, alpha(color, 0.25))));
    p.add(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(4.0, color)));
    // moving sparkles along the curve
    let bez = CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::NONE);
    for k in 0..6 {
        let tt = ((t as f32 * 0.9 + k as f32 / 6.0) % 1.0).clamp(0.0, 1.0);
        p.circle_filled(bez.sample(tt), 3.0, alpha(Color32::WHITE, 0.8));
    }
    let dir = (to - c2).normalized();
    let n = vec2(-dir.y, dir.x);
    p.add(Shape::convex_polygon(
        vec![to + dir * 6.0, to - dir * 16.0 + n * 11.0, to - dir * 16.0 - n * 11.0],
        color,
        Stroke::new(1.5, alpha(Color32::BLACK, 0.5)),
    ));
    p.circle_stroke(to, 18.0, Stroke::new(2.0, alpha(color, 0.7)));
}
/// Vector emblem for a card kind (fonts don't carry these symbols reliably).
pub fn emblem(p: &Painter, c: Pos2, size: f32, d: &CardDef, col: Color32, a: f32) {
    emblem_t(p, c, size, d.ctype, d.token, d.champion, col, a)
}
#[allow(clippy::too_many_arguments)]
pub fn emblem_t(p: &Painter, c: Pos2, size: f32, ctype: CType, token: bool, champion: bool, col: Color32, a: f32) {
    let poly =
        |pts: Vec<Pos2>| Shape::convex_polygon(pts.into_iter().map(|q| rot(q, c, a)).collect(), col, Stroke::NONE);
    let s = size;
    match ctype {
        CType::Spell => {
            // four-point sparkle
            for k in 0..4 {
                let t = TAU / 4.0 * k as f32;
                let dir = vec2(t.cos(), t.sin());
                let n = vec2(-dir.y, dir.x);
                p.add(poly(vec![c + dir * s * 0.62, c + n * s * 0.13, c - n * s * 0.13]));
            }
            p.circle_filled(c, s * 0.16, col);
        }
        CType::Gear => {
            for k in 0..8 {
                let t = TAU / 8.0 * k as f32;
                let dir = vec2(t.cos(), t.sin());
                let n = vec2(-dir.y, dir.x);
                p.add(poly(vec![
                    c + dir * s * 0.34 + n * s * 0.09,
                    c + dir * s * 0.56 + n * s * 0.07,
                    c + dir * s * 0.56 - n * s * 0.07,
                    c + dir * s * 0.34 - n * s * 0.09,
                ]));
            }
            p.circle_filled(c, s * 0.38, col);
            p.circle_filled(c, s * 0.16, alpha(BG0, 0.8));
        }
        CType::Legend => {
            // crown
            let b = s * 0.5;
            p.add(poly(vec![
                c + vec2(-b, s * 0.1),
                c + vec2(b, s * 0.1),
                c + vec2(b, s * 0.32),
                c + vec2(-b, s * 0.32),
            ]));
            for x in [-b * 0.8, 0.0, b * 0.8] {
                p.add(poly(vec![
                    c + vec2(x - s * 0.2, s * 0.12),
                    c + vec2(x, -s * 0.42),
                    c + vec2(x + s * 0.2, s * 0.12),
                ]));
            }
        }
        CType::Battlefield => {
            p.add(poly(vec![c + vec2(-s * 0.6, s * 0.35), c + vec2(-s * 0.1, -s * 0.4), c + vec2(s * 0.35, s * 0.35)]));
            p.add(poly(vec![
                c + vec2(-s * 0.05, s * 0.35),
                c + vec2(s * 0.3, -s * 0.15),
                c + vec2(s * 0.65, s * 0.35),
            ]));
        }
        CType::Unit if token => {
            p.add(poly(vec![
                c + vec2(0.0, -s * 0.45),
                c + vec2(s * 0.32, 0.0),
                c + vec2(0.0, s * 0.45),
                c + vec2(-s * 0.32, 0.0),
            ]));
        }
        CType::Unit if champion => {
            // star
            let pts: Vec<Pos2> = (0..5)
                .map(|k| {
                    let t = TAU / 5.0 * k as f32 - TAU / 4.0;
                    c + vec2(t.cos(), t.sin()) * s * 0.55
                })
                .collect();
            let inner: Vec<Pos2> = (0..5)
                .map(|k| {
                    let t = TAU / 5.0 * k as f32 - TAU / 4.0 + TAU / 10.0;
                    c + vec2(t.cos(), t.sin()) * s * 0.23
                })
                .collect();
            for k in 0..5 {
                p.add(poly(vec![pts[k], inner[k], inner[(k + 4) % 5]]));
            }
            p.add(poly(inner.clone()));
        }
        CType::Unit => {
            // crossed swords
            for sgn in [-1.0f32, 1.0] {
                let t = sgn * 0.75;
                let dir = vec2(t.sin(), -t.cos());
                let n = vec2(-dir.y, dir.x);
                let tip = c + dir * s * 0.6;
                let hilt = c - dir * s * 0.25;
                p.add(poly(vec![tip, hilt + n * s * 0.07, hilt - n * s * 0.07]));
                p.add(poly(vec![
                    hilt + n * s * 0.2,
                    hilt + n * s * 0.2 - dir * s * 0.06,
                    hilt - n * s * 0.2 - dir * s * 0.06,
                    hilt - n * s * 0.2,
                ]));
                p.add(poly(vec![
                    hilt + n * s * 0.04,
                    hilt + n * s * 0.04 - dir * s * 0.22,
                    hilt - n * s * 0.04 - dir * s * 0.22,
                    hilt - n * s * 0.04,
                ]));
            }
        }
        _ => {
            p.circle_filled(c, s * 0.3, col);
        }
    }
}
pub fn type_line(d: &CardDef) -> String {
    let mut v: Vec<String> = vec![];
    if d.champion {
        v.push("Champion".into());
    }
    if d.token {
        v.push("Token".into());
    }
    v.push(
        match d.ctype {
            CType::Unit => "Unit",
            CType::Spell => "Spell",
            CType::Gear => "Gear",
            CType::Legend => "Legend",
            CType::Battlefield => "Battlefield",
            CType::Rune => "Rune",
            CType::Other => "Card",
        }
        .into(),
    );
    if let Some(x) = d.domain {
        v.push(x.name().into());
    } else if let (Some(a), Some(b)) = (d.domains[0], d.domains[1]) {
        v.push(format!("{}/{}", a.name(), b.name()));
    }
    v.join(" · ")
}

// ---------------------------------------------------------------- card art
/// Rounded rect filled with part (`uv`) of a texture, rotated by `a`. `tint` multiplies the image.
pub fn tex_rr(p: &Painter, r: Rect, rad: f32, a: f32, tex: TextureId, uv: Rect, tint: Color32) {
    let pts = rr_points(r, rad, a);
    let c = r.center();
    let uv_of = |q: Pos2| {
        let l = rot(q, c, -a);
        let t = vec2(((l.x - r.min.x) / r.width()).clamp(0.0, 1.0), ((l.y - r.min.y) / r.height()).clamp(0.0, 1.0));
        pos2(uv.min.x + t.x * uv.width(), uv.min.y + t.y * uv.height())
    };
    let mut m = Mesh::with_texture(tex);
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv_of(c), color: tint });
    for q in &pts {
        m.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv_of(*q), color: tint });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(m));
}
/// A crop of the image with the target's aspect (w/h), centred on (`cx`, `cy`) in uv space,
/// at most `max_h` of the image tall: used to put a card's artwork on small board pieces.
pub fn cover_uv(img: Vec2, aspect: f32, cx: f32, cy: f32, max_h: f32) -> Rect {
    let mut h = max_h * img.y;
    let mut w = aspect * h;
    if w > img.x * 0.96 {
        w = img.x * 0.96;
        h = w / aspect;
    }
    let (uw, vh) = (w / img.x, h / img.y);
    let u0 = (cx - uw / 2.0).clamp(0.0, 1.0 - uw);
    let v0 = (cy - vh / 2.0).clamp(0.0, 1.0 - vh);
    Rect::from_min_size(pos2(u0, v0), vec2(uw, vh))
}
/// Where the artwork sits on a portrait scan (tunable if crops look off).
pub const ART_CX: f32 = 0.5;
pub const ART_CY: f32 = 0.30;
pub const ART_H: f32 = 0.42;
/// Artwork crop for a scan of size `img`, to fill a rect of aspect `aspect`.
pub fn art_uv(img: Vec2, aspect: f32) -> Rect {
    if img.x > img.y {
        cover_uv(img, aspect, 0.5, 0.42, 0.78)
    } else {
        cover_uv(img, aspect, ART_CX, ART_CY, ART_H)
    }
}
/// A battlefield's artwork as the ground of its zone: the picture above the card's text box.
pub fn arena_uv(img: Vec2, aspect: f32) -> Rect {
    if img.x > img.y {
        cover_uv(img, aspect, 0.5, 0.34, 0.6)
    } else {
        cover_uv(img, aspect, ART_CX, ART_CY, ART_H)
    }
}
fn white(opa: f32) -> Color32 {
    let v = (255.0 * opa) as u8;
    Color32::from_rgba_premultiplied(v, v, v, v)
}

/// The official scan as a card face. Landscape scans (battlefields) are turned sideways.
fn scan_face(p: &Painter, r: Rect, a: f32, tex: TextureId, size: Vec2, look: &CardLook, energy: Option<i32>) {
    let s = r.width() / 150.0;
    let rad = 8.0 * s;
    let opa = if look.alpha == 0.0 { 1.0 } else { look.alpha };
    let c = r.center();
    shadow(p, r, rad, a, opa);
    if let Some(gc) = look.glow {
        glow(p, r, rad, a, gc, 14.0 * s, opa);
    }
    let tint = if look.dim {
        let v = (120.0 * opa) as u8;
        Color32::from_rgba_premultiplied(v, v, v, (255.0 * opa) as u8)
    } else {
        white(opa)
    };
    let full = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    // a landscape scan in a portrait slot (or the reverse) is turned sideways
    if (size.x > size.y) != (r.width() > r.height()) {
        tex_rr(p, Rect::from_center_size(c, vec2(r.height(), r.width())), rad, a + TAU / 4.0, tex, full, tint);
    } else {
        tex_rr(p, r, rad, a, tex, full, tint);
    }
    outline_rr(p, r, rad, a, Stroke::new(1.2 * s, alpha(Color32::BLACK, 0.55 * opa)));
    // the printed cost is on the scan; only show a gem when the cost has changed
    if let (Some(cost), Some(e)) = (look.cost, energy) {
        if cost != e {
            let gc = rot(r.min + vec2(17.0, 17.0) * s, c, a);
            gem(
                p,
                gc,
                16.0 * s,
                alpha(Color32::from_rgb(30, 82, 190), opa),
                alpha(if look.cheaper { OK } else { OPP }, opa),
            );
            text_rot(
                p,
                gc,
                Align2::CENTER_CENTER,
                &cost.to_string(),
                figure(20.0 * s),
                alpha(if look.cheaper { OK } else { Color32::WHITE }, opa),
                a,
            );
        }
    }
    if let Some(rb) = look.ribbon {
        let w = (p.layout_no_wrap(rb.to_string(), bold(8.5 * s), TXT).size().x + 12.0 * s).max(54.0 * s);
        let rr =
            Rect::from_center_size(rot(pos2(r.max.x - w / 2.0 - 4.0 * s, r.min.y + 2.0 * s), c, a), vec2(w, 14.0 * s));
        p.rect_filled(rr, 4.0 * s, alpha(if look.dim { Color32::from_rgb(120, 130, 155) } else { GOLD }, opa));
        p.text(rr.center(), Align2::CENTER_CENTER, rb, bold(8.5 * s), alpha(Color32::from_rgb(20, 20, 28), opa));
    }
}

// ---------------------------------------------------------------- card face
#[derive(Clone, Copy, Default)]
pub struct CardLook {
    pub glow: Option<Color32>,
    pub alpha: f32,
    pub angle: f32,
    pub cost: Option<i32>,
    pub cheaper: bool,
    pub ribbon: Option<&'static str>,
    pub dim: bool,
}

/// Full card face. Text scales with the card width (base width 150).
pub fn card_face(p: &Painter, r: Rect, id: Cid, look: CardLook) {
    let d = def(id);
    if let Some((t, sz)) = art::get_cid(id) {
        return scan_face(p, r, look.angle, t, sz, &look, if d.token { None } else { Some(d.energy) });
    }
    let s = r.width() / 150.0;
    let a = look.angle;
    let c = r.center();
    let rad = 10.0 * s;
    let opa = if look.alpha == 0.0 { 1.0 } else { look.alpha };
    let pp = |q: Pos2| rot(q, c, a);
    shadow(p, r, rad, a, opa);
    if let Some(gc) = look.glow {
        glow(p, r, rad, a, gc, 14.0 * s, opa);
    }
    let (top, bot) = card_colors(d);
    let dimf = if look.dim { 0.55 } else { 0.0 };
    // frame
    grad_rr(p, r, rad, a, alpha(mix(mix(top, Color32::WHITE, 0.12), BG0, dimf), opa), alpha(mix(BG0, BG0, 0.0), opa));
    // art window
    let art = Rect::from_min_max(r.min + vec2(7.0, 7.0) * s, pos2(r.max.x - 7.0 * s, r.min.y + r.height() * 0.5));
    grad_rr(p, art, 7.0 * s, a, alpha(mix(top, BG0, 0.05 + dimf), opa), alpha(mix(bot, BG0, 0.35 + dimf), opa));
    // art: concentric "rift" rings + glyph
    for k in 0..4 {
        let rr = art.height() * (0.18 + k as f32 * 0.12);
        p.circle_stroke(pp(art.center()), rr, Stroke::new(1.2 * s, alpha(Color32::WHITE, 0.07 * opa)));
    }
    emblem(p, pp(art.center() + vec2(0.0, -2.0 * s)), 46.0 * s, d, alpha(Color32::WHITE, 0.32 * opa), a);
    // name banner
    let ban = Rect::from_min_max(
        pos2(r.min.x + 4.0 * s, art.max.y - 13.0 * s),
        pos2(r.max.x - 4.0 * s, art.max.y + 13.0 * s),
    );
    grad_rr(p, ban, 5.0 * s, a, alpha(Color32::from_rgb(39, 41, 48), opa), alpha(Color32::from_rgb(19, 20, 24), opa));
    outline_rr(p, ban, 5.0 * s, a, Stroke::new(1.0 * s, alpha(metal_of(id), 0.85 * opa)));
    // fit the name: full name, then a smaller size, then the short name
    let room = ban.width() - 10.0 * s;
    let (nm, fs) = [(d.name, 12.5), (d.name, 10.5), (d.short, 12.0)]
        .into_iter()
        .find(|(n, f)| p.layout_no_wrap(n.to_string(), bold(f * s), TXT).size().x <= room)
        .unwrap_or((d.short, 10.5));
    text_rot(p, pp(ban.center()), Align2::CENTER_CENTER, nm, bold(fs * s), alpha(TXT, opa), a);
    // type line + text
    text_rot(
        p,
        pp(pos2(c.x, ban.max.y + 9.0 * s)),
        Align2::CENTER_CENTER,
        &type_line(d),
        body(9.0 * s),
        alpha(DIM, opa),
        a,
    );
    let tr =
        Rect::from_min_max(pos2(r.min.x + 9.0 * s, ban.max.y + 17.0 * s), pos2(r.max.x - 9.0 * s, r.max.y - 9.0 * s));
    grad_rr(
        p,
        tr,
        5.0 * s,
        a,
        alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 120), opa),
        alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 160), opa),
    );
    let corners: Vec<Pos2> =
        [tr.left_top(), tr.right_top(), tr.left_bottom(), tr.right_bottom()].iter().map(|q| rot(*q, c, a)).collect();
    let clip = Rect::from_points(&corners);
    // shrink the rules text until it fits the box (and clears the Might gem)
    let room_h = tr.height() - if d.ctype == CType::Unit { 16.0 * s } else { 6.0 * s };
    let mut fsz = 10.0 * s;
    while fsz > 6.5 * s && p.layout(d.text.to_string(), body(fsz), TXT, tr.width() - 10.0 * s).size().y > room_h {
        fsz -= 0.5 * s;
    }
    text_wrap(
        &p.with_clip_rect(clip.intersect(p.clip_rect())),
        tr.min + vec2(5.0, 4.0) * s,
        tr.width() - 10.0 * s,
        d.text,
        body(fsz),
        alpha(Color32::from_rgb(232, 228, 214), opa),
        a,
        c,
    );
    outline_rr(p, r, rad, a, Stroke::new(2.0 * s, alpha(metal_of(id), 0.95 * opa)));
    // cost gem + power pips
    if !matches!(d.ctype, CType::Legend | CType::Battlefield) && !d.token {
        let e = look.cost.unwrap_or(d.energy);
        let gc = pp(r.min + vec2(14.0, 14.0) * s);
        gem(p, gc, 15.0 * s, alpha(Color32::from_rgb(30, 82, 190), opa), alpha(Color32::from_rgb(185, 212, 255), opa));
        text_rot(
            p,
            gc,
            Align2::CENTER_CENTER,
            &e.to_string(),
            figure(20.0 * s),
            alpha(if look.cheaper { OK } else { Color32::WHITE }, opa),
            a,
        );
        for k in 0..d.power {
            let q = pp(r.min + vec2(36.0 + k as f32 * 13.0, 13.0) * s);
            p.add(Shape::convex_polygon(
                hexagon(q, 6.0 * s),
                alpha(dom_color(d.domain), opa),
                Stroke::new(1.0, alpha(Color32::WHITE, 0.6 * opa)),
            ));
        }
    }
    if d.ctype == CType::Unit {
        let mc = pp(r.max - vec2(14.0, 14.0) * s);
        gem(p, mc, 15.0 * s, alpha(Color32::from_rgb(60, 36, 14), opa), alpha(GOLD, opa));
        text_rot(p, mc, Align2::CENTER_CENTER, &d.might.to_string(), figure(19.0 * s), alpha(Color32::WHITE, opa), a);
    }
    if let Some(rb) = look.ribbon {
        let rr = Rect::from_center_size(pp(pos2(r.max.x - 30.0 * s, r.min.y + 2.0 * s)), vec2(54.0, 14.0) * s);
        p.rect_filled(rr, 4.0 * s, alpha(GOLD, opa));
        p.text(rr.center(), Align2::CENTER_CENTER, rb, bold(8.5 * s), alpha(Color32::from_rgb(36, 24, 0), opa));
    }
}
/// A small picture of a card for lists and feeds: the art cropped to the box (or the card's colours
/// and emblem without art), with a rim in the card's metal. `glow` rings it when hovered.
pub fn thumb(p: &Painter, r: Rect, id: Cid, hover: bool) {
    let d = def(id);
    let rad = (r.width() * 0.12).max(2.0);
    if hover {
        glow(p, r, rad, 0.0, GOLD2, 8.0, 0.9);
    }
    if let Some((t, sz)) = art::get_cid(id) {
        tex_rr(p, r, rad, 0.0, t, art_uv(sz, r.width() / r.height()), Color32::WHITE);
    } else {
        let (top, bot) = card_colors(d);
        grad_rr(p, r, rad, 0.0, mix(top, BG0, 0.05), mix(bot, BG0, 0.45));
        emblem(p, r.center(), r.width().min(r.height()) * 0.62, d, alpha(Color32::WHITE, 0.4), 0.0);
    }
    outline_rr(p, r, rad, 0.0, Stroke::new(1.2, alpha(metal_of(id), if hover { 1.0 } else { 0.8 })));
}
pub fn card_back(p: &Painter, r: Rect, a: f32) {
    let s = r.width() / 150.0;
    shadow(p, r, 9.0 * s, a, 1.0);
    grad_rr(p, r, 9.0 * s, a, Color32::from_rgb(48, 51, 60), Color32::from_rgb(19, 20, 23));
    outline_rr(p, r.shrink(6.0 * s), 6.0 * s, a, Stroke::new(1.5 * s, alpha(GOLD, 0.7)));
    let c = r.center();
    for k in 0..3 {
        p.circle_stroke(
            c,
            r.width() * (0.12 + k as f32 * 0.09),
            Stroke::new(1.5 * s, alpha(GOLD, 0.35 - k as f32 * 0.08)),
        );
    }
    let dpts: Vec<Pos2> = [vec2(0.0, -16.0), vec2(12.0, 0.0), vec2(0.0, 16.0), vec2(-12.0, 0.0)]
        .iter()
        .map(|v| rot(c + *v * s, c, a))
        .collect();
    p.add(Shape::convex_polygon(dpts, alpha(GOLD2, 0.55), Stroke::NONE));
    outline_rr(p, r, 9.0 * s, a, Stroke::new(1.5 * s, alpha(Color32::BLACK, 0.6)));
}

// ---------------------------------------------------------------- unit token on the board
#[derive(Clone, Copy, Default)]
pub struct UnitLook {
    pub glow: Option<Color32>,
    pub selected: bool,
    pub scale: f32,
    pub alpha: f32,
    pub mine: bool,
    pub hover: bool,
    pub ring: Option<Color32>,
    /// the angle to draw at (from `motion::tilt`: an exhausted unit is turned sideways); None: upright,
    /// or a small tilt when exhausted
    pub turn: Option<f32>,
    /// a white flash over the art (just hit), 0..1
    pub flash: f32,
}
pub struct UnitStats {
    pub might: i32,
    pub base: i32,
    pub damage: i32,
    pub exhausted: bool,
    pub kws: Vec<&'static str>,
}

pub fn unit_token(p: &Painter, r0: Rect, id: Cid, st: &UnitStats, look: UnitLook) {
    let d = def(id);
    let sc = if look.scale == 0.0 { 1.0 } else { look.scale };
    let r = r0.scale_from_center(sc).translate(vec2(
        0.0,
        if look.selected {
            -8.0
        } else if look.hover {
            -3.0
        } else {
            0.0
        },
    ));
    let a = look.turn.unwrap_or(if st.exhausted { 0.16 } else { 0.0 });
    let opa = if look.alpha == 0.0 { 1.0 } else { look.alpha };
    let s = r.width() / 100.0;
    let c = r.center();
    let pp = |q: Pos2| rot(q, c, a);
    shadow(p, r, 12.0 * s, a, opa);
    if look.selected {
        glow(p, r, 12.0 * s, a, GOLD2, 16.0 * s, opa);
    } else if let Some(g) = look.glow {
        glow(p, r, 12.0 * s, a, g, 12.0 * s, opa);
    }
    let (top, bot) = card_colors(d);
    // turned sideways already says exhausted: dim only a little then
    let dimf = if st.exhausted {
        if look.turn.is_some() {
            0.22
        } else {
            0.45
        }
    } else {
        0.0
    };
    if let Some((t, sz)) = art::get_cid(id) {
        let v = ((1.0 - dimf * 0.8) * 255.0 * opa) as u8;
        tex_rr(
            p,
            r,
            12.0 * s,
            a,
            t,
            art_uv(sz, r.width() / r.height()),
            Color32::from_rgba_premultiplied(v, v, v, (255.0 * opa) as u8),
        );
        // darken the bottom so the name plate and Might read
        let low = Rect::from_min_max(pos2(r.min.x, r.max.y - 46.0 * s), r.max);
        grad_rr(
            p,
            Rect::from_center_size(pp(low.center()), low.size()),
            12.0 * s,
            a,
            alpha(BG0, 0.0),
            alpha(BG0, 0.75 * opa),
        );
    } else {
        grad_rr(
            p,
            r,
            12.0 * s,
            a,
            alpha(mix(top, BG0, 0.05 + dimf), opa),
            alpha(mix(bot, BG0, 0.45 + dimf * 0.5), opa),
        );
        for k in 0..3 {
            p.circle_stroke(
                pp(c - vec2(0.0, 10.0 * s)),
                r.width() * (0.16 + k as f32 * 0.11),
                Stroke::new(1.0 * s, alpha(Color32::WHITE, 0.07 * opa)),
            );
        }
        emblem(p, pp(c - vec2(0.0, 12.0 * s)), 36.0 * s, d, alpha(Color32::WHITE, 0.32 * opa), a);
    }
    if look.flash > 0.0 {
        grad_rr(
            p,
            r,
            12.0 * s,
            a,
            alpha(Color32::WHITE, 0.75 * look.flash * opa),
            alpha(Color32::from_rgb(255, 120, 90), 0.5 * look.flash * opa),
        );
    }
    // name plate
    let plate =
        Rect::from_min_max(pos2(r.min.x + 5.0 * s, r.max.y - 38.0 * s), pos2(r.max.x - 5.0 * s, r.max.y - 18.0 * s));
    let plate = Rect::from_center_size(pp(plate.center()), plate.size());
    grad_rr(
        p,
        plate,
        5.0 * s,
        a,
        alpha(Color32::from_rgba_unmultiplied(15, 16, 19, 215), opa),
        alpha(Color32::from_rgba_unmultiplied(14, 15, 17, 235), opa),
    );
    text_rot(p, plate.center(), Align2::CENTER_CENTER, d.short, bold(11.5 * s), alpha(TXT, opa), a);
    let border = look.ring.unwrap_or(if look.mine { ME } else { OPP });
    outline_rr(p, r, 12.0 * s, a, Stroke::new(2.0 * s, alpha(mix(border, top, 0.35), 0.95 * opa)));
    // keywords (top-left chips)
    let mut x = r.min.x + 6.0 * s;
    for k in &st.kws {
        let w = 6.0 * s + k.chars().count() as f32 * 6.2 * s;
        let cr = Rect::from_min_size(pos2(x, r.min.y + 6.0 * s), vec2(w, 15.0 * s));
        let rc = Rect::from_center_size(pp(cr.center()), cr.size());
        p.rect_filled(rc, 4.0 * s, alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 190), opa));
        text_rot(p, rc.center(), Align2::CENTER_CENTER, k, bold(9.0 * s), alpha(GOLD2, opa), 0.0);
        x += w + 3.0 * s;
    }
    // might badge
    let mc = pp(pos2(r.max.x - 13.0 * s, r.max.y - 12.0 * s));
    gem(p, mc, 17.0 * s, alpha(Color32::from_rgb(58, 34, 12), opa), alpha(GOLD, opa));
    let mcol = if st.might > st.base {
        OK
    } else if st.might < st.base {
        OPP
    } else {
        Color32::WHITE
    };
    text_rot(p, mc, Align2::CENTER_CENTER, &st.might.to_string(), figure(21.0 * s), alpha(mcol, opa), 0.0);
    if st.damage > 0 {
        let dc = pp(pos2(r.min.x + 13.0 * s, r.max.y - 12.0 * s));
        p.add(Shape::convex_polygon(
            vec![
                dc + vec2(0.0, -16.0) * s,
                dc + vec2(14.0, 0.0) * s,
                dc + vec2(0.0, 16.0) * s,
                dc + vec2(-14.0, 0.0) * s,
            ],
            alpha(Color32::from_rgb(185, 28, 28), opa),
            Stroke::new(2.0 * s, alpha(Color32::from_rgb(252, 165, 165), opa)),
        ));
        text_rot(
            p,
            dc,
            Align2::CENTER_CENTER,
            &format!("-{}", st.damage),
            figure(15.0 * s),
            alpha(Color32::WHITE, opa),
            0.0,
        );
    }
}
// ---------------------------------------------------------------- the table
thread_local! { static CLOTH: std::cell::RefCell<Option<egui::TextureHandle>> = const { std::cell::RefCell::new(None) }; }
/// A tiling cloth weave (grey, made once): the playmat's texture.
fn cloth(ctx: &egui::Context) -> TextureId {
    CLOTH.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            const N: usize = 128;
            let mut seed = 0x2545_F491u32;
            let mut rnd = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed % 1000) as f32 / 1000.0
            };
            // a coarse lattice of random values, smoothly interpolated (wraps), plus fine grain and a weave
            const G: usize = 16;
            let lat: Vec<f32> = (0..G * G).map(|_| rnd()).collect();
            let at = |x: usize, y: usize| lat[(y % G) * G + (x % G)];
            let mut px = Vec::with_capacity(N * N * 4);
            for y in 0..N {
                for x in 0..N {
                    let (fx, fy) = (x as f32 * G as f32 / N as f32, y as f32 * G as f32 / N as f32);
                    let (ix, iy) = (fx as usize, fy as usize);
                    let (tx, ty) = (fx.fract(), fy.fract());
                    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
                    let a = at(ix, iy) + (at(ix + 1, iy) - at(ix, iy)) * sx;
                    let b = at(ix, iy + 1) + (at(ix + 1, iy + 1) - at(ix, iy + 1)) * sx;
                    let blot = a + (b - a) * sy;
                    let weave = if (x / 2 + y / 2) % 2 == 0 { (x % 2) as f32 - 0.5 } else { (y % 2) as f32 - 0.5 };
                    let v = (0.5 + 0.28 * (blot - 0.5) + 0.12 * weave + 0.10 * (rnd() - 0.5)).clamp(0.0, 1.0);
                    let g = (v * 255.0) as u8;
                    px.extend_from_slice(&[g, g, g, 255]);
                }
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([N, N], &px);
            let opts = egui::TextureOptions {
                magnification: egui::TextureFilter::Linear,
                minification: egui::TextureFilter::Linear,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            };
            *c = Some(ctx.load_texture("cloth", img, opts));
        }
        c.as_ref().unwrap().id()
    })
}
/// The playmat: dark cloth under a warm lamp, darker towards the edges.
pub fn mat(p: &Painter, r: Rect) {
    grad_rr(p, r, 0.0, 0.0, Color32::from_rgb(30, 32, 37), Color32::from_rgb(12, 14, 18));
    let mut m = Mesh::with_texture(cloth(p.ctx()));
    let texel = 2.0; // screen px per texel
    m.add_rect_with_uv(
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(r.width() / (128.0 * texel), r.height() / (128.0 * texel))),
        Color32::from_rgba_premultiplied(20, 20, 20, 20),
    );
    p.add(Shape::mesh(m));
    let lamp = pos2(r.center().x, r.top() + r.height() * 0.42);
    let rad = r.width().max(r.height()) * 0.62;
    for k in 0..10 {
        p.circle_filled(lamp, rad * (1.0 - k as f32 * 0.085), alpha(Color32::from_rgb(255, 214, 160), 0.010));
    }
    for k in 0..10 {
        let e = k as f32 * 16.0;
        outline_rr(p, r.shrink(e), 0.0, 0.0, Stroke::new(16.0, alpha(Color32::BLACK, 0.06 * (1.0 - k as f32 / 10.0))));
    }
}
/// A zone printed on the mat: a faint ink outline, tinted by whose it is (lit when it can be chosen).
pub fn printed_zone(p: &Painter, r: Rect, col: Color32, lit: bool, now: f64) {
    if lit {
        glow(p, r, 14.0, 0.0, OK, 14.0, 0.7 + 0.3 * (now as f32 * 4.0).sin());
    }
    p.add(Shape::convex_polygon(rr_points(r, 14.0, 0.0), alpha(col, 0.035), Stroke::NONE));
    outline_rr(
        p,
        r,
        14.0,
        0.0,
        Stroke::new(
            if lit { 1.6 } else { 1.0 },
            if lit { OK } else { alpha(mix(col, Color32::from_rgb(230, 220, 200), 0.6), 0.16) },
        ),
    );
}
/// A rune: a small card in its domain's colours with the rune's mark. Exhausted runes are turned
/// sideways by the caller (`angle`) and dimmed here.
pub fn rune_card(p: &Painter, r: Rect, d: Dom, exhausted: bool, angle: f32) {
    let s = r.width() / 20.0;
    let col = dom_color(Some(d));
    let dim = if exhausted { 0.35 } else { 0.0 };
    shadow(p, r, 3.0 * s, angle, 0.7);
    grad_rr(p, r, 3.0 * s, angle, mix(mix(col, Color32::WHITE, 0.15), BG0, dim), mix(mix(col, BG0, 0.55), BG0, dim));
    outline_rr(
        p,
        r.shrink(2.0 * s),
        2.0 * s,
        angle,
        Stroke::new(0.8 * s, alpha(Color32::WHITE, if exhausted { 0.15 } else { 0.45 })),
    );
    let c = r.center();
    p.add(Shape::convex_polygon(
        hexagon(c, 4.6 * s).into_iter().map(|q| rot(q, c, angle)).collect(),
        alpha(Color32::WHITE, if exhausted { 0.25 } else { 0.85 }),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        hexagon(c, 2.2 * s).into_iter().map(|q| rot(q, c, angle)).collect(),
        alpha(mix(col, BG0, 0.3), if exhausted { 0.4 } else { 1.0 }),
        Stroke::NONE,
    ));
    outline_rr(p, r, 3.0 * s, angle, Stroke::new(1.0, alpha(Color32::BLACK, 0.6)));
}
/// A pile of cards seen from above: as many edges as it has cards (up to a few), the top card
/// face up (`top`) or a card back, and the count on it. An empty pile is a faint printed slot.
pub fn pile(p: &Painter, r: Rect, n: usize, top: Option<Cid>, hover: bool) {
    if n == 0 {
        outline_rr(
            p,
            r,
            6.0,
            0.0,
            Stroke::new(1.0, alpha(Color32::from_rgb(230, 220, 200), if hover { 0.35 } else { 0.14 })),
        );
        return;
    }
    let layers = (n as f32 / 6.0).ceil().clamp(1.0, 5.0) as usize;
    for j in (1..layers).rev() {
        let rr = r.translate(vec2(j as f32 * 1.2, j as f32 * 1.6));
        p.add(Shape::convex_polygon(
            rr_points(rr, 6.0, 0.0),
            Color32::from_rgb(22, 24, 28),
            Stroke::new(1.0, alpha(Color32::BLACK, 0.7)),
        ));
    }
    match top {
        Some(id) => card_face(p, r, id, CardLook { glow: hover.then_some(GOLD2), dim: !hover, ..Default::default() }),
        None => {
            card_back(p, r, 0.0);
            if hover {
                glow(p, r, 6.0, 0.0, GOLD2, 8.0, 0.8);
            }
        }
    }
    let b = Rect::from_center_size(pos2(r.center().x, r.bottom() - 2.0), vec2(26.0, 17.0));
    p.add(Shape::convex_polygon(rr_points(b, 8.5, 0.0), alpha(BG0, 0.94), Stroke::new(1.0, alpha(GOLD, 0.6))));
    p.text(b.center(), Align2::CENTER_CENTER, n.to_string(), bold(12.0), TXT);
}
/// A unit burning away: it darkens and shrinks while embers rise off it. `t` runs 0..1.
pub fn burn_away(p: &Painter, r: Rect, id: Cid, mine: bool, t: f32, seed: u32) {
    let t = t.clamp(0.0, 1.0);
    let fade = (1.0 - t).powf(1.4);
    let rr = Rect::from_center_size(r.center() + vec2(0.0, 6.0 * t), r.size() * (1.0 - 0.18 * t));
    unit_token(
        p,
        rr,
        id,
        &UnitStats { might: 0, base: 0, damage: 0, exhausted: false, kws: vec![] },
        UnitLook { alpha: fade.max(0.01), mine, flash: (1.0 - t * 3.0).max(0.0), ..Default::default() },
    );
    // a scorch from the bottom up
    let h = rr.height() * (t * 1.3).min(1.0);
    let scorch = Rect::from_min_max(pos2(rr.min.x, rr.max.y - h), rr.max);
    grad_rr(
        p,
        scorch,
        12.0 * rr.width() / 100.0,
        0.0,
        alpha(Color32::from_rgb(40, 14, 6), 0.0),
        alpha(Color32::from_rgb(20, 8, 4), 0.85 * fade),
    );
    embers(p, rr, t, seed, Color32::from_rgb(255, 160, 70));
}
/// Sparks rising from a rect (deterministic for a seed); `t` 0..1.
pub fn embers(p: &Painter, r: Rect, t: f32, seed: u32, col: Color32) {
    let mut x = seed.wrapping_mul(2654435761).max(1);
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x % 10_000) as f32 / 10_000.0
    };
    for _ in 0..22 {
        let (u, v, sp, delay, sz) = (rnd(), rnd(), rnd(), rnd() * 0.35, 1.2 + rnd() * 2.6);
        let tt = ((t - delay) / (1.0 - delay)).clamp(0.0, 1.0);
        if tt <= 0.0 || tt >= 1.0 {
            continue;
        }
        let start = pos2(r.min.x + u * r.width(), r.max.y - v * r.height() * 0.8);
        let q = start + vec2((u - 0.5) * 30.0 * tt + (tt * 9.0 + u * 6.0).sin() * 4.0, -(40.0 + sp * 70.0) * tt);
        let a = (1.0 - tt).powf(0.8);
        p.circle_filled(q, sz * 2.6, alpha(col, 0.18 * a));
        p.circle_filled(q, sz, alpha(mix(col, Color32::WHITE, 0.4), 0.95 * a));
    }
}
/// A spark of light thrown from one place to another (a point being scored): `t` 0..1.
pub fn spark(p: &Painter, at: Pos2, col: Color32, t: f32) {
    let a = if t < 0.85 { 1.0 } else { (1.0 - t) / 0.15 };
    for (rad, op) in [(22.0, 0.10), (13.0, 0.22), (7.0, 0.55)] {
        p.circle_filled(at, rad, alpha(col, op * a));
    }
    p.circle_filled(at, 3.5, alpha(Color32::WHITE, a));
}
// ---------------------------------------------------------------- buttons & chips
// Button hierarchy (one look per job, so a glance tells what a control does):
//   accent()   primary: the one next action on a screen. Flat orange, dark label.
//   slate()    secondary: other actions. Dark fill, dark-gold rim.
//   ghost()    tertiary: small, frequent, low-stakes (copy, toggles, refresh). Label only until hovered.
//   option()   an unchosen option in a set (filters, difficulty, format). Hairline chip, muted label.
//   selected() the chosen option in a set. Lit chip, gold rim, pale-gold label, gold underline.
//   red()      destroys or leaves.
// ---------------------------------------------------------------- the phone's game style
// On a phone the same pieces are drawn as a mobile card game's: chunky buttons with a bevel and a
// lip that press in under your finger, rounded framed panels, rows like cards. The desktop keeps
// the flat client style. `set_game_style` is called once a frame with the form and where a finger
// is pressing (if it is), so every screen picks the style up without knowing about it.
thread_local! {
    static GAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PRESS: std::cell::Cell<Option<Pos2>> = const { std::cell::Cell::new(None) };
}
pub fn set_game_style(on: bool, press: Option<Pos2>) {
    GAME.with(|g| g.set(on));
    PRESS.with(|p| p.set(press));
}
pub fn game_style() -> bool {
    GAME.with(|g| g.get())
}
/// A finger is pressing inside `r` right now (phone).
pub fn pressed(r: Rect) -> bool {
    PRESS.with(|p| p.get()).is_some_and(|q| r.contains(q))
}
/// Game-style button faces: (top, bottom, lip under it, rim, label).
fn game_face(fill: (Color32, Color32)) -> (Color32, Color32, Color32, Color32, Color32) {
    if fill == accent() {
        (
            Color32::from_rgb(255, 186, 84),
            Color32::from_rgb(236, 112, 18),
            Color32::from_rgb(150, 62, 6),
            alpha(Color32::from_rgb(255, 228, 170), 0.85),
            ON_ACCENT,
        )
    } else if fill == selected() {
        (Color32::from_rgb(86, 70, 38), Color32::from_rgb(48, 38, 20), Color32::from_rgb(26, 20, 10), GOLD, GOLD2)
    } else if fill == red() {
        (
            Color32::from_rgb(204, 62, 58),
            Color32::from_rgb(140, 30, 34),
            Color32::from_rgb(76, 12, 16),
            alpha(Color32::from_rgb(255, 170, 160), 0.7),
            Color32::WHITE,
        )
    } else if fill == option() {
        (
            Color32::from_rgb(34, 36, 42),
            Color32::from_rgb(18, 20, 25),
            Color32::from_rgb(7, 8, 10),
            alpha(GOLD_DK, 0.7),
            DIM,
        )
    } else {
        (
            Color32::from_rgb(52, 56, 65),
            Color32::from_rgb(26, 29, 35),
            Color32::from_rgb(9, 10, 13),
            alpha(GOLD, 0.75),
            TXT,
        )
    }
}
/// A game button: soft shadow, a darker lip under the face (the face sinks onto it while pressed),
/// a top-lit gradient face, a gold rim, a bevel highlight, a bold label.
fn game_button(
    p: &Painter,
    r: Rect,
    label: &str,
    fill: (Color32, Color32),
    text: Color32,
    hovered: bool,
    enabled: bool,
    pulse: f32,
) {
    let rad = (r.height() * 0.3).clamp(6.0, 14.0);
    let ghost_b = fill == ghost();
    let down = enabled && pressed(r);
    let lip = if r.height() >= 30.0 { 4.0 } else { 3.0 };
    if ghost_b {
        if down || (hovered && enabled) {
            p.rect_filled(r, rad, alpha(Color32::from_rgb(60, 80, 104), if down { 0.55 } else { 0.3 }));
        }
        if !label.is_empty() {
            let label = btn_case(label);
            let size = (r.height() * 0.38).clamp(11.5, 16.0);
            let w = spaced_width(p, &label, size);
            let size = if w > r.width() - 10.0 { (size * (r.width() - 10.0) / w).max(9.0) } else { size };
            spaced(
                p,
                r.center(),
                Align2::CENTER_CENTER,
                &label,
                size,
                if !enabled {
                    alpha(DIM, 0.6)
                } else if text != TXT {
                    text
                } else {
                    GOLD2
                },
            );
        }
        return;
    }
    let (top, bot, lipc, rim, lab) = game_face(fill);
    let face = Rect::from_min_max(
        r.min + vec2(0.0, if down { lip * 0.75 } else { 0.0 }),
        r.max - vec2(0.0, if down { lip * 0.25 } else { lip }),
    );
    if !enabled {
        grad_rr(
            p,
            Rect::from_min_max(r.min, r.max - vec2(0.0, lip * 0.5)),
            rad,
            0.0,
            Color32::from_rgb(28, 30, 34),
            Color32::from_rgb(19, 20, 24),
        );
        outline_rr(
            p,
            Rect::from_min_max(r.min, r.max - vec2(0.0, lip * 0.5)),
            rad,
            0.0,
            Stroke::new(1.0, alpha(LINE, 0.7)),
        );
    } else {
        if pulse > 0.0 {
            glow(p, r, rad, 0.0, ACCENT, 16.0, pulse);
        }
        shadow(p, r.shrink(2.0), rad, 0.0, 0.7);
        grad_rr(p, Rect::from_min_max(pos2(r.left(), face.top() + lip), r.max), rad, 0.0, lipc, lipc);
        let (t, b) = if down {
            (mix(top, bot, 0.35), mix(bot, Color32::BLACK, 0.12))
        } else if hovered {
            (mix(top, Color32::WHITE, 0.08), bot)
        } else {
            (top, bot)
        };
        grad_rr(p, face, rad, 0.0, t, b);
        // the bevel: a light line just inside the top edge
        p.line_segment(
            [face.left_top() + vec2(rad * 0.8, 1.5), face.right_top() + vec2(-rad * 0.8, 1.5)],
            Stroke::new(1.2, alpha(Color32::WHITE, if fill == accent() { 0.55 } else { 0.16 })),
        );
        outline_rr(p, face, rad, 0.0, Stroke::new(if fill == selected() { 1.6 } else { 1.0 }, rim));
    }
    if !label.is_empty() {
        let label = btn_case(label);
        let size = (face.height() * 0.4).clamp(12.0, if fill == accent() { 19.0 } else { 16.0 });
        let w = spaced_width(p, &label, size);
        let size = if w > face.width() - 14.0 { (size * (face.width() - 14.0) / w).max(9.0) } else { size };
        let col = if !enabled {
            alpha(DIM, 0.55)
        } else if fill == slate() && text != TXT {
            text
        } else if fill == option() && text != TXT && text != DIM {
            text
        } else {
            lab
        };
        // (a dark label gets no shadow; a light one a soft drop to sit on the gradient)
        if col.r() as u32 + col.g() as u32 + col.b() as u32 > 300 {
            spaced(p, face.center() + vec2(0.0, 1.2), Align2::CENTER_CENTER, &label, size, alpha(Color32::BLACK, 0.45));
        }
        spaced(p, face.center(), Align2::CENTER_CENTER, &label, size, col);
    }
}

pub fn accent() -> (Color32, Color32) {
    (ACCENT_FLAT, ACCENT_FLAT)
}
pub fn selected() -> (Color32, Color32) {
    (Color32::from_rgb(40, 43, 50), Color32::from_rgb(40, 43, 50))
}
pub fn slate() -> (Color32, Color32) {
    (Color32::from_rgb(26, 28, 33), Color32::from_rgb(26, 28, 33))
}
pub fn red() -> (Color32, Color32) {
    (Color32::from_rgb(150, 34, 40), Color32::from_rgb(150, 34, 40))
}
pub fn ghost() -> (Color32, Color32) {
    (Color32::from_rgba_premultiplied(0, 0, 0, 1), Color32::from_rgba_premultiplied(0, 0, 0, 1))
}
pub fn option() -> (Color32, Color32) {
    (Color32::from_rgb(14, 15, 18), Color32::from_rgb(14, 15, 18))
}
const ACCENT_FLAT: Color32 = Color32::from_rgb(255, 150, 50);

/// Button labels are set in Title Case: easier to read than capitals at a glance, and it keeps
/// letter-spaced capitals for the small section labels only. Labels written in capitals are converted
/// (acronyms and "Bo3" kept); labels written in mixed case are taken as written.
pub fn btn_case(s: &str) -> String {
    if s.chars().any(|c| c.is_lowercase()) {
        return s.to_string();
    }
    const SMALL: [&str; 15] =
        ["a", "an", "the", "of", "for", "to", "and", "or", "in", "at", "by", "as", "from", "with", "per"];
    const KEEP: [&str; 9] = ["AI", "TTS", "FFA", "OK", "TCG", "CSV", "PNG", "URL", "ID"];
    let mut out = String::with_capacity(s.len());
    let mut first = true;
    for (i, w) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let core: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
        let lower = w.to_lowercase();
        let t = if core.is_empty() {
            w.to_string()
        } else if KEEP.contains(&core.as_str()) {
            w.to_string()
        } else if core == "BO3" {
            w.replace("BO3", "Bo3")
        } else if core.chars().any(|c| c.is_ascii_digit()) {
            lower
        } else if core == "VS" {
            lower
        } else if !first && SMALL.contains(&core.to_lowercase().as_str()) {
            lower
        } else {
            let mut c = lower.chars();
            let mut o = String::new();
            let mut done = false;
            for ch in c.by_ref() {
                if !done && ch.is_alphabetic() {
                    o.extend(ch.to_uppercase());
                    done = true;
                } else {
                    o.push(ch);
                }
            }
            o
        };
        out.push_str(&t);
        if !core.is_empty() {
            first = false;
        }
        if w.ends_with(':') || w == "·" || w == "—" || w == "/" {
            first = true;
        }
    }
    out
}

/// A flat button, Riot style: one solid fill, a thin rim, a Title Case label (see the styles above).
pub fn button_look(
    p: &Painter,
    r: Rect,
    label: &str,
    fill: (Color32, Color32),
    text: Color32,
    hovered: bool,
    enabled: bool,
    pulse: f32,
) {
    if game_style() {
        return game_button(p, r, label, fill, text, hovered, enabled, pulse);
    }
    let is_accent = fill == accent();
    let is_sel = fill == selected();
    let is_red = fill == red();
    let is_ghost = fill == ghost();
    let is_opt = fill == option();
    let rad = 2.0;
    if enabled && pulse > 0.0 {
        glow(p, r, rad, 0.0, ACCENT, 14.0, pulse);
    }
    let base = fill.0;
    let c = if is_ghost {
        if hovered && enabled {
            alpha(Color32::from_rgb(50, 53, 62), 0.55)
        } else {
            Color32::TRANSPARENT
        }
    } else if !enabled {
        mix(slate().0, BG0, 0.4)
    } else if hovered {
        if is_accent {
            Color32::from_rgb(255, 168, 84)
        } else if is_red {
            mix(base, Color32::WHITE, 0.10)
        } else if is_opt {
            Color32::from_rgb(24, 26, 30)
        } else {
            Color32::from_rgb(41, 43, 50)
        }
    } else {
        base
    };
    p.rect_filled(r, rad, c);
    let rim = if is_ghost {
        Color32::TRANSPARENT
    } else if !enabled {
        alpha(LINE, 0.6)
    } else if is_accent {
        if hovered {
            GOLD2
        } else {
            alpha(GOLD, 0.0)
        }
    } else if is_red {
        mix(base, Color32::WHITE, 0.25)
    } else if is_sel {
        GOLD
    } else if is_opt {
        if hovered {
            GOLD_DK
        } else {
            alpha(LINE, 0.9)
        }
    } else if hovered {
        GOLD
    } else {
        alpha(GOLD_DK, 0.75)
    };
    if rim != Color32::TRANSPARENT {
        p.rect_stroke(r, rad, Stroke::new(1.0, rim), egui::StrokeKind::Inside);
    }
    if is_sel && enabled {
        p.rect_filled(
            Rect::from_min_max(pos2(r.left() + 1.0, r.bottom() - 3.0), pos2(r.right() - 1.0, r.bottom() - 1.0)),
            0.0,
            GOLD,
        );
    }
    let col = if !enabled {
        alpha(DIM, 0.6)
    } else if is_accent {
        ON_ACCENT
    } else if is_sel {
        GOLD2
    } else if is_ghost || is_opt {
        if hovered {
            TXT
        } else if text != TXT {
            text
        } else {
            DIM
        }
    } else if hovered {
        TXT
    } else {
        mix(text, GOLD2, 0.2)
    };
    if !label.is_empty() {
        let label = btn_case(label);
        let size = (r.height() * 0.36).clamp(11.5, 15.0);
        let w = spaced_width(p, &label, size);
        let size = if w > r.width() - 12.0 { (size * (r.width() - 12.0) / w).max(9.0) } else { size };
        spaced(p, r.center(), Align2::CENTER_CENTER, &label, size, col);
        if is_ghost && hovered && enabled {
            let lw = spaced_width(p, &label, size);
            p.line_segment(
                [
                    pos2(r.center().x - lw / 2.0, r.center().y + size * 0.72),
                    pos2(r.center().x + lw / 2.0, r.center().y + size * 0.72),
                ],
                Stroke::new(1.0, alpha(GOLD, 0.6)),
            );
        }
    }
}
fn spaced_job(text: &str, size: f32, color: Color32) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat { font_id: ui_font(size * 1.08), color, extra_letter_spacing: size * 0.02, ..Default::default() },
    );
    job
}
fn spaced_width(p: &Painter, text: &str, size: f32) -> f32 {
    p.layout_job(spaced_job(text, size, TXT)).size().x
}
/// Width a button needs for its label at the standard size (label + padding), for laying out rows.
pub fn btn_width(p: &Painter, label: &str, h: f32) -> f32 {
    spaced_width(p, &btn_case(label), (h * 0.36).clamp(11.5, 15.0)) + 36.0
}
/// Button-label text (Inter Tight SemiBold, lightly tracked), as written.
pub fn spaced(p: &Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) -> Rect {
    let g = p.layout_job(spaced_job(text, size, color));
    let r = anchor.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}

/// Raised surface: flat navy, a dark-gold hairline frame, a faint lit top edge. Square-cut
/// like the League client (the radius argument is capped at 3).
pub fn panel(p: &Painter, r: Rect, rad: f32, edge: Color32) {
    if game_style() {
        return game_panel(p, r, rad, edge);
    }
    let rad = rad.min(3.0);
    shadow(p, r, rad, 0.0, 0.8);
    grad_rr(p, r, rad, 0.0, Color32::from_rgb(21, 22, 26), Color32::from_rgb(11, 12, 14));
    let edge = if edge == LINE { LINE } else { edge };
    outline_rr(p, r, rad, 0.0, Stroke::new(1.2, edge));
    outline_rr(p, r.shrink(3.0), rad, 0.0, Stroke::new(1.0, alpha(GOLD, 0.06)));
    p.line_segment(
        [r.left_top() + vec2(rad + 1.0, 0.8), r.right_top() + vec2(-rad - 1.0, 0.8)],
        Stroke::new(1.0, alpha(GOLD, 0.35)),
    );
}
/// The game style's panel: rounded, a deep navy gradient, a gold frame with a fainter inner line,
/// a lit top edge, a soft shadow.
fn game_panel(p: &Painter, r: Rect, rad: f32, edge: Color32) {
    let rad = rad.clamp(10.0, 16.0);
    shadow(p, r, rad, 0.0, 1.0);
    grad_rr(p, r, rad, 0.0, Color32::from_rgb(35, 37, 43), Color32::from_rgb(15, 17, 21));
    let edge = if edge == LINE { alpha(GOLD_DK, 0.9) } else { edge };
    outline_rr(p, r, rad, 0.0, Stroke::new(1.5, edge));
    outline_rr(p, r.shrink(4.0), (rad - 4.0).max(2.0), 0.0, Stroke::new(1.0, alpha(GOLD, 0.10)));
    p.line_segment(
        [r.left_top() + vec2(rad, 1.6), r.right_top() + vec2(-rad, 1.6)],
        Stroke::new(1.0, alpha(GOLD2, 0.28)),
    );
}
/// An empty card slot (no legend yet, no champion): a thin frame, or in the game style a rounded
/// dashed slot with a faint card shape in it.
pub fn card_slot(p: &Painter, r: Rect) {
    if !game_style() {
        p.rect_stroke(r, 2.0, Stroke::new(1.0, alpha(GOLD_DK, 0.7)), egui::StrokeKind::Inside);
        return;
    }
    let rad = (r.width() * 0.08).clamp(4.0, 10.0);
    p.rect_filled(r, rad, alpha(Color32::from_rgb(8, 9, 10), 0.6));
    // dashes around the edge
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b - a).length();
        let n = (len / 9.0).floor().max(1.0) as usize;
        for k in 0..n {
            let t0 = k as f32 / n as f32;
            let t1 = t0 + 0.55 / n as f32;
            p.line_segment([a + (b - a) * t0, a + (b - a) * t1], Stroke::new(1.2, alpha(GOLD, 0.55)));
        }
    }
    p.circle_stroke(r.center() - vec2(0.0, r.height() * 0.12), r.width() * 0.18, Stroke::new(1.0, alpha(GOLD, 0.25)));
}
/// A gold-framed plate for a title (the game style's headings).
pub fn plate(p: &Painter, r: Rect) {
    let rad = (r.height() * 0.5).min(14.0);
    grad_rr(p, r, rad, 0.0, Color32::from_rgb(40, 34, 22), Color32::from_rgb(18, 15, 10));
    outline_rr(p, r, rad, 0.0, Stroke::new(1.2, GOLD));
    outline_rr(p, r.shrink(3.0), (rad - 3.0).max(2.0), 0.0, Stroke::new(1.0, alpha(GOLD2, 0.18)));
}
/// A round gold-rimmed medallion (icons, portraits, the back button).
pub fn medallion(p: &Painter, c: Pos2, rad: f32, lit: bool) {
    p.circle_filled(c + vec2(0.0, 2.5), rad + 1.5, alpha(Color32::BLACK, 0.45));
    let steps = 6;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        p.circle_filled(
            c - vec2(0.0, rad * 0.25 * (1.0 - t)),
            rad * (1.0 - 0.12 * t),
            mix(Color32::from_rgb(56, 60, 70), Color32::from_rgb(18, 20, 25), t),
        );
    }
    p.circle_stroke(c, rad, Stroke::new(if lit { 2.0 } else { 1.4 }, if lit { GOLD2 } else { GOLD }));
    p.circle_stroke(c, rad - 3.0, Stroke::new(1.0, alpha(GOLD, if lit { 0.4 } else { 0.18 })));
}
/// The client shell: a panel with a doubled gold frame and hextech corner pieces.
pub fn frame(p: &Painter, r: Rect, lit: bool) {
    if game_style() {
        return game_panel(p, r, 16.0, if lit { GOLD } else { alpha(GOLD_DK, 0.9) });
    }
    panel(p, r, 2.0, if lit { GOLD } else { GOLD_DK });
    outline_rr(p, r.expand(3.5), 3.0, 0.0, Stroke::new(1.0, alpha(if lit { GOLD } else { GOLD_DK }, 0.55)));
    filigree(p, r, 16.0, if lit { GOLD2 } else { GOLD });
}
/// Hextech corner pieces: an angled gold bracket with a small diamond, on each corner.
pub fn filigree(p: &Painter, r: Rect, len: f32, col: Color32) {
    let st = Stroke::new(2.0, col);
    for (c, dx, dy) in [
        (r.left_top(), 1.0, 1.0),
        (r.right_top(), -1.0, 1.0),
        (r.left_bottom(), 1.0, -1.0),
        (r.right_bottom(), -1.0, -1.0),
    ] {
        let o = c + vec2(dx * -3.5, dy * -3.5);
        p.add(Shape::line(
            vec![
                o + vec2(dx * (len + 6.0), 0.0),
                o + vec2(dx * 6.0, 0.0),
                o,
                o + vec2(0.0, dy * 6.0),
                o + vec2(0.0, dy * (len + 6.0)),
            ],
            PathStroke::from(st),
        ));
        let d = o + vec2(dx * 7.0, dy * 7.0);
        p.add(Shape::convex_polygon(
            vec![d + vec2(0.0, -3.0), d + vec2(3.0, 0.0), d + vec2(0.0, 3.0), d + vec2(-3.0, 0.0)],
            col,
            Stroke::NONE,
        ));
    }
}
/// A centred gold rule with a diamond in the middle (under titles, between sections).
pub fn divider(p: &Painter, c: Pos2, half: f32, col: Color32) {
    p.line_segment([c - vec2(half, 0.0), c - vec2(7.0, 0.0)], Stroke::new(1.0, alpha(col, 0.8)));
    p.line_segment([c + vec2(7.0, 0.0), c + vec2(half, 0.0)], Stroke::new(1.0, alpha(col, 0.8)));
    p.add(Shape::convex_polygon(
        vec![c + vec2(0.0, -4.0), c + vec2(4.0, 0.0), c + vec2(0.0, 4.0), c + vec2(-4.0, 0.0)],
        col,
        Stroke::NONE,
    ));
}
/// Small uppercase label with letter spacing (Inter Bold), for section and zone names.
pub fn label(p: &Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) -> Rect {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat { font_id: ui_font(size * 1.08), color, extra_letter_spacing: size * 0.12, ..Default::default() },
    );
    let g = p.layout_job(job);
    let r = anchor.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}
/// Section heading in the display face with a short gold rule after it.
pub fn heading(p: &Painter, pos: Pos2, text: &str, size: f32, rule_to: Option<f32>) -> Rect {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat {
            font_id: display(size * 0.86),
            color: GOLD2,
            extra_letter_spacing: size * 0.06,
            ..Default::default()
        },
    );
    let g = p.layout_job(job);
    let r = Align2::LEFT_CENTER.anchor_size(pos, g.size());
    p.galley(r.min, g, GOLD2);
    if let Some(x) = rule_to {
        if x > r.right() + 20.0 {
            p.line_segment(
                [pos2(r.right() + 12.0, r.center().y), pos2(x, r.center().y)],
                Stroke::new(1.0, alpha(GOLD, 0.35)),
            );
        }
    }
    r
}

// ---------------------------------------------------------------- catalog card face (any card, scripted or not)
use rb_engine::catalog::CardData;

pub fn cat_ctype(c: &CardData) -> CType {
    match c.ctype.as_str() {
        "Spell" => CType::Spell,
        "Gear" => CType::Gear,
        "Legend" => CType::Legend,
        "Battlefield" => CType::Battlefield,
        _ => CType::Unit,
    }
}
pub fn cat_colors(c: &CardData) -> (Color32, Color32) {
    let d = c.doms();
    let a = dom_color(d.first().copied());
    let b = d.get(1).map(|x| dom_color(Some(*x))).unwrap_or_else(|| mix(a, BG0, 0.62));
    (a, b)
}
pub fn cat_type_line(c: &CardData) -> String {
    let mut v: Vec<String> = c.supers.iter().filter(|s| *s != "Basic").cloned().collect();
    v.push(c.ctype.clone());
    if !c.domains.is_empty() {
        v.push(c.domains.join("/"));
    }
    v.join(" · ")
}

/// Card face drawn from the snapshot. `look.dim` greys it out (used for cards without a script).
#[allow(dead_code)]
pub fn cat_face(p: &Painter, r: Rect, c: &CardData, look: CardLook) {
    cat_face_code(p, r, c, &c.key, look)
}
/// Card face for a specific printing (alt arts show as alt arts).
pub fn cat_face_code(p: &Painter, r: Rect, c: &CardData, code: &str, look: CardLook) {
    if let Some((t, sz)) = art::get(code) {
        return scan_face(p, r, 0.0, t, sz, &look, c.energy);
    }
    let s = r.width() / 150.0;
    let rad = 10.0 * s;
    let opa = if look.alpha == 0.0 { 1.0 } else { look.alpha };
    shadow(p, r, rad, 0.0, opa);
    if let Some(gc) = look.glow {
        glow(p, r, rad, 0.0, gc, 14.0 * s, opa);
    }
    let (top, bot) = cat_colors(c);
    let dimf = if look.dim { 0.6 } else { 0.0 };
    grad_rr(p, r, rad, 0.0, alpha(mix(mix(top, Color32::WHITE, 0.12), BG0, dimf), opa), alpha(BG0, opa));
    let art = Rect::from_min_max(r.min + vec2(7.0, 7.0) * s, pos2(r.max.x - 7.0 * s, r.min.y + r.height() * 0.5));
    grad_rr(p, art, 7.0 * s, 0.0, alpha(mix(top, BG0, 0.05 + dimf), opa), alpha(mix(bot, BG0, 0.35 + dimf), opa));
    for k in 0..4 {
        let rr = art.height() * (0.18 + k as f32 * 0.12);
        p.circle_stroke(art.center(), rr, Stroke::new(1.2 * s, alpha(Color32::WHITE, 0.07 * opa)));
    }
    emblem_t(
        p,
        art.center() + vec2(0.0, -2.0 * s),
        46.0 * s,
        cat_ctype(c),
        c.is_token(),
        c.is_champion_unit(),
        alpha(Color32::WHITE, 0.32 * opa),
        0.0,
    );
    let ban = Rect::from_min_max(
        pos2(r.min.x + 4.0 * s, art.max.y - 13.0 * s),
        pos2(r.max.x - 4.0 * s, art.max.y + 13.0 * s),
    );
    grad_rr(p, ban, 5.0 * s, 0.0, alpha(Color32::from_rgb(39, 41, 48), opa), alpha(Color32::from_rgb(19, 20, 24), opa));
    outline_rr(p, ban, 5.0 * s, 0.0, Stroke::new(1.0 * s, alpha(metal(&c.rarity), 0.85 * opa)));
    let room = ban.width() - 10.0 * s;
    let cands = [
        (c.full.as_str(), 12.5),
        (c.full.as_str(), 10.5),
        (c.full.as_str(), 9.0),
        (c.name.as_str(), 11.0),
        (c.name.as_str(), 9.0),
    ];
    let (nm, fs) = cands
        .into_iter()
        .find(|(n, f)| p.layout_no_wrap(n.to_string(), bold(f * s), TXT).size().x <= room)
        .unwrap_or((c.name.as_str(), 8.5));
    text_rot(
        &p.with_clip_rect(ban.intersect(p.clip_rect())),
        ban.center(),
        Align2::CENTER_CENTER,
        nm,
        bold(fs * s),
        alpha(if look.dim { DIM } else { TXT }, opa),
        0.0,
    );
    text_rot(
        p,
        pos2(r.center().x, ban.max.y + 9.0 * s),
        Align2::CENTER_CENTER,
        &cat_type_line(c),
        body(9.0 * s),
        alpha(DIM, opa),
        0.0,
    );
    let tr =
        Rect::from_min_max(pos2(r.min.x + 9.0 * s, ban.max.y + 17.0 * s), pos2(r.max.x - 9.0 * s, r.max.y - 9.0 * s));
    grad_rr(
        p,
        tr,
        5.0 * s,
        0.0,
        alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 120), opa),
        alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 160), opa),
    );
    let txt = c.pretty_text();
    // shrink the rules text until it fits the box
    let mut fsz = 10.0 * s;
    let room_h = tr.height() - if c.is_unit() { 16.0 * s } else { 6.0 * s }; // keep clear of the Might gem
    while fsz > 6.5 * s && p.layout(txt.clone(), body(fsz), TXT, tr.width() - 10.0 * s).size().y > room_h {
        fsz -= 0.5 * s;
    }
    text_wrap(
        &p.with_clip_rect(tr.intersect(p.clip_rect())),
        tr.min + vec2(5.0, 4.0) * s,
        tr.width() - 10.0 * s,
        &txt,
        body(fsz),
        alpha(Color32::from_rgb(232, 228, 214), opa * if look.dim { 0.7 } else { 1.0 }),
        0.0,
        r.center(),
    );
    outline_rr(p, r, rad, 0.0, Stroke::new(2.0 * s, alpha(metal(&c.rarity), 0.95 * opa)));
    if let Some(e) = c.energy.filter(|_| !c.is_legend() && !c.is_battlefield() && !c.is_rune()) {
        let gc = r.min + vec2(14.0, 14.0) * s;
        gem(p, gc, 15.0 * s, alpha(Color32::from_rgb(30, 82, 190), opa), alpha(Color32::from_rgb(185, 212, 255), opa));
        text_rot(p, gc, Align2::CENTER_CENTER, &e.to_string(), figure(20.0 * s), alpha(Color32::WHITE, opa), 0.0);
        let pd = c.doms().first().copied();
        for k in 0..c.power.unwrap_or(0) {
            let q = r.min + vec2(36.0 + k as f32 * 13.0, 13.0) * s;
            p.add(Shape::convex_polygon(
                hexagon(q, 6.0 * s),
                alpha(dom_color(pd), opa),
                Stroke::new(1.0, alpha(Color32::WHITE, 0.6 * opa)),
            ));
        }
    }
    if let (true, Some(m)) = (c.is_unit(), c.might) {
        let mc = r.max - vec2(14.0, 14.0) * s;
        gem(p, mc, 15.0 * s, alpha(Color32::from_rgb(60, 36, 14), opa), alpha(GOLD, opa));
        text_rot(p, mc, Align2::CENTER_CENTER, &m.to_string(), figure(19.0 * s), alpha(Color32::WHITE, opa), 0.0);
    }
    if let Some(rb) = look.ribbon {
        let w = (p.layout_no_wrap(rb.to_string(), bold(8.5 * s), TXT).size().x + 12.0 * s).max(54.0 * s);
        let rr = Rect::from_center_size(pos2(r.max.x - w / 2.0 - 4.0 * s, r.min.y + 2.0 * s), vec2(w, 14.0 * s));
        p.rect_filled(rr, 4.0 * s, alpha(if look.dim { Color32::from_rgb(120, 130, 155) } else { GOLD }, opa));
        p.text(rr.center(), Align2::CENTER_CENTER, rb, bold(8.5 * s), alpha(Color32::from_rgb(20, 20, 28), opa));
    }
}

// ---------------------------------------------------------------- flat surfaces (client style)
/// Text input well: darker than the panel, dark-gold hairline.
pub fn field(p: &Painter, r: Rect) {
    if game_style() {
        p.rect_filled(r, 10.0, Color32::from_rgb(8, 9, 10));
        p.rect_stroke(r, 10.0, Stroke::new(1.2, alpha(GOLD_DK, 0.9)), egui::StrokeKind::Inside);
        p.line_segment(
            [r.left_top() + vec2(10.0, 1.5), r.right_top() + vec2(-10.0, 1.5)],
            Stroke::new(1.5, alpha(Color32::BLACK, 0.6)),
        );
        return;
    }
    p.rect_filled(r, 2.0, Color32::from_rgb(8, 8, 10));
    p.rect_stroke(r, 2.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
}
/// Small stat tile (counters): flat, with a lit gold top edge.
pub fn tile(p: &Painter, r: Rect) {
    if game_style() {
        grad_rr(p, r, 10.0, 0.0, Color32::from_rgb(35, 37, 43), Color32::from_rgb(21, 22, 26));
        outline_rr(p, r, 10.0, 0.0, Stroke::new(1.0, alpha(GOLD_DK, 0.8)));
        p.line_segment(
            [r.left_top() + vec2(10.0, 1.2), r.right_top() + vec2(-10.0, 1.2)],
            Stroke::new(1.0, alpha(GOLD2, 0.25)),
        );
        return;
    }
    p.rect_filled(r, 2.0, Color32::from_rgb(23, 25, 29));
    p.line_segment(
        [r.left_top() + vec2(1.0, 0.5), r.right_top() + vec2(-1.0, 0.5)],
        Stroke::new(1.0, alpha(GOLD, 0.45)),
    );
}
/// List row: flat. `on` = the chosen row (gold rim, gold bar on the left); `hover` lightens it.
pub fn row_box(p: &Painter, r: Rect, on: bool, hover: bool) {
    if game_style() {
        let down = pressed(r);
        let rad = 12.0;
        shadow(p, r.shrink(2.0), rad, 0.0, 0.5);
        let (t, b) = if on {
            (Color32::from_rgb(58, 50, 30), Color32::from_rgb(30, 26, 18))
        } else if down {
            (Color32::from_rgb(37, 39, 46), Color32::from_rgb(22, 23, 27))
        } else {
            (Color32::from_rgb(33, 35, 41), Color32::from_rgb(19, 20, 23))
        };
        grad_rr(p, r, rad, 0.0, t, b);
        outline_rr(
            p,
            r,
            rad,
            0.0,
            Stroke::new(
                if on { 1.6 } else { 1.0 },
                if on {
                    GOLD
                } else if hover || down {
                    alpha(GOLD, 0.7)
                } else {
                    alpha(GOLD_DK, 0.75)
                },
            ),
        );
        p.line_segment(
            [r.left_top() + vec2(rad, 1.4), r.right_top() + vec2(-rad, 1.4)],
            Stroke::new(1.0, alpha(GOLD2, if on { 0.35 } else { 0.14 })),
        );
        return;
    }
    let c = if on {
        Color32::from_rgb(35, 37, 43)
    } else if hover {
        Color32::from_rgb(30, 32, 38)
    } else {
        Color32::from_rgb(19, 20, 23)
    };
    p.rect_filled(r, 2.0, c);
    p.rect_stroke(
        r,
        2.0,
        Stroke::new(
            1.0,
            if on {
                GOLD
            } else if hover {
                GOLD_DK
            } else {
                alpha(LINE, 0.8)
            },
        ),
        egui::StrokeKind::Inside,
    );
    if on {
        p.rect_filled(Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(3.0, r.height() - 2.0)), 0.0, GOLD);
    }
}
/// Count badge ("x3"): a small flat plate.
pub fn badge(p: &Painter, c: Pos2, text: &str, col: Color32) {
    if game_style() {
        let r = Rect::from_center_size(c, vec2(34.0, 21.0));
        grad_rr(p, r, 10.5, 0.0, Color32::from_rgb(30, 26, 18), Color32::from_rgb(10, 9, 6));
        outline_rr(p, r, 10.5, 0.0, Stroke::new(1.3, col));
        p.text(r.center(), Align2::CENTER_CENTER, text, bold(12.5), col);
        return;
    }
    let r = Rect::from_center_size(c, vec2(32.0, 20.0));
    p.rect_filled(r, 2.0, BG0);
    p.rect_stroke(r, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, text, bold(12.0), col);
}

// ---------------------------------------------------------------- card reader
/// What a card is doing on the board right now, for the reader.
#[derive(Clone, Default)]
pub struct Live {
    pub might: Option<(i32, i32)>,
    pub damage: i32,
    pub notes: Vec<String>,
}

/// Rules text as styled runs: keywords in gold, costs spelled out, reminder text quieter.
/// `own` is the card's domain(s) for [C].
pub fn rules_job(text: &str, own: &[Dom], size: f32, width: f32) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mut job =
        LayoutJob { wrap: egui::text::TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
    let norm =
        |c: Color32| TextFormat { font_id: body(size), color: c, line_height: Some(size * 1.38), ..Default::default() };
    let strong =
        |c: Color32| TextFormat { font_id: bold(size), color: c, line_height: Some(size * 1.38), ..Default::default() };
    let quiet = TextFormat {
        font_id: body(size * 0.86),
        color: Color32::from_rgb(150, 146, 134),
        line_height: Some(size * 1.3),
        italics: true,
        ..Default::default()
    };
    let own_name = if own.is_empty() {
        "rune".to_string()
    } else {
        format!("{} rune", own.iter().map(|d| d.name()).collect::<Vec<_>>().join("/"))
    };
    let own_col = own.first().map(|d| mix(dom_color(Some(*d)), Color32::WHITE, 0.4)).unwrap_or(GOLD);
    let mut depth = 0usize; // inside (reminder text)
    let mut paragraphs = text.split('\n').filter(|l| !l.trim().is_empty()).peekable();
    while let Some(para) = paragraphs.next() {
        let mut rest = para.trim();
        let mut last_cost = false;
        while !rest.is_empty() {
            let next = rest.find(['[', '(', ')']).unwrap_or(rest.len());
            if next > 0 {
                let chunk = &rest[..next];
                job.append(chunk, 0.0, if depth > 0 { quiet.clone() } else { norm(TXT) });
                if !chunk.trim().is_empty() {
                    last_cost = false;
                }
                rest = &rest[next..];
                continue;
            }
            let c = rest.chars().next().unwrap();
            if c == '(' {
                depth += 1;
                job.append("(", 0.0, quiet.clone());
                rest = &rest[1..];
                continue;
            }
            if c == ')' {
                depth = depth.saturating_sub(1);
                job.append(")", 0.0, quiet.clone());
                rest = &rest[1..];
                continue;
            }
            let Some(end) = rest.find(']') else {
                job.append(rest, 0.0, norm(TXT));
                break;
            };
            let tok = &rest[1..end];
            rest = &rest[end + 1..];
            let is_cost = tok.chars().all(|ch| ch.is_ascii_digit())
                || matches!(tok, "A" | "C" | "R" | "G" | "B" | "O" | "P" | "Y");
            if is_cost && last_cost {
                job.append(" + ", 0.0, if depth > 0 { quiet.clone() } else { norm(DIM) });
            }
            last_cost = is_cost;
            let dom = |d: Dom| (format!("{} rune", d.name()), mix(dom_color(Some(d)), Color32::WHITE, 0.4));
            let (word, col): (String, Color32) = match tok {
                "S" | "M" => ("Might".into(), GOLD2),
                "A" => ("any rune".into(), GOLD2),
                "C" => (own_name.clone(), own_col),
                "T" | "E" => ("Exhaust".into(), GOLD2),
                ">" => (" —".into(), DIM),
                ">>" => (String::new(), DIM),
                "R" => dom(Dom::Fury),
                "G" => dom(Dom::Calm),
                "B" => dom(Dom::Mind),
                "O" => dom(Dom::Body),
                "P" => dom(Dom::Chaos),
                "Y" => dom(Dom::Order),
                t if t.chars().all(|ch| ch.is_ascii_digit()) => {
                    (format!("{t} Energy"), Color32::from_rgb(150, 190, 255))
                }
                t => (t.to_string(), GOLD),
            };
            if word.is_empty() {
                continue;
            }
            job.append(
                &word,
                0.0,
                if depth > 0 {
                    TextFormat { color: Color32::from_rgb(170, 162, 140), ..quiet.clone() }
                } else {
                    strong(col)
                },
            );
        }
        depth = 0;
        if paragraphs.peek().is_some() {
            job.append(
                "\n",
                0.0,
                TextFormat { font_id: body(size * 0.55), line_height: Some(size * 0.75), ..norm(TXT) },
            );
        }
    }
    job
}

/// A card laid out for reading: artwork, name, type, cost and rules text at a size you can read.
/// `live` adds what the unit is doing now (Might, damage, statuses). Returns the height used.
pub fn card_reader(p: &Painter, r: Rect, id: Cid, live: Option<&Live>) -> f32 {
    let cat = rb_engine::catalog::catalog();
    let Some(i) = cat.index_of_cid(id) else { return 0.0 };
    card_reader_cat(p, r, i, None, Some(id), live)
}
/// [`card_reader`] for a catalog card (deck builder, collection).
pub fn card_reader_cat(
    p: &Painter,
    r: Rect,
    idx: usize,
    code: Option<&str>,
    id: Option<Cid>,
    live: Option<&Live>,
) -> f32 {
    let cat = rb_engine::catalog::catalog();
    let c = cat.get(idx);
    let w = r.width();
    let doms: Vec<Dom> = c.domains.iter().filter_map(|d| Dom::ALL.iter().copied().find(|x| x.name() == d)).collect();
    let tint = doms.first().map(|d| dom_color(Some(*d))).unwrap_or(Color32::from_rgb(96, 110, 140));
    let bg = p.add(Shape::Noop); // sized to the content at the end
                                 // artwork banner
    let bh = (w * 0.5).min(r.height() * 0.36);
    let ban = Rect::from_min_size(r.min, vec2(w, bh)).shrink(1.0);
    let tex = code.and_then(art::get).or_else(|| id.and_then(art::get_cid)).or_else(|| art::get(&c.key));
    match tex {
        Some((t, sz)) => tex_rr(p, ban, 5.0, 0.0, t, art_uv(sz, ban.width() / ban.height()), Color32::WHITE),
        None => {
            grad_rr(p, ban, 5.0, 0.0, mix(tint, BG0, 0.25), mix(tint, BG0, 0.75));
            emblem_t(
                p,
                ban.center(),
                bh * 0.55,
                cat_ctype(c),
                c.supers.iter().any(|s| s == "Token"),
                c.supers.iter().any(|s| s == "Champion"),
                alpha(Color32::WHITE, 0.3),
                0.0,
            );
        }
    }
    // fade into the text panel
    let fade = Rect::from_min_max(pos2(ban.left(), ban.bottom() - bh * 0.35), ban.max);
    grad_rr(p, fade, 0.0, 0.0, alpha(Color32::from_rgb(16, 17, 20), 0.0), alpha(Color32::from_rgb(16, 17, 20), 0.92));
    // cost and Might on the art
    let s = (w / 280.0).clamp(0.8, 1.25);
    let ctype = cat_ctype(c);
    if let Some(e) = c.energy.filter(|_| !matches!(ctype, CType::Legend | CType::Battlefield | CType::Rune)) {
        let gc = ban.min + vec2(20.0, 20.0) * s;
        gem(p, gc, 17.0 * s, Color32::from_rgb(30, 82, 190), Color32::from_rgb(185, 212, 255));
        text_rot(p, gc, Align2::CENTER_CENTER, &e.to_string(), figure(21.0 * s), Color32::WHITE, 0.0);
        for k in 0..c.power.unwrap_or(0) {
            let q = gc + vec2(26.0 + k as f32 * 15.0, -2.0) * s;
            p.add(Shape::convex_polygon(hexagon(q, 7.0 * s), tint, Stroke::new(1.0, alpha(Color32::WHITE, 0.6))));
        }
    }
    if ctype == CType::Unit {
        let (m, base) = live.and_then(|l| l.might).unwrap_or((c.might.unwrap_or(0), c.might.unwrap_or(0)));
        let mc = pos2(ban.right() - 20.0 * s, ban.top() + 20.0 * s);
        gem(
            p,
            mc,
            17.0 * s,
            Color32::from_rgb(60, 36, 14),
            if m > base {
                OK
            } else if m < base {
                OPP
            } else {
                GOLD
            },
        );
        text_rot(p, mc, Align2::CENTER_CENTER, &m.to_string(), figure(20.0 * s), Color32::WHITE, 0.0);
    }
    // name and type
    let pad = 14.0 * s;
    let mut y = ban.bottom() - 4.0;
    let inner = w - pad * 2.0;
    let mut fs = 21.0 * s;
    while fs > 13.0 && p.layout_no_wrap(c.name.clone(), title(fs), GOLD2).size().x > inner {
        fs -= 1.0;
    }
    let g1 = p.layout_no_wrap(c.name.clone(), title(fs), GOLD2);
    let h1 = g1.size().y;
    p.galley(pos2(r.left() + pad, y), g1, GOLD2);
    y += h1 + 1.0;
    if !c.subtitle.is_empty() {
        let g2 = p.layout(c.subtitle.clone(), body(13.0 * s), DIM, inner);
        let h = g2.size().y;
        p.galley(pos2(r.left() + pad, y), g2, DIM);
        y += h + 2.0;
    }
    let mut tl: Vec<String> = c.supers.iter().filter(|x| *x != "Basic").cloned().collect();
    tl.push(c.ctype.clone());
    if !c.domains.is_empty() {
        tl.push(c.domains.join("/"));
    }
    let tline = tl.join(" · ");
    let tcol = mix(tint, Color32::WHITE, 0.4);
    let g3 = p.layout(tline, bold(12.0 * s), tcol, inner);
    let h = g3.size().y;
    p.galley(pos2(r.left() + pad, y + 2.0), g3, tcol);
    y += h + 4.0;
    if !c.tags.is_empty() {
        let g4 = p.layout(c.tags.join(" · "), body(11.5 * s), Color32::from_rgb(140, 136, 126), inner);
        let h = g4.size().y;
        p.galley(pos2(r.left() + pad, y), g4, DIM);
        y += h + 2.0;
    }
    // live state chips
    if let Some(l) = live {
        let mut chips: Vec<(String, Color32)> = vec![];
        if l.damage > 0 {
            chips.push((format!("{} damage", l.damage), OPP));
        }
        for n in &l.notes {
            chips.push((n.clone(), WARN));
        }
        let mut x = r.left() + pad;
        if !chips.is_empty() {
            y += 4.0;
        }
        for (t, col) in chips {
            let gw = p.layout_no_wrap(t.clone(), bold(11.5 * s), col).size().x + 14.0;
            if x + gw > r.right() - pad {
                x = r.left() + pad;
                y += 24.0 * s;
            }
            let cr = Rect::from_min_size(pos2(x, y), vec2(gw, 20.0 * s));
            p.rect_filled(cr, 10.0 * s, alpha(col, 0.14));
            p.rect_stroke(cr, 10.0 * s, Stroke::new(1.0, alpha(col, 0.6)), egui::StrokeKind::Inside);
            p.text(cr.center(), Align2::CENTER_CENTER, t, bold(11.5 * s), col);
            x += gw + 6.0;
        }
        if x > r.left() + pad {
            y += 24.0 * s;
        }
    }
    // rules text, shrunk until it fits
    y += 6.0;
    p.line_segment([pos2(r.left() + pad, y), pos2(r.right() - pad, y)], Stroke::new(1.0, alpha(tint, 0.35)));
    y += 8.0;
    let room = r.bottom() - y - 10.0;
    let mut size = 15.5 * s;
    let mut gal = p.layout_job(rules_job(&c.text, &doms, size, inner));
    while gal.size().y > room && size > 10.5 {
        size -= 0.5;
        gal = p.layout_job(rules_job(&c.text, &doms, size, inner));
    }
    let used = gal.size().y;
    p.with_clip_rect(r).galley(pos2(r.left() + pad, y), gal, TXT);
    let h = (y + used + 12.0 - r.top()).min(r.height());
    let box_r = Rect::from_min_size(r.min, vec2(w, h));
    p.set(
        bg,
        Shape::Rect(egui::epaint::RectShape::new(
            box_r,
            6.0,
            Color32::from_rgb(16, 17, 20),
            Stroke::new(1.0, alpha(tint, 0.55)),
            egui::StrokeKind::Inside,
        )),
    );
    h
}

/// A rectangle shading from `left` to `right`.
pub fn hgrad(p: &Painter, r: Rect, left: Color32, right: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), left);
    m.colored_vertex(r.right_top(), right);
    m.colored_vertex(r.right_bottom(), right);
    m.colored_vertex(r.left_bottom(), left);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// A battlefield's frame, the way a game frames a stage: a fine outer line in `col`, a faint inner
/// one, gilded corners, and the colour of whoever holds it spilling up from its foot.
pub fn zone_frame(p: &Painter, r: Rect, rad: f32, col: Color32, width: f32, held: bool) {
    if held {
        crate::vfx::light(
            p,
            r.center_bottom() - vec2(0.0, r.height() * 0.1),
            vec2(r.width() * 0.5, r.height() * 0.45),
            col,
            0.16,
        );
    }
    outline_rr(p, r, rad, 0.0, Stroke::new(width, col));
    outline_rr(p, r.shrink(4.0), (rad - 3.0).max(2.0), 0.0, Stroke::new(1.0, alpha(GOLD, 0.16)));
    let len = (r.width().min(r.height()) * 0.14).clamp(10.0, 40.0);
    let gold = alpha(GOLD2, 0.85);
    let st = Stroke::new(2.0, gold);
    let i = 7.0;
    for (c, dx, dy) in [
        (r.left_top() + vec2(i, i), 1.0, 1.0),
        (r.right_top() + vec2(-i, i), -1.0, 1.0),
        (r.right_bottom() + vec2(-i, -i), -1.0, -1.0),
        (r.left_bottom() + vec2(i, -i), 1.0, -1.0),
    ] {
        p.line_segment([c, c + vec2(dx * len, 0.0)], st);
        p.line_segment([c, c + vec2(0.0, dy * len)], st);
        // a small diamond on the corner
        let d = 3.5;
        p.add(Shape::convex_polygon(
            vec![c + vec2(0.0, -d), c + vec2(d, 0.0), c + vec2(0.0, d), c + vec2(-d, 0.0)],
            gold,
            Stroke::NONE,
        ));
    }
}
