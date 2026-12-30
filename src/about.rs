//! Terms of use and copyright.
use super::*;

/// Where the "is it open" flag lives, so the menu and the editor can both set it.
pub(crate) fn open(ctx: &Context) { ctx.data_mut(|d| d.insert_temp(Id::new("about open"), true)); }

const TEXT_BLOCKS: [(&str, &str); 7] = [
    ("Copyright", "Jupiter 3D, by kryon67. A modified version of RuForma Studio 1.0.36, changed since 2026-12-30.\nRuForma Studio © 2026 @imnotnathan99 (IMO), its original creator."),
    ("Opening music", "Song: Netrum & Halvorsen - Phoenix [NCS Release]\nMusic provided by NoCopyrightSounds\nFree Download/Stream: https://ncs.io/phoenix"),
    ("Licence", "Free software under the GNU General Public License v3.0. You may use, study, share and change it under that licence. The source of this version is at github.com/kryon67/Jupiter-3D and the original is at github.com/imnotnathan99-dev/RuForma-Studio."),
    ("Terms of use", "The app is provided as is, without any warranty, as far as the law allows. Save copies of important work. Only import and share files you have the right to use."),
    ("Your files and AI", "Projects are saved on your device. If you connect an AI, the app exchanges scene details, screenshots and videos with it through the server you set. Approve only an AI you trust."),
    ("Crash dummy", "\"Crash Dummy\" by robomax (sketchfab.com/robomax), CC BY-NC 4.0 (creativecommons.org/licenses/by-nc/4.0). Non-commercial use only."),
    ("Other credits", "Fonts and sounds keep their own licences. Minecraft is a trademark of Mojang. This app is not affiliated with Mojang."),
];

impl App {
    pub(crate) fn about_window(&mut self, ctx: &Context) {
        let id = Id::new("about open");
        if !ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) { return; }
        let mut shown = true;
        let s = ctx.screen_rect().size();
        Window::new(RichText::new("Terms and copyright").font(bold(16.0))).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).open(&mut shown).show(ctx, |ui| {
            ui.set_width((s.x - 48.0).min(440.0));
            ScrollArea::vertical().max_height((s.y - 100.0).max(120.0)).show(ui, |ui| for (head, body) in TEXT_BLOCKS {
                ui.label(RichText::new(head).font(bold(14.0)).color(Color32::WHITE));
                ui.add(Label::new(RichText::new(body).color(DIM)).wrap());
                ui.add_space(8.0);
            });
        });
        if !shown || ctx.input(|i| i.key_pressed(Key::Escape)) { ctx.data_mut(|d| d.insert_temp(id, false)); }
    }
}
