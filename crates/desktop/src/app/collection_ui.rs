//! Your collection: paste (or drop) an export from Runes or another collection app, and the deck
//! library shows what each deck is missing and roughly what finishing it costs. Theorycraft can
//! build from only the cards you own. Kept in `collection.json` by card code.

use super::decks_ui::clip_text;
use super::*;
use rb_engine::catalog::catalog;
use rb_engine::collection::{self as coll, Need, Owned, Parsed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The collection in use.
pub(super) struct Coll {
    pub owned: Owned,
    pub when: u64,
    /// the export had rune cards in it (if not, decks aren't charged for runes)
    pub runes: bool,
}
impl Coll {
    pub fn cards(&self) -> u32 {
        self.owned.values().sum()
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    when: u64,
    cards: BTreeMap<String, u32>,
}

/// The paste box.
pub(super) struct CollBox {
    pub text: String,
    pub parsed_for: String,
    pub result: Option<Result<Parsed, String>>,
    /// "Clear" was clicked once
    pub clear_armed: bool,
    /// a file dropped on the window couldn't be read
    pub drop_err: Option<String>,
}

pub(super) fn path() -> std::path::PathBuf {
    std::env::var("RB_COLLECTION_FILE").map(Into::into).unwrap_or_else(|_| library::data_dir().join("collection.json"))
}
pub(super) fn load() -> Option<Coll> {
    load_from(&path())
}
fn load_from(p: &std::path::Path) -> Option<Coll> {
    let s: Saved = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    let cat = catalog();
    let mut owned = Owned::new();
    for (k, n) in s.cards {
        if let Some(i) = cat.by_code(&k) {
            *owned.entry(i).or_default() += n;
        }
    }
    if owned.is_empty() {
        return None;
    }
    let runes = coll::has_runes(&owned);
    Some(Coll { owned, when: s.when, runes })
}
fn save(c: &Coll) -> Result<(), String> {
    save_to(c, &path())
}
fn save_to(c: &Coll, p: &std::path::Path) -> Result<(), String> {
    let cat = catalog();
    let s = Saved { when: c.when, cards: c.owned.iter().map(|(&i, &n)| (cat.get(i).key.clone(), n)).collect() };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(&s).map_err(|e| e.to_string())?)
        .and_then(|_| std::fs::rename(&tmp, p))
        .map_err(|e| e.to_string())
}

/// A file's text: UTF-8, or UTF-16 with a byte-order mark (Windows "Unicode text" saves).
pub(super) fn decode(b: &[u8]) -> String {
    let u16s = |le: bool| -> String {
        let v: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16_lossy(&v)
    };
    match b {
        [0xFF, 0xFE, ..] => u16s(true),
        [0xFE, 0xFF, ..] => u16s(false),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// What a deck is short of, and what that costs.
pub(super) struct Short {
    pub all: Vec<Need>,
    /// copies short in the main deck (legend, champion, main, battlefields, runes) and in all (with the sideboard)
    pub main_n: u32,
    pub all_n: u32,
    pub cost: f64,
    pub unpriced: u32,
}

impl App {
    pub(super) fn open_collection(&mut self) {
        self.coll_box = Some(CollBox {
            text: String::new(),
            parsed_for: String::new(),
            result: None,
            clear_armed: false,
            drop_err: None,
        });
    }

    /// What library deck `lib` is missing from your collection (None without a collection).
    pub(super) fn short_of(&self, lib: usize) -> Option<Short> {
        let c = self.coll.as_ref()?;
        let d = &self.library.get(lib)?.deck;
        let all = coll::missing(d, &c.owned, true);
        let main_n = coll::missing(d, &c.owned, false).iter().map(|n| n.short()).sum();
        let all_n = all.iter().map(|n| n.short()).sum();
        let (mut cost, mut unpriced) = (0.0, 0);
        for n in &all {
            match crate::prices::price(n.card) {
                Some(p) => cost += p * n.short() as f64,
                None => unpriced += n.short(),
            }
        }
        Some(Short { all, main_n, all_n, cost, unpriced })
    }

    pub(super) fn on_coll_btn(&mut self, b: Btn, ctx: &egui::Context, now: f64) {
        match b {
            Btn::Coll => self.open_collection(),
            Btn::CollCancel => self.coll_box = None,
            Btn::CollSave => {
                let Some(Some(Ok(p))) = self.coll_box.as_ref().map(|x| x.result.clone()) else { return };
                let c = Coll { runes: p.has_runes(), owned: p.owned, when: crate::replays::now_secs() };
                let line = format!(
                    "Collection saved: {} cards ({} different).",
                    super::goldfish_ui::thou(c.cards()),
                    c.owned.len()
                );
                match save(&c) {
                    Ok(()) => self.toast(line, OK, now),
                    Err(e) => self.toast(format!("Using the collection, but couldn't save it: {e}"), OPP, now),
                }
                self.coll = Some(c);
                self.coll_box = None;
                crate::prices::ensure();
            }
            Btn::CollClear => {
                let Some(bx) = self.coll_box.as_mut() else { return };
                if !bx.clear_armed {
                    bx.clear_armed = true;
                    return;
                }
                let _ = std::fs::remove_file(path());
                self.coll = None;
                self.coll_box = None;
                if let Some(t) = self.theory.as_mut() {
                    t.owned_only = false;
                }
                self.toast("Collection cleared.".into(), DIM, now);
            }
            Btn::CollCopy => {
                let Some(s) = self.short_of(self.deck_sel) else { return };
                if s.all.is_empty() {
                    return;
                }
                ctx.copy_text(coll::shopping_list(&s.all));
                self.toast(
                    format!("Shopping list copied: {} card{}.", s.all_n, if s.all_n == 1 { "" } else { "s" }),
                    ME,
                    now,
                );
            }
            _ => {}
        }
    }

    /// The paste box's text field, and files dropped on the window.
    pub(super) fn coll_input(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, fr: &Frame) {
        let Some(bx) = self.coll_box.as_mut() else { return };
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(f) = dropped.first() {
            let text = f.bytes().map(|b| decode(&b));
            match text {
                Ok(t) => {
                    bx.text = t;
                    bx.drop_err = None;
                }
                Err(e) => bx.drop_err = Some(format!("Couldn't read that file: {e}")),
            }
        }
        if let Some(tr) = fr.cedit {
            let inner = tr.shrink(8.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_clip_rect(inner);
                egui::ScrollArea::vertical().max_height(inner.height()).auto_shrink([false, false]).show(ui, |ui| {
                    let te = egui::TextEdit::multiline(&mut bx.text)
                        .font(egui::FontId::monospace(13.0))
                        .hint_text("Paste your collection export here, or drop the exported file on this window…")
                        .desired_width(inner.width() - 14.0)
                        .desired_rows(12)
                        .frame(egui::Frame::NONE);
                    let r = ui.add(te);
                    if bx.text.is_empty() && !r.has_focus() && !super::phone::touch() {
                        r.request_focus();
                    }
                });
            });
        }
        if bx.parsed_for != bx.text {
            bx.parsed_for = bx.text.clone();
            bx.result = if bx.text.trim().is_empty() { None } else { Some(coll::parse(&bx.text)) };
            bx.clear_armed = false;
        }
    }

    /// The paste box, over the deck library.
    pub(super) fn draw_coll_box(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(bx) = &self.coll_box else { return };
        if self.form.phone() {
            return self.draw_coll_box_phone(p, full, fr);
        }
        p.rect_filled(full, 0.0, alpha(BG0, 0.82));
        // a click outside closes it only while nothing's pasted (so a long paste isn't lost to a stray click)
        if bx.text.trim().is_empty() {
            fr.hits.push((full, Hit::Btn(Btn::CollCancel), true));
        } else {
            fr.hits.push((full, Hit::Pick(0), true));
        }
        let r = Rect::from_center_size(
            full.center(),
            vec2(760.0f32.min(full.width() - 40.0), 620.0f32.min(full.height() - 40.0)),
        );
        glow(p, r, 18.0, 0.0, GOLD, 18.0, 0.35);
        panel(p, r, 18.0, GOLD);
        fr.hits.push((r, Hit::Pick(0), true));
        let x = r.left() + 28.0;
        let w = r.width() - 56.0;
        text_rot(p, r.min + vec2(28.0, 34.0), Align2::LEFT_CENTER, "Your Collection", display(28.0), GOLD2, 0.0);
        let sub = "Paste or drop an export (Runes, lists, CSV)";
        let mut y = r.top() + 56.0;
        let sr = text_rot(p, pos2(x, y + 8.0), Align2::LEFT_CENTER, sub, body(13.0), DIM, 0.0);
        fr.tip(sr, "In Runes, export your All My Cards binder as text. Most other apps' lists and CSV files work too.");
        y += 28.0;
        let tr = Rect::from_min_size(
            pos2(r.left() + 24.0, y),
            vec2(r.width() - 48.0, (r.height() - (y - r.top()) - 190.0).max(120.0)),
        );
        field(p, tr);
        fr.cedit = Some(tr);
        y = tr.bottom() + 18.0;
        let ok = matches!(bx.result, Some(Ok(_)));
        self.coll_reading(p, x, y, w, r.center());
        let hv = |b: Btn| self.cur_hover == Some(Hit::Btn(b));
        let save = Rect::from_min_size(pos2(r.right() - 24.0 - 200.0, r.bottom() - 60.0), vec2(200.0, 42.0));
        let cancel = Rect::from_min_size(pos2(save.left() - 12.0 - 120.0, save.top()), vec2(120.0, 42.0));
        button_look(
            p,
            save,
            if self.coll.is_some() { "REPLACE COLLECTION" } else { "SAVE COLLECTION" },
            accent(),
            Color32::from_rgb(42, 29, 5),
            hv(Btn::CollSave),
            ok,
            0.0,
        );
        if ok {
            fr.hits.push((save, Hit::Btn(Btn::CollSave), true));
        }
        button_look(p, cancel, "CANCEL", slate(), TXT, hv(Btn::CollCancel), true, 0.0);
        fr.hits.push((cancel, Hit::Btn(Btn::CollCancel), true));
        if self.coll.is_some() {
            let cl = Rect::from_min_size(pos2(r.left() + 24.0, save.top()), vec2(170.0, 42.0));
            button_look(
                p,
                cl,
                if bx.clear_armed { "CLICK AGAIN TO CLEAR" } else { "CLEAR COLLECTION" },
                red(),
                Color32::WHITE,
                hv(Btn::CollClear),
                true,
                0.0,
            );
            fr.hits.push((cl, Hit::Btn(Btn::CollClear), true));
        }
    }

    /// What the pasted collection reads as (or the collection in use, before anything's pasted).
    fn coll_reading(&self, p: &Painter, x: f32, mut y: f32, w: f32, _c: Pos2) {
        let Some(bx) = &self.coll_box else { return };
        let r = Rect::from_center_size(_c, vec2(1.0, 1.0));
        match (&bx.result, &bx.drop_err) {
            (_, Some(e)) => {
                text_wrap(p, pos2(x, y), w, e, body(13.5), OPP, 0.0, r.center());
            }
            (None, _) => {
                let cur = match &self.coll {
                    Some(c) => format!(
                        "In use: {} cards ({} different) · {}",
                        super::goldfish_ui::thou(c.cards()),
                        c.owned.len(),
                        super::replay_ui::date(c.when)
                    ),
                    None => "No collection yet".into(),
                };
                text_wrap(p, pos2(x, y), w, &cur, body(13.0), DIM, 0.0, r.center());
            }
            (Some(Err(e)), _) => {
                text_wrap(p, pos2(x, y), w, e, body(13.5), OPP, 0.0, r.center());
            }
            (Some(Ok(pr)), _) => {
                let line = format!(
                    "Reads as {} cards, {} different{}",
                    super::goldfish_ui::thou(pr.cards()),
                    pr.kinds(),
                    if pr.table { " (a table)" } else { "" }
                );
                y += text_wrap(p, pos2(x, y), w, &line, bold(14.0), TXT, 0.0, r.center()) + 4.0;
                if let Some(c) = &self.coll {
                    y += text_wrap(
                        p,
                        pos2(x, y),
                        w,
                        &format!("Saving replaces the {} cards in use now.", super::goldfish_ui::thou(c.cards())),
                        body(12.5),
                        DIM,
                        0.0,
                        r.center(),
                    ) + 2.0;
                }
                if !pr.has_runes() {
                    y += text_wrap(
                        p,
                        pos2(x, y),
                        w,
                        "No runes in it: runes count as owned",
                        body(12.5),
                        DIM,
                        0.0,
                        r.center(),
                    ) + 2.0;
                }
                if pr.tokens > 0 {
                    y += text_wrap(
                        p,
                        pos2(x, y),
                        w,
                        &format!(
                            "{} token card{} (Recruit, Sprite and the like) left out: they don't go in decks.",
                            pr.tokens,
                            if pr.tokens == 1 { "" } else { "s" }
                        ),
                        body(12.5),
                        DIM,
                        0.0,
                        r.center(),
                    ) + 2.0;
                }
                if pr.unknown_n > 0 {
                    let ex = pr.unknown.iter().take(3).map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ");
                    text_wrap(
                        p,
                        pos2(x, y),
                        w,
                        &format!(
                            "{} line{} didn't match a card, e.g. {ex}",
                            pr.unknown_n,
                            if pr.unknown_n == 1 { "" } else { "s" }
                        ),
                        body(12.5),
                        WARN,
                        0.0,
                        r.center(),
                    );
                }
            }
        }
    }

    fn draw_coll_box_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(bx) = &self.coll_box else { return };
        let d = super::phone_menus::ph_dialog(
            p,
            full,
            "Your Collection",
            "Paste an export: Runes, lists or CSV",
            false,
            fr,
        );
        fr.cedit = Some(d.text);
        self.ph_paste(p, d.paste, 1, fr);
        self.coll_reading(p, d.res.left(), d.res.top(), d.res.width(), d.res.center());
        let ok = matches!(bx.result, Some(Ok(_)));
        let mut items: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![];
        if self.coll.is_some() {
            items.push((if bx.clear_armed { "Tap Again" } else { "Clear" }, Btn::CollClear, red(), true));
        }
        items.push(("Cancel", Btn::CollCancel, slate(), true));
        items.push((if self.coll.is_some() { "Replace" } else { "Save" }, Btn::CollSave, accent(), ok));
        self.ph_dialog_btns(p, d.btns, &items, fr);
    }

    /// The collection button at the top of the deck list.
    pub(super) fn draw_coll_button(&self, p: &Painter, r: Rect, hov: bool, fr: &mut Frame) {
        let label = match &self.coll {
            Some(c) => format!("COLLECTION · {} CARDS", super::goldfish_ui::thou(c.cards())),
            None => "ADD YOUR COLLECTION".into(),
        };
        button_look(p, r, &label, slate(), TXT, hov, true, 0.0);
        fr.hits.push((r, Hit::Btn(Btn::Coll), false));
    }

    /// The selected deck against your collection: what's missing and what it costs.
    pub(super) fn draw_coll_strip(&self, p: &Painter, r: Rect, s: &Short, fr: &mut Frame) -> f32 {
        tile(p, r);
        let hov = self.cur_hover == Some(Hit::Btn(Btn::CollCopy));
        let tx = r.left() + 14.0;
        // the advisor: what to get next (a phone has its own button under the strip)
        let mut right = r.right() - 10.0;
        if !self.form.phone() {
            let ub = Rect::from_min_size(pos2(right - 130.0, r.center().y - 16.0), vec2(130.0, 32.0));
            button_look(p, ub, "Find Upgrades", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::UpOpen)), true, 0.0);
            fr.hits.push((ub, Hit::Btn(Btn::UpOpen), false));
            fr.tip(ub, "Which cards you don't own would help this deck most");
            right = ub.left() - 8.0;
        }
        if s.all_n == 0 {
            text_rot(
                p,
                pos2(tx, r.center().y),
                Align2::LEFT_CENTER,
                "You own every card in this deck, sideboard included.",
                bold(13.5),
                OK,
                0.0,
            );
            return r.height();
        }
        let bw = 190.0;
        let br = Rect::from_min_size(pos2(right - bw, r.center().y - 16.0), vec2(bw, 32.0));
        button_look(p, br, "COPY SHOPPING LIST", slate(), TXT, hov, true, 0.0);
        fr.hits.push((br, Hit::Btn(Btn::CollCopy), false));
        let tw = br.left() - tx - 12.0;
        let side = s.all_n - s.main_n;
        let head = if s.main_n == 0 {
            format!("Missing {side} sideboard card{} only", if side == 1 { "" } else { "s" })
        } else {
            format!(
                "Missing {} card{}{}",
                s.all_n,
                if s.all_n == 1 { "" } else { "s" },
                if side > 0 { format!(" ({side} in the sideboard)") } else { String::new() }
            )
        };
        let (n_pr, _, loading, _) = crate::prices::status();
        let cost = if n_pr == 0 {
            if loading {
                "loading prices…".to_string()
            } else {
                "no prices loaded (Build a Deck → Refresh)".to_string()
            }
        } else {
            format!(
                "about {} to finish{}",
                crate::prices::fmt(s.cost),
                if s.unpriced > 0 { format!(" · {} without a price", s.unpriced) } else { String::new() }
            )
        };
        text_rot(
            p,
            pos2(tx, r.center().y - 9.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &head, bold(13.5), tw),
            bold(13.5),
            OPP,
            0.0,
        );
        let runes = if self.coll.as_ref().is_none_or(|c| c.runes) { "" } else { " · runes not counted" };
        text_rot(
            p,
            pos2(tx, r.center().y + 10.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &format!("{cost} · TCGplayer market prices{runes}"), body(11.5), tw),
            body(11.5),
            DIM,
            0.0,
        );
        r.height()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropped_files_in_utf8_or_utf16_read_the_same() {
        let t = "x4 - OGN-169 / Gust\r\nx2 - OGN-095 / Stupefy\r\n";
        let mut le = vec![0xFF, 0xFE];
        for u in t.encode_utf16() {
            le.extend(u.to_le_bytes());
        }
        let mut be = vec![0xFE, 0xFF];
        for u in t.encode_utf16() {
            be.extend(u.to_be_bytes());
        }
        let mut bom8 = vec![0xEF, 0xBB, 0xBF];
        bom8.extend(t.as_bytes());
        let want = coll::parse(t).unwrap().owned;
        for b in [le, be, bom8, t.as_bytes().to_vec()] {
            assert_eq!(coll::parse(&decode(&b)).unwrap().owned, want);
        }
        assert_eq!(decode(&[0xFF]), "\u{fffd}"); // a broken file is just junk text, not a crash
    }
    #[test]
    fn a_saved_collection_loads_back_by_card_code() {
        let file = std::env::temp_dir().join(format!("rb-coll-{}.json", std::process::id()));
        let p = coll::parse("3 Gust\n2 Stupefy\n1 Jinx, Loose Cannon (Foil)\n").unwrap();
        let c = Coll { runes: p.has_runes(), owned: p.owned.clone(), when: 5 };
        save_to(&c, &file).unwrap();
        let back = load_from(&file).unwrap();
        assert_eq!(back.owned, p.owned);
        assert_eq!(back.when, 5);
        assert!(!back.runes);
        let _ = std::fs::remove_file(&file);
    }
}
