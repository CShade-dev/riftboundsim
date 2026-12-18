//! Updates: a panel over any screen (More › Updates on a phone, the link under Play on desktop) with
//! the live content in use and downloaded, a Check Now, where updates come from, and the app's own
//! version and how a new one arrives.

use super::decks_ui::clip_text;
use super::*;
use crate::content::{self, Found};

/// "2 hours ago"
fn ago(t: u64, now: u64) -> String {
    if t == 0 {
        return "never".into();
    }
    let s = now.saturating_sub(t);
    if s < 90 {
        "just now".into()
    } else if s < 5400 {
        format!("{} minutes ago", s / 60)
    } else if s < 129_600 {
        format!("{} hours ago", s / 3600)
    } else {
        format!("{} days ago", s / 86_400)
    }
}

impl App {
    pub(super) fn open_updates(&mut self) {
        self.upd = true;
        self.ph.more = false;
    }

    /// The result of a background check, as a toast (an automatic check stays quiet unless it found
    /// something).
    pub(super) fn poll_content(&mut self, now: f64) {
        let Some(r) = self.content.poll(crate::replays::now_secs()) else { return };
        let by_hand = self.content.by_hand;
        match r {
            Ok(Found::Downloaded(m)) => self.toast(format!("New cards, puzzles and decks (version {}) downloaded: they're used the next time you open the app.{}", m.version, if m.notes.is_empty() { String::new() } else { format!(" {}", m.notes) }), OK, now),
            Ok(Found::NeedsApp(m)) => self.toast(format!("Content version {} needs a newer app ({} or later). Update the app to get it.", m.version, m.min_app), WARN, now),
            Ok(Found::UpToDate(_)) if by_hand => self.toast("Up to date.".into(), OK, now),
            Err(e) if by_hand => self.toast(format!("Couldn't check for updates: {e}"), OPP, now),
            _ => {}
        }
    }

    pub(super) fn on_upd_btn(&mut self, b: Btn, now: f64) {
        match b {
            Btn::Upd(0) => self.upd = false,
            Btn::Upd(1) => {
                if !self.content.start(true) && content::url(&self.content.saved).is_none() {
                    self.toast("There's no update address yet: paste one first.".into(), WARN, now);
                }
            }
            Btn::Upd(2) => match crate::platform::paste().map(|s| s.trim().to_string()) {
                Some(u) if u.starts_with("https://") || u.starts_with("http://") => {
                    self.set_content_url(Some(u), now);
                }
                Some(_) => self.toast("That isn't a web address (it should start with https://).".into(), WARN, now),
                None => self.toast(
                    if crate::platform::PHONE {
                        "The clipboard is empty.".into()
                    } else {
                        "Press Ctrl+V (⌘V on a Mac) to paste the address.".into()
                    },
                    DIM,
                    now,
                ),
            },
            Btn::Upd(3) => self.set_content_url(None, now),
            Btn::Upd(4) => {
                content::remove();
                self.content.pending = None;
                self.content.removed = true;
                self.toast("The content that came with the app is used from the next start.".into(), OK, now);
            }
            _ => {}
        }
    }
    pub(super) fn set_content_url(&mut self, u: Option<String>, now: f64) {
        self.content.saved.url = u;
        content::save(&self.content.saved);
        self.toast(
            match content::url(&self.content.saved) {
                Some(x) => format!("Updates come from {x}"),
                None => "No update address.".into(),
            },
            OK,
            now,
        );
    }
    /// Keyboard paste on desktop: an address pasted while the panel is open becomes the address.
    pub(super) fn updates_input(&mut self, ctx: &egui::Context, now: f64) {
        let pasted = ctx.input(|i| {
            i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.trim().to_string()) } else { None })
        });
        if let Some(u) = pasted {
            if u.starts_with("http") {
                self.set_content_url(Some(u), now);
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.upd = false;
        }
    }

    /// The panel.
    pub(super) fn draw_updates(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let now = crate::replays::now_secs();
        p.rect_filled(full.expand(80.0), 0.0, alpha(BG0, 0.82));
        fr.hits.push((full.expand(80.0), Hit::Pick(0), true));
        let phone = self.form.phone();
        let w = (full.width() - 16.0).min(500.0);
        let h = (full.height() - 16.0).min(470.0);
        let r = Rect::from_center_size(full.center(), vec2(w, h));
        panel(p, r, 14.0, GOLD);
        let x0 = r.left() + 18.0;
        let x1 = r.right() - 18.0;
        let tw = x1 - x0;
        let mut y = r.top() + 28.0;
        text_rot(p, pos2(x0, y), Align2::LEFT_CENTER, "Updates", display(21.0), GOLD2, 0.0);
        let close = Rect::from_min_size(pos2(r.right() - 52.0, r.top() + 8.0), vec2(44.0, 40.0));
        button_look(p, close, "×", ghost(), TXT, self.cur_hover == Some(Hit::Btn(Btn::Upd(0))), true, 0.0);
        fr.hits.push((close, Hit::Btn(Btn::Upd(0)), true));
        y += 34.0;
        let line = |p: &Painter, y: &mut f32, t: &str, f: egui::FontId, c: Color32| {
            let g = p.layout(t.to_string(), f, c, tw);
            let hh = g.size().y;
            p.galley(pos2(x0, *y - 8.0), g, c);
            *y += hh + 6.0;
        };
        // ---- cards, puzzles and decks
        label(p, pos2(x0, y), Align2::LEFT_CENTER, "Cards, puzzles and decks", 10.5, GOLD);
        y += 18.0;
        let c = &self.content;
        let use_line = match &c.in_use {
            Some(m) => format!(
                "In use: version {}{}",
                m.version,
                if m.published.is_empty() { String::new() } else { format!(", published {}", m.published) }
            ),
            None => "In use: the content that came with the app".into(),
        };
        line(p, &mut y, &use_line, bold(14.0), TXT);
        if let Some(m) = c.in_use.as_ref().filter(|m| !m.notes.is_empty()) {
            line(p, &mut y, &m.notes, body(12.5), DIM);
        }
        if let Some(m) = &c.pending {
            line(
                p,
                &mut y,
                &format!("Version {} is downloaded: it's used the next time you open the app.", m.version),
                body(13.0),
                OK,
            );
        }
        if c.removed {
            line(p, &mut y, "Going back to the content that came with the app at the next start.", body(13.0), WARN);
        }
        let status = if c.running() {
            "Checking…".to_string()
        } else {
            format!(
                "Last checked {}{}",
                ago(c.saved.last_check, now),
                if c.saved.last_result.is_empty() { String::new() } else { format!(": {}", c.saved.last_result) }
            )
        };
        line(p, &mut y, &status, body(12.5), DIM);
        y += 4.0;
        let bh = 42.0;
        let has_set = c.in_use.is_some() || c.pending.is_some();
        let bw = if has_set { (tw - 8.0) / 2.0 } else { tw };
        let b1 = Rect::from_min_size(pos2(x0, y), vec2(bw, bh));
        button_look(
            p,
            b1,
            if c.running() { "Checking…" } else { "Check Now" },
            accent(),
            ON_ACCENT,
            self.cur_hover == Some(Hit::Btn(Btn::Upd(1))),
            !c.running(),
            0.0,
        );
        if !c.running() {
            fr.hits.push((b1, Hit::Btn(Btn::Upd(1)), true));
        }
        if has_set {
            let b2 = Rect::from_min_size(pos2(x0 + bw + 8.0, y), vec2(bw, bh));
            button_look(p, b2, "Use Built-in", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::Upd(4))), true, 0.0);
            fr.hits.push((b2, Hit::Btn(Btn::Upd(4)), true));
            fr.tip(b2, "Go back to the cards, puzzles and decks that came with the app (from the next start).");
        }
        y += bh + 16.0;
        // where they come from
        label(p, pos2(x0, y), Align2::LEFT_CENTER, "Updates come from", 10.5, GOLD);
        y += 18.0;
        let u = content::url(&c.saved);
        let src = match (&u, c.saved.url.is_some()) {
            (Some(u), true) => u.clone(),
            (Some(u), false) => format!("{u} (built in)"),
            (None, _) => "Nowhere yet: paste the address of your manifest.json".into(),
        };
        text_rot(
            p,
            pos2(x0, y),
            Align2::LEFT_CENTER,
            &clip_text(p, &src, body(12.0), tw),
            body(12.0),
            if u.is_some() { TXT } else { WARN },
            0.0,
        );
        y += 18.0;
        let custom = c.saved.url.is_some() && content::BUILT_URL.is_some();
        let pw = if custom { (tw - 8.0) / 2.0 } else { tw };
        let pb = Rect::from_min_size(pos2(x0, y), vec2(pw, 38.0));
        button_look(p, pb, "Paste Address", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::Upd(2))), true, 0.0);
        fr.hits.push((pb, Hit::Btn(Btn::Upd(2)), true));
        if !phone {
            fr.tip(pb, "Copy the address, then click here or press Ctrl+V (⌘V).");
        }
        if custom {
            let db = Rect::from_min_size(pos2(x0 + pw + 8.0, y), vec2(pw, 38.0));
            button_look(
                p,
                db,
                "Built-in Address",
                option(),
                TXT,
                self.cur_hover == Some(Hit::Btn(Btn::Upd(3))),
                true,
                0.0,
            );
            fr.hits.push((db, Hit::Btn(Btn::Upd(3)), true));
        }
        y += 38.0 + 18.0;
        // ---- the app itself
        p.line_segment([pos2(x0, y - 6.0), pos2(x1, y - 6.0)], Stroke::new(1.0, alpha(GOLD_DK, 0.8)));
        label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "The app", 10.5, GOLD);
        y += 28.0;
        line(
            p,
            &mut y,
            &format!(
                "Version {}{}",
                content::APP_VERSION,
                option_env!("RB_BUILD").map(|b| format!(" (build {b})")).unwrap_or_default()
            ),
            bold(14.0),
            TXT,
        );
        let how = if crate::platform::PHONE {
            "Rules, card scripts, the AI and the screens come with a new version of the app. With SideStore, open SideStore and tap Update when it offers one: your decks, games and settings stay."
        } else {
            "Rules, card scripts, the AI and the screens come with a new build of the app: rebuild from the project folder (cargo run --release)."
        };
        if y < r.bottom() - 30.0 {
            line(p, &mut y, how, body(12.5), DIM);
        }
    }
}
