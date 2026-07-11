use ratatui::{layout::Rect, Frame};

use crate::tui::app::App;
use crate::tui::components::systemd_view;

impl App {
    pub fn draw_services(&mut self, f: &mut Frame, area: Rect) {
        let svcs = self.services.services.clone();
        let jnl = self.services.journal_lines.clone();
        let scroll = self.services.journal_scroll;
        let flt = self.services.svc_filter.clone();
        let procs = self.processes.processes.clone();
        systemd_view::render(
            f,
            area,
            &svcs,
            &mut self.services.svc_table_state,
            &jnl,
            scroll,
            &flt,
            &procs,
        );
    }
}