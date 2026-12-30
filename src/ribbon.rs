//! The bars across the top of the editor: menus, tabs, then a ribbon of big tools.
use super::*;

enum Item { Cmd(C, &'static str), Sep }
use Item::{Cmd, Sep};

const TABS: [&str; 5] = ["Build", "Animate", "Materials", "Import", "Organize"];

impl App {
    pub(crate) fn ribbon(&mut self, ctx: &Context, act: &mut Option<C>) {
        let flat = |x: i8| egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(x, 0));
        let short = ctx.screen_rect().height() < 480.0;
        let width = ctx.screen_rect().width();
        let compact = width < 900.0 || is_phone(ctx);
        let id = Id::new("ribbon tab");
        let saved = ctx.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
        let tab = if self.ed.anim {1} else if saved==1 {0} else {saved.min(4)};

        TopBottomPanel::top("menus").exact_height(if short { 34.0 } else { 38.0 }).frame(flat(8)).show_separator_line(false).show(ctx, |ui| ui.horizontal_centered(|ui| {
            let (r, s) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            screens::logo(ui.painter(), self.logo.id(), r.expand(2.0), 1.0, 0.0, Color32::WHITE);
            if s.on_hover_text("Main menu").clicked() { *act = Some(C::Menu); }
            if compact {
                ui.spacing_mut().item_spacing.x=3.;
                ui.spacing_mut().button_padding=vec2(5.,5.);
                ui.spacing_mut().interact_size=vec2(30.,30.);
                if width>=540. {
                    let name=self.ed.path.as_ref().and_then(|p|p.file_stem()).map(|f|f.to_string_lossy().to_string()).unwrap_or_else(||"Untitled".to_owned());
                    let title=if self.ed.dirty {format!("* {name}")}else{name};
                    if ui.add_sized([((width-424.)*0.68).clamp(66.,182.),30.], Button::new(RichText::new(title).font(font(12.))).truncate()).on_hover_text("Save project").clicked(){*act=Some(C::Save);}
                }
                if width>=315. {
                    for (g, c, t) in [(ph::ARROW_U_UP_LEFT, C::Undo, "Undo"), (ph::ARROW_U_UP_RIGHT, C::Redo, "Redo")] { if icon(ui, g, false, 30.0, t).clicked() { *act = Some(c); } }
                }
                for (label,sheet) in [("Parts",Sheet::Explorer),("Edit",Sheet::Props)] {
                    let on=self.sheet==Some(sheet);
                    let (r,response)=ui.allocate_exact_size(vec2(if label=="Parts" {51.}else{44.},31.),Sense::click());
                    block(ui.painter(),r,if on {PICK}else if response.hovered(){HOVER}else{RAISED},on||response.is_pointer_button_down_on());
                    ui.painter().text(r.center(),Align2::CENTER_CENTER,label,font(12.),TEXT);
                    response.widget_info(||WidgetInfo::selected(WidgetType::Button,true,on,label));
                    if response.clicked(){
                        if use_docks(is_phone(ctx),is_side(ctx),width) {
                            self.side=true;
                            if sheet==Sheet::Explorer {self.panels.explorer_hidden=false;}else{self.panels.props_hidden=false;}
                        }else{self.sheet=if on {None}else{Some(sheet)};}
                    }
                }
                ui.menu_button("More",|ui|{
                    ui.spacing_mut().interact_size=vec2(120.,if short {26.}else{34.});
                    if ui.button("Fullscreen").clicked(){self.fullscreen=true;self.sheet=None;ui.close_menu();}
                    if ui.button("Find command").clicked(){*act=Some(C::Search);ui.close_menu();}
                                for m in ["File", "Edit", "Add", "View"] { ui.menu_button(m, |ui| self.menu_items(ui, m, act)); }
            { ui.menu_button("Window", |ui| {
                if ui.button("Explorer and Properties").clicked() { *act = Some(C::Panel); ui.close_menu(); }
                if ui.button("UV editor").clicked() { *act = Some(C::UvWin); ui.close_menu(); }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard shortcuts").clicked() { *act = Some(C::Keys); ui.close_menu(); }
                if ui.button("Terms and copyright").clicked() { about::open(ui.ctx()); ui.close_menu(); }
            });
            }

            ui.menu_button("Engines",|ui|{
                for (flag,label) in [(false,"Mesh Code 4.0"),(true,"Voxel Engine 2.5")] {
                    if ui.selectable_value(&mut self.set.voxel,flag,label).clicked(){self.set.save();ui.close_menu();}
                }
                ui.label("Applies to future AI edits");
            });

                });
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    if ui.available_width()>=92. {
                        if primary(ui,"Export").clicked(){*act=Some(C::Export);}
                    }else if icon(ui,ph::DOWNLOAD_SIMPLE,false,30.,"Export").clicked(){*act=Some(C::Export);}
                    if ui.available_width()>42. && icon(ui,ph::CORNERS_OUT,false,31.,"Fullscreen").clicked(){self.fullscreen=true;self.sheet=None;}
                });
                return;
            }
            { let w = &mut ui.visuals_mut().widgets; for w in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] { w.bg_stroke = Stroke::NONE; } w.inactive.weak_bg_fill = Color32::TRANSPARENT; }
            for m in ["File", "Edit", "Add", "View"] { ui.menu_button(m, |ui| self.menu_items(ui, m, act)); }
            if width >= 580.0 { ui.menu_button("Window", |ui| {
                if ui.button("Explorer and Properties").clicked() { *act = Some(C::Panel); ui.close_menu(); }
                if ui.button("UV editor").clicked() { *act = Some(C::UvWin); ui.close_menu(); }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard shortcuts").clicked() { *act = Some(C::Keys); ui.close_menu(); }
                if ui.button("Terms and copyright").clicked() { about::open(ui.ctx()); ui.close_menu(); }
            });
            }
            ui.menu_button("Engines",|ui|{
                for (flag,label) in [(false,"Mesh Code 4.0"),(true,"Voxel Engine 2.5")] {
                    if ui.selectable_value(&mut self.set.voxel,flag,label).clicked(){self.set.save();ui.close_menu();}
                }
                ui.label("Applies to future AI edits");
            });
            if width<580. {ui.spacing_mut().item_spacing.x=2.;}
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x=4.;
                if icon(ui,ph::CORNERS_OUT,self.fullscreen,32.,"Fullscreen (F11)").clicked() {
                    self.fullscreen=true; self.sheet=None;
                }
                for (c,title) in [(C::Save,"Save project"),(C::Search,"Find command"),(C::Panel,"Toggle side panels")] {
                    if ui.available_width()>38. && icon(ui,cmd_icon(c),c==C::Panel && self.side,32.,title).clicked(){*act=Some(c);}
                }
                if !compact {
                    ui.separator();
                    if ui.available_width()>405. {
                        let count=self.ed.scene.objects.len();
                        let selected=self.ed.sel.len();
                        ui.label(RichText::new(format!("{selected} / {count} selected")).font(font(12.)).color(DIM));
                        ui.separator();
                    }
                    if ui.available_width()>285. {
                        if let Some(o)=self.ed.active(){
                            let title:String=o.name.chars().take(16).collect();
                            if ui.button(RichText::new(title).font(bold(12.)).color(RED)).on_hover_text("Frame active object").clicked(){*act=Some(C::FrameSel);}
                        }
                    }
                }
                let name = self.ed.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or("Untitled".into());
                if ui.available_width()>60. {
                    let title=if self.ed.dirty {format!("* {name}")} else {name};
                    ui.add(Label::new(RichText::new(title).font(font(13.)).color(if self.ed.dirty {RED}else{TEXT})).truncate());
                }
            });
        }));

        TopBottomPanel::top("tabs row").exact_height(if short { 32.0 } else { 38.0 }).frame(flat(8)).show_separator_line(false).show(ctx, |ui| ui.horizontal_centered(|ui| {
            if !compact { for (g, c, t) in [(ph::ARROW_U_UP_LEFT, C::Undo, "Undo"), (ph::ARROW_U_UP_RIGHT, C::Redo, "Redo")] { if icon(ui, g, false, 30.0, t).clicked() { *act = Some(c); } } }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(if self.view.orbit_mode { "Orbit" } else { "Look" }, |ui| {
                    ui.label("Camera");
                    if ui.selectable_value(&mut self.view.orbit_mode, false, "Look around").clicked() { ui.close_menu(); }
                    if ui.selectable_value(&mut self.view.orbit_mode, true, "Orbit selection").clicked() {
                        if !self.ed.sel.is_empty() { self.ed.frame_sel(); }
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label("Travel speed");
                    for (index,name) in [(-2,"0.25x"),(-1,"0.5x"),(0,"1x"),(1,"2x"),(2,"4x"),(3,"8x")] {
                        if ui.selectable_value(&mut self.view.speed_step,index,name).clicked() { ui.close_menu(); }
                    }
                });
                for (g, c, t) in [(ph::PLUGS_CONNECTED, C::Link, "Connect an AI")] { if icon(ui, g, false, 30.0, t).clicked() { *act = Some(c); } }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ScrollArea::horizontal().id_salt("tabs scroll").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (i, n) in TABS.iter().enumerate() {
                            let (r, s) = ui.allocate_exact_size(vec2(if compact {82.}else{98.}, if short { 30.0 } else { 34.0 }), Sense::click());
                            let on = i == tab;
                            block(ui.painter(),r.shrink(1.),if on {PICK} else if s.hovered(){HOVER}else{PANEL}, on || s.is_pointer_button_down_on()); if on { ui.painter().hline(r.x_range(), r.bottom() - 1.0, Stroke::new(3.0, RED)); }
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, n, font(13.5), if on || s.hovered() { Color32::WHITE } else { DIM });
                            s.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *n));
                            if s.clicked() { self.pick_tab(i); ctx.data_mut(|d| d.insert_temp(id, i)); }
                            if i == 2 && primary(ui,"Download").clicked() { *act = Some(C::Export); }
                        }
                    }));
                });
            });
        }));

        let items: Vec<Item> = match tab {
            1 => vec![Cmd(C::AddKey,"Key"),Cmd(C::Attach,"Attach"),Cmd(C::Detach,"Detach"),Cmd(C::Record,"Record"),Sep,Cmd(C::Sfx,"Audio"),Cmd(C::FrameSel,"Focus")],
            2 => vec![Cmd(C::ShadeM,"Material"),Cmd(C::Panel,"Properties"),Cmd(C::UvWin,"UV layout"),Cmd(C::Checker,"Checker"),Cmd(C::Tab,"Edit"),Sep,Cmd(C::UvSmart,"Unwrap"),Cmd(C::UvBox,"Box UV"),Cmd(C::UvCyl,"Cylinder"),Cmd(C::UvSphere,"Sphere"),Cmd(C::UvView,"Project")],
            3 => vec![Cmd(C::Import,"Model"),Cmd(C::AddRef,"Reference"),Cmd(C::Open,"Project"),Cmd(C::Sfx,"Audio"),Sep,Cmd(C::Link,"AI link"),Cmd(C::SaveAs,"Save as"),Cmd(C::Export,"Export")],
            4 => vec![Cmd(C::Panel,"Panels"),Cmd(C::All,"Select all"),Cmd(C::None,"Clear"),Cmd(C::Hide,"Hide"),Cmd(C::Unhide,"Reveal"),Sep,Cmd(C::Join,"Join"),Cmd(C::SepLoose,"Separate"),Cmd(C::Dup,"Duplicate"),Cmd(C::Delete,"Delete"),Cmd(C::FrameAll,"Frame all")],
            _ => match (match self.ed.mode {Mode::Edit=>2,Mode::Sculpt=>3,_=>0}) {
            0 => vec![Cmd(C::AddMenu,"Add"), Cmd(C::Dup,"Duplicate"), Cmd(C::Delete,"Delete"), Sep, Cmd(C::Join,"Join"), Cmd(C::SepLoose,"Separate"), Cmd(C::Apply,"Apply"), Sep, Cmd(C::Vfx,"VFX · In progress"), Cmd(C::FrameAll,"Frame all")],
            1 => vec![Cmd(C::Join, "Join"), Cmd(C::SepLoose, "Separate"), Cmd(C::Smooth, "Smooth"), Cmd(C::Flat, "Flat"), Sep, Cmd(C::Union, "Union"), Cmd(C::Sub, "Subtract"), Cmd(C::Inter, "Intersect"), Sep, Cmd(C::ApplyMods, "Apply"), Cmd(C::OriginCenter, "Center")],
            2 => vec![Cmd(C::SV, "Points"), Cmd(C::SE, "Edges"), Cmd(C::SF, "Faces"), Sep, Cmd(C::Extrude, "Extrude"), Cmd(C::Inset, "Inset"), Cmd(C::Bevel, "Bevel"), Cmd(C::Loop, "Loop cut"), Cmd(C::Knife, "Knife"), Cmd(C::Subdivide, "Divide"), Cmd(C::Bridge, "Bridge"), Cmd(C::Fill, "Fill"), Cmd(C::MergeC, "Merge"), Cmd(C::FlipN, "Flip")],
            3 => vec![Cmd(C::Remesh, "Remesh"), Cmd(C::Smooth, "Smooth"), Cmd(C::Flat, "Flat")],
            5 => vec![Cmd(C::AddKey, "Key"), Cmd(C::Attach, "Attach"), Cmd(C::Detach, "Detach"), Cmd(C::Record, "Record")],
            _ => vec![Cmd(C::Front, "Front"), Cmd(C::Right, "Right"), Cmd(C::Top, "Top"), Cmd(C::FrameSel, "Focus"), Cmd(C::FrameAll, "All"), Sep, Cmd(C::Ortho, "Ortho"), Cmd(C::Xray, "X-ray"), Cmd(C::Wire, "Wires"), Sep, Cmd(C::ObjMode, "Object"), Cmd(C::Panel, "Panels")],
        }};
        let h = if short { 34.0 } else { 40.0 };
        TopBottomPanel::top("ribbon").exact_height(h + 6.0).frame(egui::Frame::new().fill(RAISED).inner_margin(Margin::symmetric(8, 3))).show(ctx, |ui| ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x=3.;
            if tab==1 && ui.selectable_label(self.scenes_open,"Scenes").clicked(){self.scenes_open^=true;}
            if tab==1 && ui.button(if width<600. {"Save KF"}else{"Save Keyframes"}).on_hover_text("Export animation only · Roblox KeyframeSequence (.rbxm)").clicked(){self.save_keyframes(ctx);}
            let mode=match self.ed.mode {Mode::Object=>"Object Mode",Mode::Edit=>"Edit Mode",Mode::Sculpt=>"Sculpt Mode"};
            ui.menu_button(RichText::new(format!("{}  {}",ph::CARET_DOUBLE_DOWN,mode)).font(bold(13.)).color(TEXT),|ui|{
                for (title,command) in [("Object Mode",C::ObjMode),("Edit Mode",C::Tab),("Sculpt Mode",C::Sculpt)] {
                    if ui.add_sized([135.,34.],egui::Button::new(RichText::new(title).color(if mode==title {RED}else{TEXT}))).clicked(){
                        if mode!=title { *act=Some(command); }
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                if width>=850. { self.viewbar(ui,true,act); }
                else if icon(ui,ph::MAGNIFYING_GLASS_PLUS,false,32.,"Focus selection").clicked(){*act=Some(C::FrameSel);}
                if width>=1160. {ui.separator(); self.viewbar(ui,false,act);}
                else if icon(ui,ph::MAGNET,self.ed.snap,32.,"Snapping").clicked(){*act=Some(C::Snap);}
                ui.separator();
                ui.with_layout(Layout::left_to_right(Align::Center),|ui|{
            ScrollArea::horizontal().id_salt("ribbon scroll").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for item in items {
                    let (glyph_, name, on) = match item {
                        Sep => { ui.add(Separator::default().vertical().spacing(10.0)); continue; }
                        Cmd(C::Vfx, label) => { ui.add_enabled(false, Button::new(RichText::new(label).font(font(12.5))).min_size(vec2(0.,h-2.))).on_disabled_hover_text("AI only · Ask your connected AI to create effects."); continue; }
                        Cmd(c, name) => (cmds::table().iter().find(|x| x.c == c).map_or(ph::DOT_OUTLINE, |x| x.icon), name, !matches!(c, C::Panel) && self.live(c)),
                    };
                    let w=34.0+ui.painter().layout_no_wrap(name.into(),font(12.5),TEXT).size().x;
                    let (r,s)=ui.allocate_exact_size(vec2(w,h-2.),Sense::click());
                    let fill=if s.is_pointer_button_down_on(){PICK}else if on {PICK}else if s.hovered(){HOVER}else{RAISED};
                    block(ui.painter(),r.shrink(1.),fill,on || s.is_pointer_button_down_on());
                    glyph(ui.painter(),r.left_center()+vec2(14.,0.),glyph_,17.,if on {TEXT}else{RED});
                    ui.painter().text(r.left_center()+vec2(26.,0.),Align2::LEFT_CENTER,name,font(12.5),TEXT);
                    s.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                    if s.clicked() { match item { Cmd(c, _) => *act = Some(c), Sep => {} } }
                }
            }));
                });
            });
        }));
    }

    fn pick_tab(&mut self, i: usize) {
        let ed = &mut self.ed;
        if i==1 { ed.leave_vfx(); ed.enter_anim(); }
        else { ed.leave_anim(); ed.leave_vfx(); ed.set_mode(if i==2 && !ed.sel.is_empty(){Mode::Edit}else{Mode::Object}); }
    }
}

fn cmd_icon(c: C) -> &'static str { cmds::table().iter().find(|x| x.c == c).map_or(ph::DOT_OUTLINE, |x| x.icon) }
