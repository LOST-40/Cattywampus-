//! draw/processes.rs — Process monitor tab rendering (inlined from process_view component).
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use super::styled_block;
use crate::core::process_monitor::SortBy;
use crate::tui::app::App;
use crate::utils::helpers::{bar_str, format_bytes};

impl App {
    pub fn draw_processes(&mut self, f: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(0)])
            .split(area);

        let sort_label = match self.processes.proc_sort {
            SortBy::Cpu => "CPU ▼",
            SortBy::Memory => "MEM ▼",
            SortBy::Pid => "PID ▼",
            SortBy::Name => "NAME ▼",
        };

        f.render_widget(
            Paragraph::new(format!(
                "  {} processes   Sort: {}   │  \
                c:cpu  m:mem  p:pid  n:name  │  K:kill  \
                (j/k navigate  g/G top/bottom)",
                self.processes.processes.len(),
                sort_label,
            ))
            .style(Style::default().fg(Color::DarkGray))
            .block(Block::default().borders(Borders::ALL)),
            chunks[0],
        );

        let _total_mem = self.health.stats.as_ref().map(|s| s.memory_total).unwrap_or(1);
        let rows: Vec<Row> = self
            .processes
            .processes
            .iter()
            .map(|proc| {
                let cpu_c = if proc.cpu_pct > 80.0 {
                    Color::Red
                } else if proc.cpu_pct > 40.0 {
                    Color::Yellow
                } else {
                    Color::Green
                };
                let mem_c = if proc.mem_pct > 20.0 {
                    Color::Red
                } else if proc.mem_pct > 10.0 {
                    Color::Yellow
                } else {
                    Color::White
                };
                Row::new(vec![
                    Cell::from(proc.pid.to_string()).style(Style::default().fg(Color::DarkGray)),
                    Cell::from(proc.name.chars().take(20).collect::<String>()).style(
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Cell::from(proc.status.clone()).style(Style::default().fg(Color::Cyan)),
                    Cell::from(format!("{:5.1}%", proc.cpu_pct)).style(Style::default().fg(cpu_c)),
                    Cell::from(bar_str(proc.cpu_pct, 8)).style(Style::default().fg(cpu_c)),
                    Cell::from(format_bytes(proc.mem_bytes)).style(Style::default().fg(mem_c)),
                    Cell::from(format!("{:4.1}%", proc.mem_pct)).style(Style::default().fg(mem_c)),
                    Cell::from(bar_str(proc.mem_pct.min(100.0), 8))
                        .style(Style::default().fg(mem_c)),
                    Cell::from(proc.cmd.chars().take(50).collect::<String>())
                        .style(Style::default().fg(Color::DarkGray)),
                ])
            })
            .collect();

        f.render_stateful_widget(
            Table::new(
                rows,
                [
                    Constraint::Length(7),  // PID
                    Constraint::Length(20), // Name
                    Constraint::Length(3),  // Status
                    Constraint::Length(7),  // CPU%
                    Constraint::Length(10), // CPU bar
                    Constraint::Length(10), // MEM
                    Constraint::Length(6),  // MEM%
                    Constraint::Length(10), // MEM bar
                    Constraint::Min(30),    // CMD
                ],
            )
            .header(
                Row::new(vec![
                    "PID", "Name", "St", "CPU%", "", "Memory", "MEM%", "", "Command",
                ])
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(styled_block("Processes"))
            .row_highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ "),
            chunks[1],
            &mut self.processes.proc_table_state,
        );
    }
}