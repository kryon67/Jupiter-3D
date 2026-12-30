//! MCP connection health for the lobby and editor.
use crate::{link::State, theme::{GREEN, RED, YELLOW, bold}};
use egui::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Level { #[default] Offline, Slow, Smooth }

#[derive(Default)]
pub struct Monitor {
    level: Level,
    detail: String,
    last: Option<Level>,
    notice: Option<(&'static str, f64)>,
}

impl Monitor {
    pub fn update(&mut self, enabled:bool, state:Option<State>, busy:bool, now:f64) {
        use Level::*;
        if !enabled {
            *self = Self::default();
            return;
        }
        self.detail.clear();
        self.level = match state {
            Some(State::Failed(reason)) => { self.detail = reason; Offline }
            Some(State::On | State::Slow) if busy => {
                self.detail.push_str("High traffic. Requests may take longer.");
                Slow
            }
            Some(State::Slow) => {
                self.detail.push_str("The server is taking longer to respond.");
                Slow
            }
            Some(State::On) => Smooth,
            _ => {
                self.level = Offline;
                self.detail.push_str("Connecting…");
                self.notice = None;
                return;
            }
        };
        if self.last == Some(self.level) { return; }
        let message = match self.level {
            Smooth if self.last.is_some() => "MCP is running smoothly again",
            Smooth => "MCP connected",
            Slow if busy => "MCP is slow · High traffic",
            Slow => "MCP is slow · Delayed response",
            Offline => "MCP disconnected · Retrying",
        };
        self.last = Some(self.level);
        self.notice = Some((message, now + 4.0));
    }

    fn label(&self) -> (Color32, &'static str) {
        match self.level {
            Level::Smooth => (GREEN, "MCP · Smooth"),
            Level::Slow => (YELLOW, "MCP · Slow"),
            Level::Offline => (RED, "MCP · Not connected"),
        }
    }

    pub fn row(&self, ui:&mut Ui) {
        let (color, text) = self.label();
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(14.,14.),Sense::hover());
            ui.painter().circle_filled(rect.center(),5.,color);
            ui.label(RichText::new(text).font(bold(14.)).color(color));
        });
        if !self.detail.is_empty() { ui.add(Label::new(self.detail.as_str()).wrap()); }
    }

    pub fn banner(&self, ctx:&Context, now:f64) {
        let Some((msg,end)) = self.notice else {return};
        if now >= end { return; }
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("MCP status change")));
        let screen = ctx.screen_rect();
        let size = (screen.width()/25.).clamp(10.,13.);
        let galley = p.layout(msg.to_owned(),bold(size),self.label().0,(screen.width()-42.).max(90.));
        let rect = Rect::from_center_size(screen.center_top()+vec2(0.,32.),galley.size()+vec2(24.,16.));
        p.rect_filled(rect,8.,Color32::from_black_alpha(245));
        p.galley(rect.min+vec2(12.,8.),galley,Color32::WHITE);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((end-now).min(4.)));
    }
}

#[test]
fn studio_mcp_status_transitions() {
    let mut m=Monitor::default();
    m.update(true,Some(State::On),false,0.);
    assert_eq!(m.label().0,GREEN);
    m.update(true,Some(State::On),true,1.);
    assert_eq!(m.label().0,YELLOW);
    let first=m.notice;
    m.update(true,Some(State::Slow),false,9.);
    assert_eq!(m.notice,first);
    m.update(true,Some(State::Failed("offline".into())),true,10.);
    assert_eq!(m.label().0,RED);
    let failure=m.notice;
    m.update(true,Some(State::Failed("retry".into())),false,16.);
    assert_eq!(m.notice,failure);
    m.update(true,Some(State::On),false,20.);
    assert!(m.notice.unwrap().0.contains("again"));
    m.update(false,None,false,21.);
    assert!(m.notice.is_none() && m.label().0==RED);
}
