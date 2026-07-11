use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{BarChart, Block, Borders, Cell, Gauge, Paragraph, Row, Table, Wrap},
    Frame,
};

use super::{health_color, info_line, resource_color, score_span, styled_block};
use crate::core::package_manager::PackageManager;
use crate::tui::app::App;
use crate::utils::helpers::{bar_str, clamp_pct, format_bytes, truncate};

impl App {
    pub fn draw_dashboard(&mut self, f: &mut Frame, area: Rect) {
        let (top, bot) = if !self.action_output.is_empty() {
            let c = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(0), Constraint::Length(10)])
                .split(area);
            (c[0], Some(c[1]))
        } else {
            (area, None)
        };

        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(top);

        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(10),
                Constraint::Length(5),
                Constraint::Min(0),
            ])
            .split(cols[0]);

        let right = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(8),
                Constraint::Length(8),
                Constraint::Min(0),
            ])
            .split(cols[1]);

        self.draw_system_info(f, left[0]);
        self.draw_health_gauge(f, left[1]);
        self.draw_disk_table(f, left[2]);
        self.draw_resource_bars(f, right[0]);
        self.draw_cpu_sparkline(f, right[1]);
        self.draw_health_report(f, right[2]);

        if let Some(b) = bot {
            let color = match self.action_success {
                Some(true) => Color::Green,
                Some(false) => Color::Red,
                None => Color::Yellow,
            };
            f.render_widget(
                Paragraph::new(
                    self.action_output
                        .iter()
                        .map(|l| Line::from(Span::raw(l.as_str())))
                        .collect::<Vec<_>>(),
                )
                .block(styled_block("Last Action Output").border_style(Style::default().fg(color)))
                .wrap(Wrap { trim: true }),
                b,
            );
        }
    }

    pub fn draw_system_info(&self, f: &mut Frame, area: Rect) {
        let s = match &self.health.stats {
            Some(s) => s,
            None => return,
        };
        let aur = PackageManager::aur_packages(&self.packages.packages).len();
        let aur_s = if aur > 0 {
            format!("  {} AUR ({})", aur, self.pkg_manager.aur_helper.label())
        } else {
            String::new()
        };
        let root_s = if self.is_root {
            ""
        } else {
            "  ⚠ not root — actions need sudo"
        };

        let cache_s = if self.paccache_info.file_count > 0 {
            format!(
                "{}  ({} pkgs cached — P:clean with paccache  E:export health)",
                format_bytes(self.paccache_info.size_bytes),
                self.paccache_info.file_count,
            )
        } else {
            "—  (paccache not found or /var/cache/pacman/pkg empty)".into()
        };

        f.render_widget(
            Paragraph::new(vec![
                info_line("  Host      ", &s.hostname),
                info_line("  OS        ", &s.os_version),
                info_line("  Kernel    ", &s.kernel_version),
                info_line("  Uptime    ", &s.uptime_fmt()),
                info_line(
                    "  Load      ",
                    &format!(
                        "{:.2}  {:.2}  {:.2}  (1m 5m 15m)",
                        s.load_avg.0, s.load_avg.1, s.load_avg.2
                    ),
                ),
                info_line(
                    "  Packages  ",
                    &format!(
                        "{} total  {} explicit  {} orphans  {} updates{}",
                        self.packages.packages.len(),
                        self.packages.packages.iter().filter(|p| p.is_explicit).count(),
                        self.packages.orphan_count,
                        self.packages.update_count,
                        aur_s,
                    ),
                ),
                info_line("  Inst. size", &format_bytes(self.packages.total_size)),
                info_line("  Pkg cache ", &cache_s),
                Line::from(Span::styled(root_s, Style::default().fg(Color::Yellow))),
            ])
            .block(styled_block("System Info")),
            area,
        );
    }

    pub fn draw_health_gauge(&self, f: &mut Frame, area: Rect) {
        let (sc, lb) = self
            .health
            .health
            .as_ref()
            .map(|h| (h.score, format!("{:.0}%  —  {}", h.score, h.summary())))
            .unwrap_or((0.0, "N/A".into()));
        f.render_widget(
            Gauge::default()
                .block(styled_block("System Health"))
                .gauge_style(Style::default().fg(health_color(sc)).bg(Color::Black))
                .percent(clamp_pct(sc))
                .label(lb),
            area,
        );
    }

    pub fn draw_resource_bars(&self, f: &mut Frame, area: Rect) {
        let s = match &self.health.stats {
            Some(s) => s,
            None => return,
        };
        let inner = Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints([
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
            ])
            .split(area);

        f.render_widget(
            Block::default().borders(Borders::ALL).title(" Resources "),
            area,
        );

        for (i, (pct, label, color)) in [
            (
                s.cpu_usage,
                format!("CPU  {:.1}%", s.cpu_usage),
                resource_color(s.cpu_usage),
            ),
            (
                s.memory_usage_pct(),
                format!("MEM  {} / {}", s.memory_used_fmt(), s.memory_total_fmt()),
                resource_color(s.memory_usage_pct()),
            ),
            (
                s.swap_usage_pct(),
                format!("SWP  {:.0}%", s.swap_usage_pct()),
                Color::Blue,
            ),
        ]
        .iter()
        .enumerate()
        {
            f.render_widget(
                Gauge::default()
                    .gauge_style(Style::default().fg(*color).bg(Color::Black))
                    .percent(clamp_pct(*pct))
                    .label(label.as_str()),
                    inner[i],
            );
        }
    }

    pub fn draw_cpu_sparkline(&self, f: &mut Frame, area: Rect) {
        let data: Vec<(&str, u64)> = self
            .health
            .cpu_history
            .iter()
            .map(|v| ("", *v))
            .collect();
        f.render_widget(
            BarChart::default()
                .block(styled_block("CPU History (last 40s)"))
                .data(&data)
                .bar_width(1)
                .bar_gap(0)
                .max(100)
                .bar_style(Style::default().fg(Color::Cyan))
                .value_style(Style::default().fg(Color::Reset)),
            area,
        );
    }

    pub fn draw_disk_table(&self, f: &mut Frame, area: Rect) {
        let s = match &self.health.stats {
            Some(s) => s,
            None => return,
        };
        let rows: Vec<Row> = s
            .disks
            .iter()
            .map(|d| {
                let c = resource_color(d.usage_pct);
                Row::new(vec![
                    Cell::from(truncate(&d.mount, 14)),
                    Cell::from(format_bytes(d.used)),
                    Cell::from(format_bytes(d.total)),
                    Cell::from(format!("{:.0}%", d.usage_pct)).style(Style::default().fg(c)),
                    Cell::from(bar_str(d.usage_pct, 10)).style(Style::default().fg(c)),
                ])
            })
            .collect();
        f.render_widget(
            Table::new(
                rows,
                [
                    Constraint::Min(14),
                    Constraint::Length(9),
                    Constraint::Length(9),
                    Constraint::Length(5),
                    Constraint::Length(12),
                ],
            )
            .header(
                Row::new(vec!["Mount", "Used", "Total", "Use%", ""]).style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(styled_block("Disks")),
            area,
        );
    }

    pub fn draw_health_report(&self, f: &mut Frame, area: Rect) {
        let h = match &self.health.health {
            Some(h) => h,
            None => return,
        };
        let mut lines = vec![
            Line::from(vec![
                score_span("  CPU   ", h.cpu_score),
                score_span("   MEM  ", h.memory_score),
                score_span("   DISK ", h.disk_score),
                score_span("   PKG  ", h.package_score),
            ]),
            Line::from(""),
        ];
        for issue in &h.issues {
            lines.push(Line::from(vec![
                Span::styled("  ✗ ", Style::default().fg(Color::Red)),
                Span::raw(issue.as_str()),
            ]));
        }
        for sug in &h.suggestions {
            lines.push(Line::from(vec![
                Span::styled("  → ", Style::default().fg(Color::Yellow)),
                Span::raw(sug.as_str()),
            ]));
        }
        f.render_widget(
            Paragraph::new(lines)
                .block(styled_block("Health Report"))
                .wrap(Wrap { trim: false }),
            area,
        );
    }
}