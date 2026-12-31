//! Main menu and the deck library: pick decks for you and the AI, import from
//! Piltover Archive codes / text lists / TTS lists, inspect and export.

use super::*;
use rb_engine::catalog::{catalog, CardData};

pub(super) fn status(d: &LibDeck) -> (String, Color32) {
    if d.errors() > 0 {
        (format!("{} PROBLEM{}", d.errors(), if d.errors() == 1 { "" } else { "S" }), OPP)
    } else if d.unscripted > 0 {
        (format!("{} TO SCRIPT", d.unscripted), WARN)
    } else {
        ("PLAYABLE".into(), OK)
    }
}
pub(super) fn dots(p: &Painter, at: Pos2, doms: &[Dom], r: f32) {
    for (j, dm) in doms.iter().enumerate() {
        p.circle_filled(at + vec2(j as f32 * (r * 2.0 + 6.0), 0.0), r, dom_color(Some(*dm)));
    }
}
fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}
fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_string() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// The printing a deck uses for a card (its alt art), or the card's base printing.
fn code(d: &LibDeck, i: usize) -> String {
    d.deck.codes.get(&i).cloned().unwrap_or_else(|| cd(i).key.clone())
}

impl App {
    // ------------------------------------------------------------------ input
    pub(super) fn menu_input(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        let top = |pos: Pos2| -> Option<Hit> { super::phone::pick(pos, &fr.hits) };
        // import dialog text boxes sit on top of the painted canvas
        if let (Some((tr, nr)), Some(ib)) = (fr.edits, self.import.as_mut()) {
            let inner = tr.shrink(8.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_clip_rect(inner);
                egui::ScrollArea::vertical().max_height(inner.height()).auto_shrink([false, false]).show(ui, |ui| {
                    let te = egui::TextEdit::multiline(&mut ib.text)
                        .font(egui::FontId::monospace(13.0))
                        .hint_text("Paste a deck code, a Piltover Archive link, or a list (\"3 Gust\")…")
                        .desired_width(inner.width() - 14.0)
                        .desired_rows(14)
                        .frame(egui::Frame::NONE);
                    let r = ui.add(te);
                    if ib.text.is_empty() && !r.has_focus() && !super::phone::touch() {
                        r.request_focus();
                    }
                });
            });
            if nr != tr {
                ui.put(
                    nr.shrink2(vec2(10.0, 6.0)),
                    egui::TextEdit::singleline(&mut ib.name)
                        .hint_text("Deck name")
                        .frame(egui::Frame::NONE)
                        .font(body(15.0)),
                );
            }
            if ib.parsed_for != ib.text {
                ib.parsed_for = ib.text.clone();
                ib.result = match crate::webdecks::link_of(&ib.text) {
                    // a Piltover Archive link: a builder link carries its code; a deck page is read once
                    Some(crate::webdecks::Link::Code(c)) => Some(decks::import(&c)),
                    Some(crate::webdecks::Link::Page(u)) => {
                        crate::webdecks::read_link(&u);
                        None
                    }
                    None => {
                        if ib.text.trim().is_empty() {
                            None
                        } else {
                            Some(decks::import(&ib.text))
                        }
                    }
                };
                if let Some(Ok(im)) = &ib.result {
                    if ib.name.is_empty() || ib.name.ends_with(" (imported)") {
                        ib.name = format!("{} (imported)", im.deck.title());
                    }
                }
            }
            // a linked deck page that finished reading
            if ib.result.is_none() {
                if let Some(crate::webdecks::Link::Page(u)) = crate::webdecks::link_of(&ib.text) {
                    match crate::webdecks::link_result() {
                        (lu, Some(Ok(w))) if lu == u => {
                            ib.result = Some(decks::import(&w.text));
                            if ib.name.is_empty() || ib.name.ends_with(" (imported)") {
                                ib.name = w.title.clone();
                            }
                        }
                        (lu, Some(Err(e))) if lu == u => {
                            ib.result = Some(Err(e));
                        }
                        _ => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                    }
                }
            }
        }
        if self.screen == Screen::Builder {
            if let (Some((sr, nr)), Some(bd)) = (fr.bedits, self.builder.as_mut()) {
                if sr.is_positive() {
                    ui.put(
                        sr.shrink2(vec2(10.0, 5.0)),
                        egui::TextEdit::singleline(&mut bd.search)
                            .hint_text("Search name, tag or text")
                            .frame(egui::Frame::NONE)
                            .font(body(14.0)),
                    );
                }
                let before = bd.name.clone();
                if nr.is_positive() {
                    ui.put(
                        nr.shrink2(vec2(10.0, 5.0)),
                        egui::TextEdit::singleline(&mut bd.name)
                            .hint_text("Deck name")
                            .frame(egui::Frame::NONE)
                            .font(body(15.0)),
                    );
                }
                if bd.name != before {
                    bd.dirty = true;
                }
                bd.refilter();
            }
            if let (Some(pos), Some(bd)) = (pointer, self.builder.as_mut()) {
                let dy = ctx.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 {
                    for (r, k, mx) in &fr.bscroll {
                        if r.contains(pos) {
                            bd.scroll[*k] = (bd.scroll[*k] - dy).clamp(0.0, *mx);
                        }
                    }
                }
            }
            if resp.secondary_clicked() {
                if let Some(pos) = pointer {
                    if let Some(Hit::Btn(Btn::BAdd(i))) | Some(Hit::Cat(i)) = top(pos) {
                        if let Some(bd) = self.builder.as_mut() {
                            bd.remove(i, if bd.to_side { builder_ui::Z_SIDE } else { builder_ui::Z_MAIN });
                        }
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.screen = Screen::Decks;
                self.builder = None;
            }
            if resp.clicked() {
                if let Some(pos) = pointer {
                    if let Some(Hit::Btn(b)) = top(pos) {
                        self.on_menu_btn(b, ctx, now);
                    }
                }
            }
            return;
        }
        if self.screen == Screen::Setup || self.screen == Screen::Sideboard {
            if let (Some(pos), Some(m)) = (pointer, self.mtch.as_mut()) {
                let dy = ctx.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 {
                    for (r, k, mx) in &fr.bscroll {
                        if r.contains(pos) && *k < 2 {
                            m.side_scroll[*k] = (m.side_scroll[*k] - dy).clamp(0.0, *mx);
                        }
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if let Some(m) = self.mtch.as_mut() {
                    m.side_sel = None;
                }
                self.overlay = None;
            }
            if resp.clicked() {
                if let Some(pos) = pointer {
                    if let Some(Hit::Btn(b)) = top(pos) {
                        self.on_menu_btn(b, ctx, now);
                    }
                }
            }
            return;
        }
        if self.screen == Screen::Theory {
            if let (Some(sr), Some(t)) = (fr.tsearch, self.theory.as_mut()) {
                ui.put(
                    sr.shrink2(vec2(10.0, 5.0)),
                    egui::TextEdit::singleline(&mut t.search)
                        .hint_text("Search name, tag or text")
                        .frame(egui::Frame::NONE)
                        .font(body(14.0)),
                );
                t.refilter();
            }
            if let (Some(pos), Some(t)) = (pointer, self.theory.as_mut()) {
                let dy = ctx.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 {
                    for (r, k, mx) in &fr.bscroll {
                        if r.contains(pos) {
                            t.scroll[*k] = (t.scroll[*k] - dy).clamp(0.0, *mx);
                        }
                    }
                }
            }
            if resp.secondary_clicked() {
                if let Some(pos) = pointer {
                    if let Some(Hit::Btn(Btn::TAdd(i))) = top(pos) {
                        if let Some(t) = self.theory.as_mut() {
                            if !t.running() {
                                t.remove(i);
                            }
                        }
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.screen = Screen::Menu;
            }
            if resp.clicked() {
                if let Some(pos) = pointer {
                    if let Some(Hit::Btn(b)) = top(pos) {
                        self.on_menu_btn(b, ctx, now);
                    }
                }
            }
            return;
        }
        if self.screen == Screen::Decks && self.coll_box.is_some() {
            self.coll_input(ui, ctx, fr);
        }
        if self.screen == Screen::Decks {
            if let (Some((lr, gr)), Some(pos)) = (self.scroll_rects, pointer) {
                let dy = ctx.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 && self.import.is_none() && self.coll_box.is_none() {
                    if lr.contains(pos) {
                        self.lib_scroll = (self.lib_scroll - dy).clamp(0.0, self.lib_scroll_max.0);
                    } else if gr.contains(pos) {
                        self.grid_scroll = (self.grid_scroll - dy).clamp(0.0, self.lib_scroll_max.1);
                    }
                }
            }
        }
        self.scroll_rects = fr.scroll;
        self.lib_scroll_max = fr.scroll_max;
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.overlay.is_some() {
                self.overlay = None;
            } else if self.import.is_some() {
                self.import = None;
            } else if self.coll_box.is_some() {
                self.coll_box = None;
            } else if self.screen == Screen::Decks {
                self.screen = Screen::Menu;
                self.deck_for = None;
            } else if self.screen == Screen::Theory {
                self.on_menu_btn(Btn::TBack, ctx, now);
            }
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some(Hit::Btn(b)) = top(pos) {
                    self.on_menu_btn(b, ctx, now);
                }
            }
        }
    }

    pub(super) fn on_menu_btn(&mut self, b: Btn, ctx: &egui::Context, now: f64) {
        let (you, _) = self.seats();
        if matches!(b, Btn::Format(_) | Btn::Meta(_)) {
            self.ph.sheet = 0;
        }
        match b {
            Btn::Start => {
                if self.format == 2 {
                    self.open_table(now)
                } else {
                    self.start_match(now)
                }
            }
            Btn::TblCopyCode => {
                if let Some(c) = self.table.as_ref().and_then(|t| t.net.as_ref()).and_then(|n| n.code.clone()) {
                    ctx.copy_text(c);
                    self.toast("Code copied: send it to your friends.".into(), OK, now);
                }
            }
            Btn::TblMode(_)
            | Btn::TblFirst(_)
            | Btn::TblLevel(..)
            | Btn::TblDeck(_)
            | Btn::TblReroll
            | Btn::TblStart
            | Btn::TblBack
            | Btn::TblHost
            | Btn::TblReady
            | Btn::TblToAi(_) => self.on_table_btn(b, now),
            Btn::SoundMute | Btn::SoundVol(_) => self.sound_btn(b),
            Btn::Format(_)
            | Btn::BfPick(_)
            | Btn::BfRandom
            | Btn::GoFirst(_)
            | Btn::SetupStart
            | Btn::MatchQuit
            | Btn::NextGame
            | Btn::SideCard(..)
            | Btn::SideReset
            | Btn::SideDone => self.on_match_btn(b, now),
            Btn::First(f) => {
                self.first_pref = f;
                self.ph.sheet = 0;
            }
            Btn::Level(l) => {
                self.level = ai::Level::ALL[l as usize];
                self.ph.sheet = 0;
            }
            Btn::Meta(want) => {
                if want == 0 {
                    self.meta.on = false;
                } else if self.meta.on {
                    return;
                } else if self.meta_ready() {
                    self.meta.on = true;
                } else {
                    let (r, n, c) = self.meta_progress();
                    self.toast(
                        format!(
                            "Meta cycle is locked until all {n} decks play: {r}/{n} ready, {c} cards left to script."
                        ),
                        WARN,
                        now,
                    );
                    return;
                }
                library::save_meta(&self.meta);
            }
            Btn::Decks => {
                if self.coll.is_some() {
                    crate::prices::ensure();
                }
                self.screen = Screen::Decks;
                self.deck_for = None;
                self.deck_sel = self.deck_sel.min(self.library.len() - 1);
            }
            Btn::Slot(k) => {
                self.screen = Screen::Decks;
                self.deck_for = Some(k as usize);
                self.deck_sel = self.slots[k as usize];
                self.grid_scroll = 0.0;
            }
            Btn::Back => {
                self.screen = if self.deck_for.is_some_and(|k| k >= 10) { Screen::Table } else { Screen::Menu };
                self.deck_for = None;
            }
            Btn::Lib(i) => {
                if self.deck_sel != i {
                    self.grid_scroll = 0.0;
                    self.ph.scroll.remove(&super::phone::pg::DECK);
                }
                self.deck_sel = i;
                if self.form.phone() {
                    self.ph.deck_open = true;
                }
            }
            Btn::PhDeck(open) => self.ph.deck_open = open,
            Btn::PhPaste(k) => self.on_paste(k, now),
            Btn::PhSub(k) => self.ph.sub = k,
            Btn::PhSheet(k) => self.ph.sheet = k,
            Btn::Upd(5) => self.open_updates(),
            Btn::PzDay(_) | Btn::PzPlay(_) | Btn::PzMonth(_) | Btn::PzLevel(_) | Btn::PzEndless => {
                self.on_puzzle_btn(b, now)
            }
            Btn::Use(k) if self.deck_for.is_some_and(|d| d >= 10) => {
                let s = self.deck_for.unwrap() - 10;
                let _ = k;
                self.table_use(s, self.deck_sel, now);
            }
            Btn::Use(k) => {
                let k = k as usize;
                self.slots[k] = self.deck_sel;
                let name = self.library[self.deck_sel].name.clone();
                self.toast(
                    format!("{name} is now {} deck.", if k == you { "your" } else { "the opponent's" }),
                    ME,
                    now,
                );
                if self.deck_for.is_some() {
                    self.screen = Screen::Menu;
                    self.deck_for = None;
                }
            }
            Btn::Theory => self.open_theory(),
            Btn::League
            | Btn::LgBack
            | Btn::LgNew
            | Btn::LgBuild
            | Btn::LgPlay
            | Btn::LgConcede
            | Btn::LgPrizes
            | Btn::LgSet(_)
            | Btn::LgNext
            | Btn::LgAll
            | Btn::LgAdd(_)
            | Btn::LgRem(_)
            | Btn::LgChamp(_)
            | Btn::LgType(_)
            | Btn::LgDom(_)
            | Btn::LgCost(_)
            | Btn::LgRune(..)
            | Btn::LgRuneAuto
            | Btn::LgAuto
            | Btn::LgClear
            | Btn::LgDone
            | Btn::LgTear
            | Btn::LgFlip
            | Btn::LgRevealAll => self.on_league_btn(b, now),
            Btn::Replays => self.open_replays(),
            Btn::Stats => self.open_stats(),
            Btn::MetaUpd | Btn::MetaBack | Btn::MetaRefresh | Btn::MetaApprove | Btn::MetaRevert => {
                self.on_meta_btn(b, now)
            }
            Btn::TopUpd | Btn::TopBack | Btn::TopRefresh | Btn::TopApprove | Btn::TopRevert => self.on_top_btn(b, now),
            Btn::Coll | Btn::CollSave | Btn::CollCancel | Btn::CollClear | Btn::CollCopy => {
                self.on_coll_btn(b, ctx, now)
            }
            Btn::UpOpen => self.on_upgrade_btn(b, ctx, now),
            Btn::Tr(_) => self.on_train_btn(b, ctx, now),
            Btn::Goldfish(f) => self.start_goldfish(self.deck_sel, f == 0, now),
            Btn::SpeedTest => self.start_speed(self.deck_sel, now),
            Btn::SpeedStop => {
                if let Some(j) = &self.speed_job {
                    j.stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Btn::MpCopy => {
                if let Some(c) = self.mp.as_ref().and_then(|m| m.code.clone()) {
                    ctx.copy_text(c);
                    self.toast("Code copied. Send it to your friend.".into(), ME, now);
                }
            }
            Btn::Mp
            | Btn::MpHost
            | Btn::MpJoin
            | Btn::MpDeck(_)
            | Btn::MpFormat(_)
            | Btn::MpReady
            | Btn::MpLeave
            | Btn::MpLobby
            | Btn::Chat
            | Btn::ChatQuick(_)
            | Btn::ChatSend => self.on_mp_btn(b, now),
            Btn::CloseOverlay => self.overlay = None,
            Btn::TBack
            | Btn::TTab(_)
            | Btn::TLegend(_)
            | Btn::TAdd(_)
            | Btn::TDec(_)
            | Btn::TRem(_)
            | Btn::TTune(_)
            | Btn::TFinal(_)
            | Btn::TRun
            | Btn::TStop
            | Btn::TCancel
            | Btn::TSave
            | Btn::TCopy
            | Btn::TEdit
            | Btn::TPlay(_)
            | Btn::TOwned(_)
            | Btn::TFrom(_)
            | Btn::TFromAuto
            | Btn::TPer(_) => self.on_theory_btn(b, now, ctx),
            Btn::NewDeck => self.open_builder(None),
            Btn::EditDeck => self.open_builder(Some(self.deck_sel)),
            Btn::BType(_)
            | Btn::BDom(_)
            | Btn::BFits
            | Btn::BCost(_)
            | Btn::BSide
            | Btn::BAdd(_)
            | Btn::BRem(..)
            | Btn::BInc(..)
            | Btn::BClear
            | Btn::BSave
            | Btn::BClose
            | Btn::BRefresh
            | Btn::BProbe
            | Btn::BProbeCopy
            | Btn::BWebImport(_)
            | Btn::BWebCopy(_)
            | Btn::BWebLoad(_) => self.on_builder_btn(b, now, ctx),
            Btn::Import => {
                self.import = Some(ImportBox {
                    text: String::new(),
                    name: String::new(),
                    parsed_for: String::new(),
                    result: None,
                })
            }
            Btn::ImportCancel => self.import = None,
            Btn::ImportSave => {
                let Some(ib) = self.import.take() else { return };
                let Some(Ok(im)) = ib.result else {
                    self.import = Some(ib);
                    return;
                };
                let name = if ib.name.trim().is_empty() { im.deck.title() } else { ib.name.trim().to_string() };
                self.library.push(LibDeck::new(name.clone(), im.deck, false));
                self.deck_sel = self.library.len() - 1;
                self.grid_scroll = 0.0;
                match library::save(&self.library) {
                    Ok(()) => self.toast(format!("Saved {name}."), OK, now),
                    Err(e) => self.toast(format!("Imported, but couldn't save to disk: {e}"), OPP, now),
                }
            }
            Btn::Delete => {
                let i = self.deck_sel;
                if self.library.get(i).is_none_or(|d| d.builtin) {
                    return;
                }
                let name = self.library.remove(i).name;
                for (k, s) in self.slots.iter_mut().enumerate() {
                    if *s == i {
                        *s = k;
                    } else if *s > i {
                        *s -= 1;
                    }
                }
                self.deck_sel = i.min(self.library.len() - 1);
                let _ = library::save(&self.library);
                self.toast(format!("Deleted {name}."), DIM, now);
            }
            Btn::ArtAll => {
                crate::art::retry_failed();
                crate::art::download_all();
                let pr = crate::art::progress();
                self.toast(
                    if pr.total == 0 {
                        "All card art is already downloaded.".into()
                    } else {
                        format!("Downloading {} card images…", pr.total)
                    },
                    ME,
                    now,
                );
            }
            Btn::ArtToggle => crate::art::set_enabled(!crate::art::enabled()),
            Btn::Copy(kind) => {
                let d = &self.library[self.deck_sel].deck;
                let (txt, what) = match kind {
                    0 => (d.to_code(), "Deck code"),
                    1 => (Ok(d.to_text()), "Text list"),
                    _ => (Ok(d.to_tts()), "TTS list"),
                };
                match txt {
                    Ok(t) => {
                        ctx.copy_text(t);
                        self.toast(format!("{what} copied to the clipboard."), ME, now);
                    }
                    Err(e) => self.toast(e, OPP, now),
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ main menu
    /// The matchup is the subject: your deck and the AI's at full size, facing each other.
    /// Setup sits in one strip below it; one orange action starts the game.
    pub(super) fn draw_menu(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_menu_phone(p, full, now, fr);
        }
        use super::shell::MARGIN;
        let (you, foe) = self.seats();
        let k = (full.height() / 868.0).clamp(0.8, 1.12);
        let w = (full.width() - MARGIN * 2.0).min(1240.0);
        let x0 = full.center().x - w / 2.0;
        let cat = catalog();
        let deckable = cat.deckable().filter(|(_, c)| !c.is_rune()).count();
        let scripted = cat.deckable().filter(|(i, c)| !c.is_rune() && cat.cid(*i).is_some()).count();
        let (row, _) = self.page_head(p, x0, x0 + w, full.top(), None, "Play", "", fr);
        if scripted < deckable {
            text_rot(
                p,
                pos2(row.right(), row.center().y + 2.0),
                Align2::RIGHT_CENTER,
                &format!("{scripted} of {deckable} cards scripted"),
                body(13.0),
                DIM,
                0.0,
            );
        }
        // the matchup takes every pixel the setup strip and the action row leave
        let strip_h = 92.0 * k;
        let act_h = 56.0;
        let gap = 16.0;
        let my = row.bottom();
        let mh = (full.bottom() - MARGIN - act_h - gap - strip_h - gap - my).max(280.0);
        let vgap = 96.0 * k;
        let pw = (w - vgap) / 2.0;
        for slot in 0..2 {
            let r = Rect::from_min_size(pos2(x0 + slot as f32 * (pw + vgap), my), vec2(pw, mh));
            if slot == foe && self.meta.on {
                self.draw_meta_panel(p, r, k);
            } else {
                self.draw_slot(p, r, slot, k, fr);
            }
        }
        let vs = pos2(full.center().x, my + mh / 2.0);
        p.line_segment(
            [vs - vec2(vgap / 2.0 - 6.0, 0.0), vs + vec2(vgap / 2.0 - 6.0, 0.0)],
            Stroke::new(1.0, alpha(GOLD_DK, 0.9)),
        );
        p.circle_filled(vs, 32.0 * k, BG0);
        for (rr, col, lw) in [(32.0, GOLD_DK, 3.0), (32.0, GOLD, 1.2), (26.0, alpha(GOLD, 0.45), 1.0)] {
            p.circle_stroke(vs, rr * k, Stroke::new(lw, col));
        }
        text_rot(p, vs, Align2::CENTER_CENTER, "VS", display(20.0 * k), GOLD2, 0.0);
        // setup strip: four labelled option sets on one grid
        let strip = Rect::from_min_size(pos2(x0, my + mh + gap), vec2(w, strip_h));
        panel(p, strip, 3.0, LINE);
        let (ready, n, left) = self.meta_progress();
        let seg_h = 36.0;
        let groups: [(&str, f32); 4] =
            [("Opponent", 0.29), ("AI difficulty", 0.27), ("Who goes first", 0.24), ("Format", 0.20)];
        let inner = strip.shrink2(vec2(20.0, 0.0));
        let gx_gap = 28.0;
        let mut gx = inner.left();
        for (gi, (name, frac)) in groups.iter().enumerate() {
            let gw = (inner.width() - gx_gap * 3.0) * frac;
            label(p, pos2(gx, strip.top() + 20.0 * k), Align2::LEFT_CENTER, name, 10.5, DIM);
            let row = Rect::from_min_size(pos2(gx, strip.top() + 34.0 * k), vec2(gw, seg_h));
            let (labs, active, btns, sub): (Vec<String>, usize, Vec<Btn>, String) = match gi {
                0 => (
                    vec![
                        "Fixed Deck".into(),
                        if ready < n { format!("Meta Cycle {ready}/{n}") } else { "Meta Cycle".into() },
                    ],
                    self.meta.on as usize,
                    vec![Btn::Meta(0), Btn::Meta(1)],
                    if ready < n {
                        format!("Unlocks at {n}/{n} playable · {left} cards to script")
                    } else if self.meta.on {
                        if self.format == 1 {
                            "A different top-20 legend each match".into()
                        } else {
                            "A different top-20 legend each game".into()
                        }
                    } else {
                        "Plays the deck in the opponent panel".into()
                    },
                ),
                1 => (
                    ai::Level::ALL.iter().map(|l| l.name().to_string()).collect(),
                    ai::Level::ALL.iter().position(|l| *l == self.level).unwrap_or(1),
                    (0..3).map(|i| Btn::Level(i as u8)).collect(),
                    match self.level {
                        ai::Level::Easy => "Plays like a beginner".into(),
                        ai::Level::Normal => "Plans out each turn".into(),
                        ai::Level::Hard => {
                            "Guesses your deck and hand from what you play, and judges positions by what it learned playing itself (thinks up to about a second)"
                                .into()
                        }
                    },
                ),
                2 => (
                    vec!["Random".into(), "Me".into(), "Opponent".into()],
                    self.first_pref as usize,
                    (0..3).map(|i| Btn::First(i as u8)).collect(),
                    if self.format == 1 {
                        "Game 1; then the loser chooses".into()
                    } else {
                        "Going second: one extra rune on turn 1".into()
                    },
                ),
                _ => (
                    vec!["Single".into(), "Bo3".into(), "FFA · 2v2".into()],
                    self.format as usize,
                    vec![Btn::Format(0), Btn::Format(1), Btn::Format(2)],
                    match self.format {
                        1 => "Best of 3 · no battlefield twice · sideboarding".into(),
                        2 => "3-4 players at one table: set up the seats next".into(),
                        _ => "Pick your battlefield before the game".into(),
                    },
                ),
            };
            let sw = (row.width() - 6.0 * (labs.len() as f32 - 1.0)) / labs.len() as f32;
            for (j, lab) in labs.iter().enumerate() {
                let r = Rect::from_min_size(pos2(row.left() + j as f32 * (sw + 6.0), row.top()), vec2(sw, seg_h));
                let locked = gi == 0 && j == 1 && ready < n;
                button_look(
                    p,
                    r,
                    lab,
                    if j == active { selected() } else { option() },
                    if locked { alpha(DIM, 0.7) } else { TXT },
                    self.cur_hover == Some(Hit::Btn(btns[j])),
                    true,
                    0.0,
                );
                fr.hits.push((r, Hit::Btn(btns[j]), false));
                if gi == 1 {
                    fr.tip(r, ["Plays like a beginner", "Plans out each turn", "Guesses your deck and hand from what you play, and judges positions by what it learned playing itself (thinks up to about a second)"].get(j).copied().unwrap_or(""));
                }
            }
            if gi != 1 {
                fr.tip(row, sub.clone());
            }
            gx += gw + gx_gap;
            if gi < 3 {
                p.line_segment(
                    [pos2(gx - gx_gap / 2.0, strip.top() + 14.0), pos2(gx - gx_gap / 2.0, strip.bottom() - 14.0)],
                    Stroke::new(1.0, alpha(LINE, 0.8)),
                );
            }
        }
        // the one action, and what it will do
        let ay = strip.bottom() + gap;
        let ok = self.library[self.slots[you]].playable.is_ok()
            && (if self.meta.on { self.meta_ready() } else { self.library[self.slots[foe]].playable.is_ok() });
        let start_lab = match self.format {
            1 => "Start Best of 3",
            2 => "Set Up the Table",
            _ => "Play vs AI",
        };
        let pr = Rect::from_min_size(pos2(x0 + w - 300.0, ay), vec2(300.0, act_h));
        button_look(p, pr, start_lab, accent(), ON_ACCENT, self.cur_hover == Some(Hit::Btn(Btn::Start)), ok, 0.0);
        if ok {
            fr.hits.push((pr, Hit::Btn(Btn::Start), false));
        }
        let why = if ok {
            String::new()
        } else if !self.library[self.slots[you]].playable.is_ok() {
            "Your deck can't be played yet".into()
        } else if self.meta.on {
            "The meta cycle is still locked".into()
        } else {
            "The opponent's deck can't be played yet".into()
        };
        let lw = pr.left() - x0 - 24.0;
        if !why.is_empty() {
            text_rot(
                p,
                pos2(x0, ay + 18.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &why, bold(14.0), lw),
                bold(14.0),
                WARN,
                0.0,
            );
        }
        let fl = text_rot(
            p,
            pos2(x0, ay + 42.0),
            Align2::LEFT_CENTER,
            "Unofficial fan project, not made or endorsed by Riot Games",
            body(12.0),
            alpha(DIM, 0.8),
            0.0,
        );
        // updates: the live content version, and the panel
        {
            let v = rb_engine::content::version();
            let lab = if self.content.pending.is_some() {
                "Updates · ready next start".to_string()
            } else if v > 0 {
                format!("Updates · content v{v}")
            } else {
                "Updates".to_string()
            };
            let w = p.layout_no_wrap(lab.clone(), bold(12.0), TXT).size().x + 22.0;
            let ur = Rect::from_min_size(pos2(fl.right() + 14.0, fl.center().y - 13.0), vec2(w, 26.0));
            if ur.right() < pr.left() - 8.0 {
                button_look(p, ur, &lab, ghost(), GOLD2, self.cur_hover == Some(Hit::Btn(Btn::Upd(5))), true, 0.0);
                fr.hits.push((ur, Hit::Btn(Btn::Upd(5)), false));
            }
            // training the Hard AI, and how it's going
            let lab = self.train.home_label();
            let w = p.layout_no_wrap(lab.clone(), bold(12.0), TXT).size().x + 22.0;
            let tr = Rect::from_min_size(pos2(ur.right() + 8.0, ur.top()), vec2(w, 26.0));
            if tr.right() < pr.left() - 8.0 {
                button_look(p, tr, &lab, ghost(), GOLD2, self.cur_hover == Some(Hit::Btn(Btn::Tr(0))), true, 0.0);
                fr.hits.push((tr, Hit::Btn(Btn::Tr(0)), false));
                fr.tip(tr, "Let the Hard AI practise against itself, overnight if you like, and get better");
            }
        }
        fr.tip(fl, format!("Card data {} · Core Rules Oct 9, 2026 · {scripted} of {deckable} cards scripted. Not made or endorsed by Riot Games.", cat.meta.scraped));
        self.draw_notices(p, full, now);
    }

    /// Toasts outside a game: a short stack centred near the bottom of the screen.
    pub(super) fn draw_notices(&self, p: &Painter, full: Rect, now: f64) {
        for (j, t) in self.toasts.iter().rev().take(2).enumerate() {
            let age = (now - t.t0) as f32;
            let a = if age < 0.15 {
                age / 0.15
            } else if age > 3.6 {
                ((4.2 - age) / 0.6).max(0.0)
            } else {
                1.0
            };
            let gal = p.layout(t.text.clone(), body(14.0), TXT, 640.0);
            let sz = gal.size() + vec2(36.0, 20.0);
            let r = Rect::from_center_size(
                pos2(full.center().x, full.bottom() - 40.0 - sz.y / 2.0 - j as f32 * (sz.y + 8.0)),
                sz,
            );
            p.rect_filled(r, 2.0, alpha(Color32::from_rgb(17, 18, 21), 0.97 * a));
            p.rect_stroke(r, 2.0, Stroke::new(1.0, alpha(GOLD_DK, a)), egui::StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_size(r.min + vec2(0.0, 8.0), vec2(3.0, r.height() - 16.0)),
                2.0,
                alpha(t.color, a),
            );
            p.galley(r.min + vec2(18.0, 10.0), gal, alpha(TXT, a));
        }
    }

    fn draw_slot(&self, p: &Painter, r: Rect, slot: usize, k: f32, fr: &mut Frame) {
        let (you, _) = self.seats();
        let hov = self.cur_hover == Some(Hit::Btn(Btn::Slot(slot as u8)));
        let d = &self.library[self.slots[slot]];
        frame(p, r, hov);
        let who = if slot == you { ("You", ME) } else { ("Opponent", OPP) };
        // legend and chosen champion side by side, at the largest size the panel allows
        let text_h = 128.0 * k;
        let pad = 24.0;
        let avail = vec2(r.width() - pad * 2.0 - 16.0, r.height() - pad - text_h);
        let champ_s = 0.78;
        let ch = (avail.y).min(avail.x / (1.0 + champ_s) * 1.4);
        let cw = ch / 1.4;
        let total = cw * (1.0 + champ_s) + 16.0;
        let lx = r.center().x - total / 2.0;
        let lr = Rect::from_min_size(pos2(lx, r.top() + pad), vec2(cw, ch));
        if let Some(l) = d.deck.legend {
            cat_face_code(p, lr, cd(l), &code(d, l), CardLook::default());
        }
        if let Some(c) = d.deck.champion {
            let crr = Rect::from_min_size(
                pos2(lr.right() + 16.0, lr.bottom() - ch * champ_s),
                vec2(cw * champ_s, ch * champ_s),
            );
            label(p, pos2(crr.left(), crr.top() - 12.0), Align2::LEFT_CENTER, "Chosen champion", 9.5, DIM);
            cat_face_code(p, crr, cd(c), &code(d, c), CardLook::default());
        }
        // text block under the cards: who; legend; domains and status; deck name. Button on the name row.
        let tx = r.left() + pad;
        let tw = r.width() - pad * 2.0;
        let bw = 160.0;
        let y = lr.bottom() + 22.0 * k;
        label(p, pos2(tx, y), Align2::LEFT_CENTER, who.0, 11.0, who.1);
        let lg = d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_default();
        let (champ, title_l) = match lg.split_once(", ") {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (lg.clone(), String::new()),
        };
        let nr = text_rot(
            p,
            pos2(tx, y + 28.0 * k),
            Align2::LEFT_CENTER,
            &clip_text(p, &champ, display(28.0 * k), tw - bw - 20.0),
            display(28.0 * k),
            GOLD2,
            0.0,
        );
        if !title_l.is_empty() {
            text_rot(
                p,
                pos2(nr.right() + 12.0, y + 30.0 * k),
                Align2::LEFT_CENTER,
                &clip_text(p, &title_l, body(14.0), (tw - bw - 20.0 - nr.width() - 12.0).max(0.0)),
                body(14.0),
                TXT,
                0.0,
            );
        }
        let doms = d.deck.identity();
        let y2 = y + 56.0 * k;
        dots(p, pos2(tx + 6.0, y2), &doms, 5.5);
        let dr = text_rot(
            p,
            pos2(tx + doms.len() as f32 * 17.0 + 4.0, y2),
            Align2::LEFT_CENTER,
            &doms.iter().map(|x| x.name()).collect::<Vec<_>>().join(" / "),
            body(13.0),
            DIM,
            0.0,
        );
        // only say something when the deck has a problem; the deck's own name only when it isn't just
        // the legend's (a starter deck's name repeats what's above it)
        let (st, stc) = status(d);
        if stc != OK {
            label(p, pos2(dr.right() + 14.0, y2), Align2::LEFT_CENTER, &st, 10.5, stc);
        }
        let generic = d.name.starts_with(&champ)
            && d.name.contains(&doms.iter().map(|x| x.name()).collect::<Vec<_>>().join(" / "));
        let deck_line = match &d.playable {
            Err(e) if d.errors() > 0 => format!("{}: {e}", d.name),
            _ if generic => String::new(),
            _ => d.name.clone(),
        };
        if !deck_line.is_empty() {
            text_rot(
                p,
                pos2(tx, y2 + 24.0 * k),
                Align2::LEFT_CENTER,
                &clip_text(p, &deck_line, body(13.0), tw),
                body(13.0),
                TXT,
                0.0,
            );
        }
        let cb = Rect::from_min_size(pos2(r.right() - pad - bw, y + 10.0 * k), vec2(bw, 38.0));
        button_look(p, cb, "CHANGE DECK", slate(), TXT, hov, true, 0.0);
        fr.hits.push((r, Hit::Btn(Btn::Slot(slot as u8)), false));
    }

    /// Opponent panel while the meta cycle is on: the 20 legends in two columns; this round's
    /// opponents so far dimmed, the last one in gold.
    fn draw_meta_panel(&self, p: &Painter, r: Rect, k: f32) {
        frame(p, r, true);
        label(p, pos2(r.left() + 24.0, r.top() + 30.0 * k), Align2::LEFT_CENTER, "Opponent", 11.0, OPP);
        text_rot(
            p,
            pos2(r.left() + 24.0, r.top() + 60.0 * k),
            Align2::LEFT_CENTER,
            "Meta cycle",
            display(28.0 * k),
            GOLD2,
            0.0,
        );
        let ids = self.meta_decks();
        let n = ids.len();
        let done = self.meta.cycle.played_this_round(n);
        let (ready, _, _) = self.meta_progress();
        let sub = if ready < n {
            format!("Locked: {ready}/{n} decks playable so far")
        } else if self.meta.cycle.round == 0 {
            format!("Top {n} legends, shuffled; each once, then reshuffle")
        } else {
            format!("Round {} · {done}/{n} played · no back-to-back repeats", self.meta.cycle.round)
        };
        text_rot(
            p,
            pos2(r.left() + 24.0, r.top() + 88.0 * k),
            Align2::LEFT_CENTER,
            &clip_text(p, &sub, body(13.0), r.width() - 48.0),
            body(13.0),
            DIM,
            0.0,
        );
        let left: Vec<usize> = self.meta.cycle.bag.clone();
        let y0 = r.top() + 112.0 * k;
        let rows = n.div_ceil(2);
        let rh = ((r.bottom() - 18.0 - y0) / rows.max(1) as f32).min(30.0);
        let colw = (r.width() - 40.0) / 2.0;
        for (j, &i) in ids.iter().enumerate() {
            let d = &self.library[i];
            let Some(mi) = d.meta else { continue };
            let m = &rb_engine::meta::entries()[mi];
            let row = Rect::from_min_size(
                pos2(r.left() + 20.0 + (j / rows) as f32 * colw, y0 + (j % rows) as f32 * rh),
                vec2(colw - 8.0, rh - 3.0),
            );
            let met = self.meta.cycle.round > 0 && !left.contains(&j);
            let last = self.meta.cycle.last == Some(j);
            if last {
                row_box(p, row, true, false);
            }
            let col = if last {
                GOLD2
            } else if met {
                alpha(DIM, 0.7)
            } else {
                TXT
            };
            text_rot(
                p,
                pos2(row.left() + 26.0, row.center().y),
                Align2::RIGHT_CENTER,
                &m.rank.to_string(),
                figure(11.0),
                if met { alpha(DIM, 0.7) } else { DIM },
                0.0,
            );
            text_rot(
                p,
                pos2(row.left() + 34.0, row.center().y),
                Align2::LEFT_CENTER,
                &clip_text(p, &m.legend, bold(13.5), colw - 90.0),
                bold(13.5),
                col,
                0.0,
            );
            let doms = d.deck.identity();
            dots(
                p,
                pos2(row.right() - 10.0 - (doms.len() as f32 - 1.0) * 12.0, row.center().y),
                &doms,
                if met { 3.0 } else { 4.0 },
            );
        }
    }

    // ------------------------------------------------------------------ deck library
    pub(super) fn draw_decks(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_decks_phone(p, full, now, fr);
        }
        let (you, _) = self.seats();
        let modal = self.import.is_some() || self.coll_box.is_some();
        let hov = |h: Hit| !modal && self.cur_hover == Some(h);
        // header: where you are, then the page's actions right to left by importance
        use super::shell::MARGIN;
        let (x0, x1) = (full.left() + MARGIN, full.right() - MARGIN);
        let title_s = match self.deck_for {
            Some(s) if s >= 10 => {
                if s - 10 == self.table_you() {
                    "Choose your deck".to_string()
                } else {
                    format!("Choose a deck for seat {}", s - 9)
                }
            }
            Some(s) => format!("Choose a deck for {}", if s == you { "you" } else { "the AI" }),
            None => "Deck Library".into(),
        };
        let crumb = match self.deck_for {
            Some(s) if s >= 10 => Some(("Table", Btn::Back)),
            Some(_) => Some(("Play", Btn::Back)),
            None => None,
        };
        let mine = self.library.iter().filter(|d| !d.builtin).count();
        let sub = format!("{} decks · {mine} of your own", self.library.len());
        let (row, tend) = self.page_head(p, x0, x1, full.top(), crumb, &title_s, &sub, fr);
        let bh = 40.0;
        let mut rx = x1;
        let mut place = |lab: &str, h: f32| -> Rect {
            let w = btn_width(p, lab, h);
            let r = Rect::from_min_size(pos2(rx - w, row.center().y - h / 2.0), vec2(w, h));
            rx = r.left() - 10.0;
            r
        };
        // the import is the next action here, unless you came to choose a deck for a side
        let imp = place("Import Deck", bh);
        button_look(
            p,
            imp,
            "Import Deck",
            if self.deck_for.is_none() { accent() } else { slate() },
            TXT,
            hov(Hit::Btn(Btn::Import)),
            true,
            0.0,
        );
        fr.hits.push((imp, Hit::Btn(Btn::Import), false));
        let nd = place("Build a Deck", bh);
        button_look(p, nd, "Build a Deck", slate(), TXT, hov(Hit::Btn(Btn::NewDeck)), true, 0.0);
        fr.hits.push((nd, Hit::Btn(Btn::NewDeck), false));
        // card art: settings, so the quietest controls on the row
        let (have, all) = crate::art::cached_count();
        let pr = crate::art::progress();
        let on = crate::art::enabled();
        let dl_label = if pr.running {
            format!("Downloading {}/{}", pr.done, pr.total)
        } else if have >= all {
            "Art Downloaded".into()
        } else {
            "Download All Art".into()
        };
        let dl = place(&dl_label, 34.0);
        let dl_ok = !pr.running && have < all;
        if dl.left() > tend + 12.0 {
            button_look(p, dl, &dl_label, ghost(), TXT, hov(Hit::Btn(Btn::ArtAll)), dl_ok, 0.0);
            if dl_ok {
                fr.hits.push((dl, Hit::Btn(Btn::ArtAll), false));
            }
            fr.tip(dl, format!("{have} of {all} images saved for offline play"));
            if pr.running && pr.failed > 0 {
                text_rot(
                    p,
                    pos2(dl.center().x, dl.bottom() + 6.0),
                    Align2::CENTER_CENTER,
                    &format!("{} failed", pr.failed),
                    body(10.5),
                    WARN,
                    0.0,
                );
            }
        }
        let tg_label = if on { "Card Art: On" } else { "Card Art: Off" };
        let tg = place(tg_label, 34.0);
        if tg.left() > tend + 12.0 {
            button_look(
                p,
                tg,
                tg_label,
                ghost(),
                if on { TXT } else { WARN },
                hov(Hit::Btn(Btn::ArtToggle)),
                true,
                0.0,
            );
            fr.hits.push((tg, Hit::Btn(Btn::ArtToggle), false));
            fr.tip(tg, "Official card scans, or the drawn frames");
        }
        // columns
        let body_r = Rect::from_min_max(pos2(x0, row.bottom()), pos2(x1, full.bottom() - MARGIN));
        let narrow = full.width() < 1320.0;
        let list = Rect::from_min_size(body_r.min, vec2(if narrow { 270.0 } else { 330.0 }, body_r.height()));
        let prev_w = if narrow { 250.0 } else { 300.0 };
        let center = Rect::from_min_max(
            pos2(list.right() + 16.0, body_r.top()),
            pos2(body_r.right() - prev_w - 16.0, body_r.bottom()),
        );
        let prev = Rect::from_min_max(pos2(center.right() + 16.0, body_r.top()), body_r.max);
        // ---- deck list
        panel(p, list, 14.0, LINE);
        // your collection sits above the list
        let cb = Rect::from_min_size(list.min + vec2(10.0, 10.0), vec2(list.width() - 20.0, 40.0));
        self.draw_coll_button(p, cb, hov(Hit::Btn(Btn::Coll)), fr);
        let inner = Rect::from_min_max(pos2(list.left() + 10.0, cb.bottom() + 8.0), list.max - vec2(10.0, 10.0));
        let lp = p.with_clip_rect(inner.intersect(p.clip_rect()));
        let row_h = 74.0;
        // display order: your imports, the starters, the meta decks, then a top deck per legend, each under a label
        let groups: [(&str, Vec<usize>); 4] = [
            ("Your decks", (0..self.library.len()).filter(|&i| !self.library[i].builtin).collect()),
            (
                "Starter decks",
                (0..self.library.len())
                    .filter(|&i| {
                        self.library[i].builtin && self.library[i].meta.is_none() && self.library[i].top.is_none()
                    })
                    .collect(),
            ),
            (
                if rb_engine::meta::is_updated() { "Meta decks · new" } else { "Meta decks" },
                (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect(),
            ),
            (
                if rb_engine::top::is_updated() { "Top decks · new" } else { "Top decks" },
                (0..self.library.len()).filter(|&i| self.library[i].top.is_some()).collect(),
            ),
        ];
        let content_h: f32 =
            groups.iter().filter(|g| !g.1.is_empty()).map(|g| 30.0 + g.1.len() as f32 * (row_h + 6.0)).sum();
        let max_scroll = (content_h - inner.height()).max(0.0);
        let sc = self.lib_scroll.min(max_scroll);
        let mut y = inner.top() - sc;
        for (gname, ids) in &groups {
            if ids.is_empty() {
                continue;
            }
            label(
                &lp,
                pos2(inner.left() + 4.0, y + 14.0),
                Align2::LEFT_CENTER,
                &format!("{gname} · {}", ids.len()),
                10.5,
                DIM,
            );
            // meta: build a new one from recent tournament results; top decks: re-pull after new events
            let upd = if gname.starts_with("Meta decks") {
                Some(Btn::MetaUpd)
            } else if gname.starts_with("Top decks") {
                Some(Btn::TopUpd)
            } else {
                None
            };
            if let Some(b) = upd {
                let ub = Rect::from_min_size(pos2(inner.right() - 84.0, y + 2.0), vec2(84.0, 24.0));
                button_look(&lp, ub, "Update", ghost(), GOLD2, hov(Hit::Btn(b)), true, 0.0);
                let vis = ub.intersect(inner);
                if vis.height() > 4.0 {
                    fr.hits.push((vis, Hit::Btn(b), false));
                }
            }
            y += 30.0;
            for &i in ids {
                let d = &self.library[i];
                let r = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), row_h));
                y += row_h + 6.0;
                if r.bottom() < inner.top() || r.top() > inner.bottom() {
                    continue;
                }
                let on = self.deck_sel == i;
                let hv = hov(Hit::Btn(Btn::Lib(i)));
                row_box(&lp, r, on, hv);
                let t = clip_text(&lp, &d.name, bold(15.0), r.width() - 30.0);
                text_rot(
                    &lp,
                    r.min + vec2(14.0, 19.0),
                    Align2::LEFT_CENTER,
                    &t,
                    bold(15.0),
                    if on { GOLD2 } else { TXT },
                    0.0,
                );
                let sub = d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "No legend".into());
                text_rot(
                    &lp,
                    r.min + vec2(14.0, 39.0),
                    Align2::LEFT_CENTER,
                    &clip_text(&lp, &sub, body(12.5), r.width() - 30.0),
                    body(12.5),
                    DIM,
                    0.0,
                );
                dots(&lp, r.min + vec2(20.0, 58.0), &d.deck.identity(), 5.0);
                let (st, stc) = status(d);
                let st_r = label(&lp, pos2(r.right() - 12.0, r.top() + 58.0), Align2::RIGHT_CENTER, &st, 10.0, stc);
                let mut bx = r.left() + 60.0;
                if let Some(mi) = d.meta {
                    let m = &rb_engine::meta::entries()[mi];
                    bx += 4.0
                        + chip(
                            &lp,
                            pos2(bx, r.top() + 58.0),
                            &format!("#{}{}", m.rank, if m.proven() { " · EVENT" } else { "" }),
                            alpha(GOLD, 0.9),
                        );
                }
                if let Some(t) = d.top.and_then(|k| rb_engine::top::entries().get(k)) {
                    bx += 4.0
                        + if t.best_of() {
                            chip(&lp, pos2(bx, r.top() + 58.0), "BEST-OF", alpha(GOLD, 0.9))
                        } else {
                            chip(&lp, pos2(bx, r.top() + 58.0), "COMMUNITY", ME)
                        };
                }
                for (s, col) in [(0usize, ME), (1, OPP)] {
                    if self.slots[s] == i {
                        bx += 4.0 + chip(&lp, pos2(bx, r.top() + 58.0), if s == 0 { "YOU" } else { "AI" }, col);
                    }
                }
                if let Some(sh) = self.short_of(i) {
                    // only when it fits before the status on the right
                    let t = if sh.all_n == 0 { "OWNED".to_string() } else { format!("NEED {}", sh.all_n) };
                    let room = st_r.left() - 8.0 - bx;
                    if lp.layout_no_wrap(t.clone(), bold(9.5), TXT).size().x + 12.0 <= room {
                        chip(&lp, pos2(bx, r.top() + 58.0), &t, if sh.all_n == 0 { OK } else { WARN });
                    }
                }
                let vis = r.intersect(inner);
                if vis.height() > 4.0 {
                    fr.hits.push((vis, Hit::Btn(Btn::Lib(i)), false));
                }
            }
        }
        // ---- selected deck
        let Some(d) = self.library.get(self.deck_sel) else { return };
        panel(p, center, 14.0, LINE);
        let ci = center.shrink(18.0);
        let mut y = ci.top();
        let fw = 96.0;
        let fh = fw * 1.4;
        let mut fx = ci.left();
        for i in d.deck.legend.into_iter().chain(d.deck.champion) {
            let r = Rect::from_min_size(pos2(fx, y), vec2(fw, fh));
            let unscripted = catalog().cid(i).is_none();
            cat_face_code(
                p,
                r,
                cd(i),
                &code(d, i),
                CardLook {
                    dim: unscripted,
                    ribbon: Some(if Some(i) == d.deck.legend { "LEGEND" } else { "CHAMPION" }),
                    glow: if hov(Hit::Cat(i)) { Some(GOLD2) } else { None },
                    ..Default::default()
                },
            );
            fr.hits.push((r, Hit::Cat(i), false));
            fx += fw + 12.0;
        }
        // beside the two cards when there's room, under them when there isn't
        let stack = ci.right() - (fx + 10.0) < 440.0;
        let (tx, hy) = if stack { (ci.left(), y + fh + 14.0) } else { (fx + 10.0, y) };
        let tw = ci.right() - tx;
        text_rot(
            p,
            pos2(tx, hy + 14.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &d.name, bold(24.0), tw),
            bold(24.0),
            TXT,
            0.0,
        );
        dots(p, pos2(tx + 8.0, hy + 44.0), &d.deck.identity(), 7.0);
        let idn = d.deck.identity().iter().map(|x| x.name()).collect::<Vec<_>>().join(" / ");
        text_rot(
            p,
            pos2(tx + 8.0 + d.deck.identity().len() as f32 * 20.0 + 4.0, hy + 44.0),
            Align2::LEFT_CENTER,
            &idn,
            body(13.0),
            DIM,
            0.0,
        );
        if let Some(mi) = d.meta {
            let m = &rb_engine::meta::entries()[mi];
            let ix = tx
                + 8.0
                + d.deck.identity().len() as f32 * 20.0
                + 4.0
                + p.layout_no_wrap(idn.clone(), body(13.0), DIM).size().x
                + 14.0;
            let line = format!("META #{} · TIER {} · {}", m.rank, m.tier, m.provenance());
            text_rot(
                p,
                pos2(ix, hy + 44.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &line, body(12.5), ci.right() - ix),
                body(12.5),
                if m.proven() { GOLD2 } else { DIM },
                0.0,
            );
        }
        if let Some(t) = d.top.and_then(|k| rb_engine::top::entries().get(k)) {
            let ix = tx
                + 8.0
                + d.deck.identity().len() as f32 * 20.0
                + 4.0
                + p.layout_no_wrap(idn.clone(), body(13.0), DIM).size().x
                + 14.0;
            text_rot(
                p,
                pos2(ix, hy + 44.0),
                Align2::LEFT_CENTER,
                &clip_text(
                    p,
                    if t.best_of() { "TOP DECK · BEST-OF" } else { "TOP DECK · COMMUNITY LIST" },
                    body(12.5),
                    ci.right() - ix,
                ),
                body(12.5),
                if t.best_of() { GOLD2 } else { DIM },
                0.0,
            );
        }
        // counters
        let side_n: u32 = d.deck.side.iter().map(|x| x.1).sum();
        let stats = [
            ("MAIN", format!("{}/40", d.deck.main_count()), d.deck.main_count() >= 40),
            ("RUNES", format!("{}/12", d.deck.rune_count()), d.deck.rune_count() == 12),
            ("BATTLEFIELDS", format!("{}/3", d.deck.bfs.len()), d.deck.bfs.len() == 3),
            ("SIDEBOARD", side_n.to_string(), side_n <= 10),
        ];
        let mut sx = tx;
        for (lab, val, good) in stats {
            let r = Rect::from_min_size(pos2(sx, hy + 62.0), vec2(104.0, 46.0));
            tile(p, r);
            label(p, r.center_top() + vec2(0.0, 14.0), Align2::CENTER_CENTER, lab, 9.5, DIM);
            text_rot(
                p,
                r.center_top() + vec2(0.0, 32.0),
                Align2::CENTER_CENTER,
                &val,
                bold(16.0),
                if good { TXT } else { OPP },
                0.0,
            );
            sx += 112.0;
        }
        // issues / status line
        let mut iy = hy + 122.0;
        let (st, stc) = status(d);
        let headline = match &d.playable {
            Ok(_) => String::new(),
            Err(_) if d.errors() > 0 => "This list breaks a deck construction rule:".to_string(),
            Err(e) => e.clone(),
        };
        text_rot(p, pos2(tx, iy), Align2::LEFT_CENTER, &st, bold(11.5), stc, 0.0);
        iy += 4.0;
        iy += text_wrap(
            p,
            pos2(tx + p.layout_no_wrap(st.clone(), bold(11.5), TXT).size().x + 10.0, iy - 12.0),
            tw - 120.0,
            &headline,
            body(13.0),
            TXT,
            0.0,
            center.center(),
        ) - 8.0;
        for is in d.issues.iter().filter(|i| i.error).take(3) {
            iy += 4.0
                + text_wrap(
                    p,
                    pos2(tx, iy + 6.0),
                    tw,
                    &format!("• {}", is.msg),
                    body(12.5),
                    mix(OPP, TXT, 0.35),
                    0.0,
                    center.center(),
                );
        }
        if d.errors() > 3 {
            iy += 18.0;
            text_rot(p, pos2(tx, iy), Align2::LEFT_CENTER, &format!("+{} more", d.errors() - 3), body(12.0), DIM, 0.0);
        }
        for is in d.issues.iter().filter(|i| !i.error).take(1) {
            iy += 4.0
                + text_wrap(
                    p,
                    pos2(tx, iy + 6.0),
                    tw,
                    &format!("• {}", is.msg),
                    body(12.5),
                    WARN,
                    0.0,
                    center.center(),
                );
        }
        // a top deck: where the list is from, in full
        if let Some(t) = d.top.and_then(|k| rb_engine::top::entries().get(k)) {
            iy += 6.0
                + text_wrap(
                    p,
                    pos2(tx, iy + 8.0),
                    tw,
                    &t.provenance(),
                    body(12.5),
                    if t.best_of() { GOLD2 } else { DIM },
                    0.0,
                    center.center(),
                );
        }
        y = if stack { iy + 6.0 } else { (hy + fh).max(iy + 6.0) } + 14.0;
        // action buttons
        let mut bx = ci.left();
        let row_y = std::cell::Cell::new(y);
        let btn = |p: &Painter,
                   fr: &mut Frame,
                   bx: &mut f32,
                   label: &str,
                   b: Btn,
                   fill: (Color32, Color32),
                   tc: Color32,
                   enabled: bool,
                   w: f32| {
            // wrap to a second row rather than run past the panel
            if *bx + w > ci.right() + 0.5 {
                *bx = ci.left();
                row_y.set(row_y.get() + 44.0);
            }
            let r = Rect::from_min_size(pos2(*bx, row_y.get()), vec2(w, 36.0));
            button_look(p, r, label, fill, tc, hov(Hit::Btn(b)), enabled, 0.0);
            if enabled {
                fr.hits.push((r, Hit::Btn(b), false));
            }
            *bx += w + 8.0;
        };
        let playable = d.playable.is_ok();
        let dark = ON_ACCENT;
        let bw = |lab: &str| btn_width(p, lab, 36.0);
        let pick = |s: usize| if self.deck_for == Some(s) { (accent(), dark) } else { (slate(), TXT) };
        if let Some(s) = self.deck_for.filter(|&s| s >= 10) {
            let lab = if s - 10 == self.table_you() {
                "Use This Deck".to_string()
            } else {
                format!("Use for Seat {}", s - 9)
            };
            btn(p, fr, &mut bx, &lab, Btn::Use(0), accent(), dark, playable, bw(&lab).max(150.0));
        } else {
            let (f0, t0) = pick(0);
            btn(p, fr, &mut bx, "Use for You", Btn::Use(0), f0, t0, playable, bw("Use for You"));
            let (f1, t1) = pick(1);
            btn(p, fr, &mut bx, "Use for AI", Btn::Use(1), f1, t1, playable, bw("Use for AI"));
        }
        let ed = if d.builtin { "Edit a Copy" } else { "Edit" };
        btn(p, fr, &mut bx, ed, Btn::EditDeck, slate(), TXT, true, bw(ed).max(80.0));
        // sharing: quiet, side by side, and kept together when the row wraps
        bx += 6.0;
        let copy_w = bw("Copy Code") + bw("Copy Text") + bw("Copy TTS") - 36.0 + 16.0;
        if bx + copy_w > ci.right() + 0.5 {
            bx = ci.left();
            row_y.set(row_y.get() + 44.0);
        }
        btn(p, fr, &mut bx, "Copy Code", Btn::Copy(0), ghost(), TXT, d.deck.legend.is_some(), bw("Copy Code") - 12.0);
        btn(p, fr, &mut bx, "Copy Text", Btn::Copy(1), ghost(), TXT, true, bw("Copy Text") - 12.0);
        btn(p, fr, &mut bx, "Copy TTS", Btn::Copy(2), ghost(), TXT, true, bw("Copy TTS") - 12.0);
        if !d.builtin {
            if bx + 96.0 <= ci.right() {
                bx = bx.max(ci.right() - 96.0);
            }
            btn(p, fr, &mut bx, "Delete", Btn::Delete, red(), Color32::WHITE, true, 96.0);
        }
        y = row_y.get() + 50.0;
        // goldfish: play it against nobody, or the speed test and its result
        if playable {
            y += self.draw_speed_strip(
                p,
                Rect::from_min_size(pos2(ci.left(), y - 6.0), vec2(ci.width(), 64.0)),
                self.deck_sel,
                fr,
            ) + 6.0;
        }
        // against your collection: what's missing and what it costs
        let short = self.short_of(self.deck_sel);
        if let Some(s) = &short {
            y += self.draw_coll_strip(p, Rect::from_min_size(pos2(ci.left(), y - 6.0), vec2(ci.width(), 50.0)), s, fr)
                + 6.0;
        }
        // card grid
        let grid = Rect::from_min_max(pos2(ci.left(), y), ci.max);
        let gp = p.with_clip_rect(grid.intersect(p.clip_rect()));
        let cw = 100.0;
        let ch = cw * 1.4;
        let gx = 12.0;
        let cols = (((grid.width() + gx) / (cw + gx)).floor() as usize).max(1);
        let mut sections: Vec<(&str, Vec<(usize, u32)>)> = vec![];
        let mut main = d.deck.main.clone();
        main.sort_by_key(|&(i, _)| (cd(i).ctype != "Unit", cd(i).energy.unwrap_or(0), cd(i).full.clone()));
        sections.push(("MAIN DECK", main));
        let mut bfs: Vec<(usize, u32)> = vec![];
        for &b in &d.deck.bfs {
            match bfs.iter_mut().find(|x| x.0 == b) {
                Some(x) => x.1 += 1,
                None => bfs.push((b, 1)),
            }
        }
        sections.push(("BATTLEFIELDS", bfs));
        sections.push(("RUNES", d.deck.runes.clone()));
        if !d.deck.side.is_empty() {
            sections.push(("SIDEBOARD", d.deck.side.clone()));
        }
        if !d.deck.legends.is_empty() {
            sections.push(("EXTRA LEGENDS", d.deck.legends.iter().map(|&l| (l, 1)).collect()));
        }
        let mut total_h = 0.0;
        for (_, v) in &sections {
            total_h += 30.0 + v.len().div_ceil(cols) as f32 * (ch + 14.0);
        }
        let gmax = (total_h - grid.height()).max(0.0);
        let gsc = self.grid_scroll.min(gmax);
        let mut gy = grid.top() - gsc;
        for (lab, v) in &sections {
            if v.is_empty() {
                continue;
            }
            let n: u32 = v.iter().map(|x| x.1).sum();
            // Cinzel's 1 reads as I, so the count is set in the figure face
            let hr = heading(&gp, pos2(grid.left(), gy + 12.0), &title_case(lab), 17.0, None);
            let nr = text_rot(
                &gp,
                pos2(hr.right() + 10.0, gy + 12.0),
                Align2::LEFT_CENTER,
                &n.to_string(),
                figure(14.0),
                GOLD2,
                0.0,
            );
            gp.line_segment(
                [pos2(nr.right() + 12.0, gy + 12.0), pos2(grid.right(), gy + 12.0)],
                Stroke::new(1.0, alpha(GOLD, 0.35)),
            );
            gy += 30.0;
            for (k, &(i, cnt)) in v.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(grid.left() + (k % cols) as f32 * (cw + gx), gy + (k / cols) as f32 * (ch + 14.0)),
                    vec2(cw, ch),
                );
                if r.bottom() < grid.top() || r.top() > grid.bottom() {
                    continue;
                }
                let c = cd(i);
                let unscripted = catalog().cid(i).is_none() && !c.is_rune();
                let h = hov(Hit::Cat(i));
                if cnt > 1 {
                    for s in (1..cnt.min(3)).rev() {
                        let o = vec2(s as f32 * 4.0, -(s as f32) * 4.0);
                        grad_rr(&gp, r.translate(o), 9.0, 0.0, mix(cat_colors(c).0, BG0, 0.6), BG0);
                        outline_rr(&gp, r.translate(o), 9.0, 0.0, Stroke::new(1.0, alpha(GOLD, 0.35)));
                    }
                }
                cat_face_code(
                    &gp,
                    r,
                    c,
                    &code(d, i),
                    CardLook {
                        dim: unscripted,
                        ribbon: if unscripted { Some("NOT SCRIPTED") } else { None },
                        glow: if h { Some(GOLD2) } else { None },
                        ..Default::default()
                    },
                );
                let bc = pos2(r.center().x, r.bottom() + 1.0);
                badge(&gp, bc, &format!("x{cnt}"), GOLD2);
                // short of this card: how many more you need, bottom left
                if let Some(n) = short.as_ref().and_then(|s| s.all.iter().find(|n| n.card == i)) {
                    badge(&gp, pos2(r.left() + 16.0, r.bottom() + 1.0), &format!("-{}", n.short()), OPP);
                }
                let vis = r.intersect(grid);
                if vis.height() > 4.0 {
                    fr.hits.push((vis, Hit::Cat(i), false));
                }
            }
            gy += v.len().div_ceil(cols) as f32 * (ch + 14.0);
        }
        fr.scroll = Some((inner, grid));
        fr.scroll_max = (max_scroll, gmax);
        // ---- preview
        panel(p, prev, 14.0, LINE);
        let show = match self.cur_hover {
            Some(Hit::Cat(i)) if !modal => Some(i),
            _ => d.deck.champion.or(d.deck.legend),
        };
        if let Some(i) = show {
            let c = cd(i);
            let rr = Rect::from_min_size(prev.min + vec2(14.0, 14.0), vec2(prev.width() - 28.0, prev.height() - 28.0));
            let used = card_reader_cat(p, rr, i, Some(&code(d, i)), catalog().cid(i), None);
            if catalog().cid(i).is_none() && !c.is_rune() {
                text_rot(
                    p,
                    pos2(rr.left(), rr.top() + used + 14.0),
                    Align2::LEFT_CENTER,
                    "Not scripted yet",
                    bold(13.0),
                    WARN,
                    0.0,
                );
            }
        }
        if self.import.is_some() {
            self.draw_import(p, full, now, fr);
        }
        if self.coll_box.is_some() {
            self.draw_coll_box(p, full, fr);
        }
    }

    pub(super) fn draw_import(&self, p: &Painter, full: Rect, _now: f64, fr: &mut Frame) {
        let Some(ib) = &self.import else { return };
        let ph = self.form.phone().then(|| {
            super::phone_menus::ph_dialog(p, full, "Import a Deck", "Deck code, link, text list or TTS", true, fr)
        });
        if ph.is_none() {
            p.rect_filled(full, 0.0, alpha(BG0, 0.82));
        }
        // a click outside closes it only while nothing's pasted
        if ib.text.trim().is_empty() {
            fr.hits.push((full, Hit::Btn(Btn::ImportCancel), true));
        } else {
            fr.hits.push((full, Hit::Pick(0), true));
        }
        let (r, mut y, x, w) = if let Some(d) = &ph {
            fr.edits = Some((d.text, d.name.unwrap_or(d.text)));
            self.ph_paste(p, d.paste, 0, fr);
            (d.r, d.res.top(), d.res.left(), d.res.width())
        } else {
            let r = Rect::from_center_size(
                full.center(),
                vec2(760.0f32.min(full.width() - 40.0), 600.0f32.min(full.height() - 40.0)),
            );
            glow(p, r, 18.0, 0.0, GOLD, 18.0, 0.35);
            panel(p, r, 18.0, GOLD);
            fr.hits.push((r, Hit::Pick(0), true)); // swallow clicks inside the dialog
            text_rot(p, r.min + vec2(28.0, 34.0), Align2::LEFT_CENTER, "Import a Deck", display(28.0), GOLD2, 0.0);
            text_rot(
                p,
                r.min + vec2(28.0, 62.0),
                Align2::LEFT_CENTER,
                "Deck code, link, text list or TTS",
                body(13.0),
                DIM,
                0.0,
            );
            let tr = Rect::from_min_size(r.min + vec2(24.0, 82.0), vec2(r.width() - 48.0, 240.0));
            field(p, tr);
            let nr = Rect::from_min_size(pos2(tr.left(), tr.bottom() + 14.0), vec2(tr.width() * 0.6, 34.0));
            field(p, nr);
            fr.edits = Some((tr, nr));
            (r, nr.bottom() + 24.0, r.left() + 28.0, r.width() - 56.0)
        };
        // live result
        let mut ok = false;
        match &ib.result {
            None => {
                if crate::webdecks::link_of(&ib.text).is_some() {
                    text_rot(p, pos2(x, y + 8.0), Align2::LEFT_CENTER, "Reading the link…", body(13.5), ME, 0.0);
                }
            }
            Some(Err(e)) => {
                text_wrap(p, pos2(x, y), w, e, body(13.5), OPP, 0.0, r.center());
            }
            Some(Ok(im)) => {
                let d = &im.deck;
                ok = d.legend.is_some() || d.main_count() > 0;
                let legend = d.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "no legend".into());
                let line = format!(
                    "{} · {} · {} main · {} runes · {} battlefields{}",
                    im.format.name(),
                    legend,
                    d.main_count(),
                    d.rune_count(),
                    d.bfs.len(),
                    if d.side.is_empty() {
                        String::new()
                    } else {
                        format!(" · {} sideboard", d.side.iter().map(|x| x.1).sum::<u32>())
                    }
                );
                y += text_wrap(p, pos2(x, y), w, &line, bold(13.5), TXT, 0.0, r.center()) + 6.0;
                let issues = d.validate();
                let errs: Vec<_> = issues.iter().filter(|i| i.error).collect();
                let uns = d.unscripted().len();
                for pr in im.problems.iter().take(3) {
                    y += 2.0 + text_wrap(p, pos2(x, y), w, &format!("• {pr}"), body(12.5), OPP, 0.0, r.center());
                }
                for e in errs.iter().take(3) {
                    y += 2.0
                        + text_wrap(
                            p,
                            pos2(x, y),
                            w,
                            &format!("• {}", e.msg),
                            body(12.5),
                            mix(OPP, TXT, 0.35),
                            0.0,
                            r.center(),
                        );
                }
                let summary = if errs.is_empty() && uns == 0 {
                    ("Legal · playable".to_string(), OK)
                } else if uns > 0 {
                    (format!("{uns} unscripted card(s)"), WARN)
                } else {
                    ("Not legal yet · you can fix it later".to_string(), DIM)
                };
                text_wrap(p, pos2(x, y + 4.0), w, &summary.0, body(12.5), summary.1, 0.0, r.center());
            }
        }
        if let Some(d) = &ph {
            return self.ph_dialog_btns(
                p,
                d.btns,
                &[("Cancel", Btn::ImportCancel, slate(), true), ("Save Deck", Btn::ImportSave, accent(), ok)],
                fr,
            );
        }
        let save = Rect::from_min_size(pos2(r.right() - 24.0 - 150.0, r.bottom() - 60.0), vec2(150.0, 42.0));
        let cancel = Rect::from_min_size(pos2(save.left() - 12.0 - 120.0, save.top()), vec2(120.0, 42.0));
        button_look(
            p,
            save,
            "Save Deck",
            accent(),
            ON_ACCENT,
            self.cur_hover == Some(Hit::Btn(Btn::ImportSave)),
            ok,
            0.0,
        );
        button_look(p, cancel, "Cancel", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::ImportCancel)), true, 0.0);
        if ok {
            fr.hits.push((save, Hit::Btn(Btn::ImportSave), true));
        }
        fr.hits.push((cancel, Hit::Btn(Btn::ImportCancel), true));
    }
}

/// Small rounded label; returns its width.
pub(super) fn chip(p: &Painter, left_center: Pos2, label: &str, col: Color32) -> f32 {
    let w = p.layout_no_wrap(label.to_string(), bold(9.5), TXT).size().x + 12.0;
    let r = Rect::from_min_size(left_center - vec2(0.0, 8.0), vec2(w, 16.0));
    p.rect_filled(r, 2.0, alpha(col, 0.18));
    p.rect_stroke(r, 2.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, bold(9.5), mix(col, TXT, 0.6));
    w
}

/// Shorten text with an ellipsis to fit `w`.
pub(super) fn clip_text(p: &Painter, s: &str, font: egui::FontId, w: f32) -> String {
    if p.layout_no_wrap(s.to_string(), font.clone(), TXT).size().x <= w {
        return s.to_string();
    }
    let mut t: Vec<char> = s.chars().collect();
    while !t.is_empty() {
        t.pop();
        let c: String = t.iter().collect::<String>() + "…";
        if p.layout_no_wrap(c.clone(), font.clone(), TXT).size().x <= w {
            return c;
        }
    }
    String::new()
}
