//! Jupiter's look: night-violet surfaces, soft corners, amber accents.
use egui::*;
pub const BG: Color32 = Color32::from_rgb(12, 10, 16);
pub const PANEL: Color32 = Color32::from_rgb(22, 18, 28);
pub const RAISED: Color32 = Color32::from_rgb(38, 32, 47);
pub const HOVER: Color32 = Color32::from_rgb(56, 46, 66);
pub const LINE: Color32 = Color32::from_rgb(64, 54, 74);
pub const TEXT: Color32 = Color32::from_rgb(248, 243, 238);
pub const DIM: Color32 = Color32::from_rgb(190, 178, 192);
pub const HOT: Color32 = Color32::from_rgb(255, 184, 92);
pub const AXIS: [Color32; 3] = [Color32::from_rgb(238, 72, 84), Color32::from_rgb(118, 200, 66), Color32::from_rgb(64, 138, 255)];

pub const GREEN: Color32 = Color32::from_rgb(92, 220, 122);
pub const YELLOW: Color32 = Color32::from_rgb(255, 200, 61);
pub const RED: Color32 = Color32::from_rgb(232, 124, 48);
/// Behind whatever is picked.
pub const PICK: Color32 = Color32::from_rgb(122, 62, 26);
/// The main action of a window.
pub const MAIN: Color32 = Color32::from_rgb(190, 86, 24);

pub fn glyph(p: &Painter, c: Pos2, g: &str, size: f32, col: Color32) { p.text(c, Align2::CENTER_CENTER, g, font(size), col); }

pub fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("bold".into())) }
/// Wide face for the name and titles.
pub fn wide(s: f32) -> FontId { FontId::new(s, FontFamily::Name("wide".into())) }
pub fn mono(s: f32) -> FontId { FontId::monospace(s) }
pub fn font(s: f32) -> FontId { FontId::new(s, FontFamily::Proportional) }

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::default();
    // Oxanium sits high in its line; bring it level with the icons.
    let drop = FontTweak { y_offset_factor: 0.075, ..Default::default() };
    f.font_data.insert("ui".into(), FontData::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/ui.ttf"))).tweak(drop).into());
    f.font_data.insert("uib".into(), FontData::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/uib.ttf"))).tweak(drop).into());
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    f.font_data.insert("fill".into(), egui_phosphor::Variant::Fill.font_data().into());
    f.families.insert(FontFamily::Name("fill".into()), vec!["fill".into()]);
    let rest = f.families[&FontFamily::Proportional].clone();
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
    let mut b = vec!["uib".to_string()];
    b.extend(rest);
    f.families.insert(FontFamily::Name("bold".into()), b);
    let mono_face: &'static [u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");
    f.font_data.insert("mono".into(), FontData::from_static(mono_face).into());
    f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into());
    let wide_face: &'static [u8] = include_bytes!("../assets/fonts/Michroma-Regular.ttf");
    f.font_data.insert("wide".into(), FontData::from_static(wide_face).into());
    let mut w = vec!["wide".to_string()];
    w.extend(f.families[&FontFamily::Proportional].clone());
    f.families.insert(FontFamily::Name("wide".into()), w);
    ctx.set_fonts(f);
    let mut s = (*ctx.style()).clone();
    s.text_styles = [(TextStyle::Body, font(14.0)), (TextStyle::Button, font(14.0)), (TextStyle::Small, font(12.0)), (TextStyle::Heading, bold(18.0)), (TextStyle::Monospace, mono(12.0))].into();
    s.drag_value_text_style = TextStyle::Monospace;
    s.animation_time = 0.14;
    s.spacing.item_spacing = vec2(6.0, 6.0);
    s.spacing.button_padding = vec2(9.0, 5.0);
    s.spacing.interact_size = vec2(34.0, 26.0);
    s.spacing.slider_rail_height = 3.0;
    s.spacing.menu_margin = Margin::same(6);
    s.spacing.scroll = style::ScrollStyle::thin();
    s.interaction.tooltip_delay = 0.35;
    s.interaction.selectable_labels = false;
    let v = &mut s.visuals;
    *v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = v.window_shadow;
    v.extreme_bg_color = BG;
    v.faint_bg_color = Color32::from_rgb(17, 14, 22);
    v.override_text_color = None;
    v.selection.bg_fill = PICK;
    v.selection.stroke = Stroke::new(1.5, HOT);
    v.slider_trailing_fill = true;
    v.striped = false;
    v.handle_shape = style::HandleShape::Circle;
    v.window_highlight_topmost = false;
    let r = CornerRadius::same(7);
    for (w, bg, fg) in [(&mut v.widgets.inactive, RAISED, TEXT), (&mut v.widgets.hovered, HOVER, Color32::WHITE), (&mut v.widgets.active, PICK, Color32::WHITE), (&mut v.widgets.open, HOVER, Color32::WHITE), (&mut v.widgets.noninteractive, PANEL, TEXT)] {
        w.bg_fill = bg; w.weak_bg_fill = bg; w.corner_radius = r; w.expansion = 0.0;
        w.bg_stroke = Stroke::new(1.0, LINE);
        w.fg_stroke = Stroke::new(1.0, fg);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, PICK);
    v.widgets.active.bg_stroke = Stroke::new(1.0, RED);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    ctx.set_style(s);
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 { a.lerp_to_gamma(b, t.clamp(0.0, 1.0)) }
pub fn fade(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a.clamp(0.0, 1.0)) }
pub fn ease(t: f32) -> f32 { let t = 1.0 - t.clamp(0.0, 1.0); 1.0 - t * t * t }

/// Seconds since this id was last not on screen. Drives entrance animations.
pub fn since(ctx: &Context, id: Id) -> f32 {
    let (now, n) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let t = ctx.data_mut(|d| { let (t, last) = d.get_temp::<(f64, u64)>(id).unwrap_or((now, n)); let t = if n > last + 2 { now } else { t }; d.insert_temp(id, (t, n)); t });
    let age = (now - t) as f32;
    if age < 0.6 { ctx.request_repaint(); }
    age
}
/// The house shape: a softly rounded box.
pub fn cut(r: Rect, c: f32, fill: Color32, st: Stroke) -> Shape { Shape::Rect(epaint::RectShape::new(r, c.min(12.0), fill, st, StrokeKind::Middle)) }
/// Floating panel in the house shape.
pub fn card<R>(ui: &mut Ui, m: impl Into<Margin>, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let i = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(m).show(ui, f);
    ui.painter().set(i, cut(r.response.rect.shrink(0.5), 11.0, Color32::from_rgba_unmultiplied(20, 16, 26, 240), Stroke::new(1.0, LINE)));
    r
}
/// Square icon button. `on` puts a plate behind it.
pub fn icon(ui: &mut Ui, g: &str, on: bool, size: f32, tip: &str) -> Response { tool(ui, g, "", on, vec2(size, size), tip) }
/// Icon with an optional name under it.
pub fn tool(ui: &mut Ui, g: &str, name: &str, on: bool, size: Vec2, tip: &str) -> Response {
    let (r, p) = ui.allocate_exact_size(size, Sense::click());
    let en = ui.is_enabled();
    let lit = on || (en && p.hovered());
    let down = p.is_pointer_button_down_on();
    block(ui.painter(),r.shrink(1.),if on || down {PICK} else if lit {HOVER} else {PANEL},down || on);
    let col = if !en { fade(DIM, 0.4) } else if lit { Color32::WHITE } else { DIM };
    let c = if name.is_empty() { r.center() } else { r.center() - vec2(0.0, 7.0) };
    glyph(ui.painter(), c, g, if name.is_empty() { (size.min_elem() * 0.56).min(20.0) } else { 19.0 }, col);
    if !name.is_empty() { ui.painter().text(r.center() + vec2(0.0, 13.0), Align2::CENTER_CENTER, name, font(11.0), col); }
    let say = if tip.is_empty() { name } else { tip };
    p.widget_info(|| WidgetInfo::selected(WidgetType::Button, en, on, say));
    if tip.is_empty() || tip == name { p } else { p.on_hover_text(tip) }
}
/// Pick one of a few, sized to its words.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, id: &str, cur: T, items: &[(T, String, &str)], h: f32) -> Option<T> {
    let f = font(13.5);
    let ws = items.iter().map(|i| ui.painter().layout_no_wrap(i.1.clone(), f.clone(), TEXT).size().x + if ui.ctx().screen_rect().width() < 430.0 { 14.0 } else { 22.0 }).collect();
    switch(ui, id, cur, &items.iter().map(|i| (i.0, i.1.as_str(), i.2)).collect::<Vec<_>>(), ws, h)
}
/// Equal tabs across the full width.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, id: &str, cur: T, items: &[(T, &str)]) -> Option<T> {
    let w = ui.available_width() / items.len() as f32;
    switch(ui, id, cur, &items.iter().map(|i| (i.0, i.1, "")).collect::<Vec<_>>(), vec![w; items.len()], 34.0)
}
/// Words in a row; the current one sits on a plain plate.
fn switch<T: PartialEq + Copy>(ui: &mut Ui, id: &str, cur: T, items: &[(T, &str, &str)], ws: Vec<f32>, h: f32) -> Option<T> {
    let (r, _) = ui.allocate_exact_size(vec2(ws.iter().sum::<f32>(), h), Sense::hover());
    let mut x = r.left();
    let mut out = None;
    for (i, (it, w)) in items.iter().zip(ws).enumerate() {
        let c = Rect::from_min_size(pos2(x, r.top()), vec2(w, h));
        x += w;
        let on = it.0 == cur;
        let p = ui.interact(c, ui.id().with((id, i)), Sense::click());
        block(ui.painter(),c.shrink2(vec2(1.,2.)),if on {PICK} else if p.hovered(){HOVER}else{RAISED},on || p.is_pointer_button_down_on());
        ui.painter().with_clip_rect(c).text(c.center(), Align2::CENTER_CENTER, it.1, font(if w < 85.0 { 10.0 } else { 13.5 }), if on || p.hovered() { Color32::WHITE } else { DIM });
        p.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, it.1));
        if p.clicked() { out = Some(it.0); }
        if !it.2.is_empty() { p.on_hover_text(it.2); }
    }
    out
}
fn push(ui: &mut Ui, s: &str, main: bool) -> Response {
    let en = ui.is_enabled();
    let g = ui.painter().layout_no_wrap(s.to_string(), if main { bold(14.0) } else { font(13.5) }, Color32::PLACEHOLDER);
    let (r, p) = ui.allocate_exact_size(vec2(g.size().x + if main { 28.0 } else { 20.0 }, if main { 30.0 } else { 26.0 }), Sense::click());
    let live = en && (p.hovered() || p.has_focus());
    let fill = if p.is_pointer_button_down_on() { PICK } else if main { if live { RED } else { MAIN } } else if live { HOVER } else { RAISED };
    block(ui.painter(), r, fill, p.is_pointer_button_down_on());
    ui.painter().galley(r.center() - g.size() * 0.5 + vec2(0., if p.is_pointer_button_down_on(){1.}else{-1.}), g, fade(if live || main { Color32::WHITE } else { TEXT }, if en { 1.0 } else { 0.4 }));
    p.widget_info(|| WidgetInfo::labeled(WidgetType::Button, en, s));
    p
}
pub fn primary(ui: &mut Ui, s: &str) -> Response { push(ui, s, true) }
pub fn btn(ui: &mut Ui, s: impl AsRef<str>) -> Response { push(ui, s.as_ref(), false) }
/// Highlight for a list row.
pub fn hilite(p: &Painter, r: Rect, k: f32) { if k > 0.0 { p.rect_filled(r, 7.0, fade(PICK, k)); } }

/// A soft key: one flat fill, a light edge on top, amber when it is on.
pub fn block(p: &Painter, r: Rect, fill: Color32, down: bool) {
    if r.width()<5. || r.height()<5. { return; }
    let k=(r.height()*0.28).clamp(3.,9.);
    p.rect_filled(r,k,fill);
    if fill==PANEL { return; }
    let edge=if down {fade(HOT,0.85)} else {Color32::from_white_alpha(20)};
    p.rect_stroke(r,k,Stroke::new(1.,edge),StrokeKind::Inside);
}
pub fn glass(p:&Painter,r:Rect){
    p.rect_stroke(r,(r.height()*0.28).clamp(3.,9.),Stroke::new(1.5,HOT),StrokeKind::Inside);
}
/// Fills `r` with a picture, cropped rather than stretched, holding on to its right side.
pub fn cover(p:&Painter,tex:TextureId,size:Vec2,r:Rect){
    if r.width()<1. || r.height()<1. {return;}
    let k=(r.width()/size.x).max(r.height()/size.y);
    let (u,v)=(r.width()/(size.x*k),r.height()/(size.y*k));
    p.image(tex,r,Rect::from_min_max(pos2(1.-u,1.-v),pos2(1.,1.)),Color32::WHITE);
}
