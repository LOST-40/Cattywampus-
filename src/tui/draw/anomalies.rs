use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Cell, List, ListItem, Row, Table},
    Frame,
};

use super::{anomaly_list_items, styled_block};
use crate::intelligence::predictor::Trend;
use crate::tui::app::App;

impl App {
    pub fn draw_anomalies(&mut self, f: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(28), // system anomalies
                Constraint::Percentage(22), // process anomalies
                Constraint::Percentage(25), // disk predictions
                Constraint::Percentage(25), // notification history
            ])
            .split(area);

        // System anomalies
        let stats_clone = self.health.stats.clone();
        let sys_anomalies = stats_clone
            .as_ref()
            .map(|s| self.anomaly_detector.detect(s))
            .unwrap_or_default();

        f.render_widget(
            List::new(anomaly_list_items(&sys_anomalies)).block(styled_block(&format!(
                "System Anomalies ({} detected)",
                sys_anomalies.len()
            ))),
            chunks[0],
        );

        // Per-process anomalies
        let proc_anomalies = self
            .anomaly_detector
            .detect_process_anomalies(&self.processes.processes.clone());

        f.render_widget(
            List::new(anomaly_list_items(&proc_anomalies)).block(styled_block(&format!(
                "Process Anomalies ({} detected)",
                proc_anomalies.len()
            ))),
            chunks[1],
        );

        // Disk predictions
        let preds = self
            .health
            .stats
            .as_ref()
            .map(|s| self.predictor.predict_disk(&s.disks))
            .unwrap_or_default();

        let pred_rows: Vec<Row> = preds
            .iter()
            .map(|p| {
                let trend_color = match p.trend {
                    Trend::Growing => Color::Yellow,
                    Trend::Shrinking | Trend::Declining => Color::Green,
                    Trend::Stable => Color::Gray,
                };
                let eta = match p.days_until_full {
                    Some(d) if d < 3.0 => format!("⚠⚠ {:.0}d!", d),
                    Some(d) if d < 14.0 => format!("⚠ {:.0}d", d),
                    Some(d) => format!("{:.0}d", d),
                    None => "—".into(),
                };
                let rate = if p.rate_pct_per_hour.abs() > 0.001 {
                    format!("{:+.3}%/h", p.rate_pct_per_hour)
                } else {
                    "stable".into()
                };
                Row::new(vec![
                    Cell::from(p.mount.clone()),
                    Cell::from(format!("{:.1}%", p.current_pct)),
                    Cell::from(p.trend.to_string()).style(Style::default().fg(trend_color)),
                    Cell::from(rate),
                    Cell::from(eta),
                ])
            })
            .collect();

        f.render_widget(
            Table::new(
                pred_rows,
                [
                    Constraint::Min(14),
                    Constraint::Length(7),
                    Constraint::Length(14),
                    Constraint::Length(12),
                    Constraint::Min(10),
                ],
            )
            .header(
                Row::new(vec!["Mount", "Usage", "Trend", "Rate", "ETA full"]).style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(styled_block("Disk Predictions (OLS linear regression)")),
            chunks[2],
        );

        // Notification history
        let hist_items: Vec<ListItem> = if self.alert_history.is_empty() {
            vec![ListItem::new(Line::from(Span::styled(
                "  No alerts fired this session",
                Style::default().fg(Color::DarkGray),
            )))]
        } else {
            self.alert_history
                .iter()
                .rev()
                .take(20)
                .map(|(msg, ts)| {
                    let elapsed = ts.elapsed().as_secs();
                    let age = if elapsed < 60 {
                        format!("{}s ago", elapsed)
                    } else if elapsed < 3600 {
                        format!("{}m ago", elapsed / 60)
                    } else {
                        format!("{}h ago", elapsed / 3600)
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            format!("  🔔 {} ago  ", age),
                            Style::default().fg(Color::Yellow),
                        ),
                        Span::styled(msg.as_str(), Style::default().fg(Color::White)),
                    ]))
                })
                .collect()
        };

        f.render_widget(
            List::new(hist_items).block(styled_block(&format!(
                "Alert History ({} this session)",
                self.alert_history.len()
            ))),
            chunks[3],
        );
    }
}