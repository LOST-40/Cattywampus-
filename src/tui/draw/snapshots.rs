use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph, Wrap},
    Frame,
};

use super::{info_line, styled_block};
use crate::tui::app::App;

impl App {
    pub fn draw_snapshots(&mut self, f: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);

        let snaps = self.snap_manager.list_snapshots();

        let items: Vec<ListItem> = snaps
            .iter()
            .map(|s| {
                let is_a = self
                    .snapshots
                    .snap_diff_a
                    .as_ref()
                    .map(|a| a.name == s.name)
                    .unwrap_or(false);
                ListItem::new(Line::from(vec![
                    Span::styled(
                        if is_a { " [A] " } else { "     " },
                        Style::default().fg(Color::Yellow),
                    ),
                    Span::styled(&s.name, Style::default().fg(Color::Cyan)),
                    Span::styled(
                        format!("  ({} pkgs)", s.package_count),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]))
            })
            .collect();

        f.render_stateful_widget(
            List::new(items)
                .block(styled_block(&format!(
                    "Snapshots ({})  S:create  D:diff",
                    snaps.len()
                )))
                .highlight_style(
                    Style::default()
                        .bg(Color::DarkGray)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("▶ "),
            cols[0],
            &mut self.snapshots.snap_list_state,
        );

        // Info / hint panel
        let mut lines = vec![
            Line::from(""),
            Line::from(Span::styled(
                "  Snapshot Manager",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("  Saves installed package list."),
            Line::from("  Useful before major upgrades."),
            Line::from(""),
            Line::from(Span::styled(
                "  How to diff:",
                Style::default().fg(Color::Yellow),
            )),
            Line::from("  1. Navigate to snapshot A"),
            Line::from("  2. Press D  (marks as [A])"),
            Line::from("  3. Navigate to snapshot B"),
            Line::from("  4. Press D  (opens Diff tab)"),
            Line::from(""),
            info_line("  S  ", "create snapshot"),
            info_line("  D  ", "mark / diff"),
        ];

        // Show currently-marked A snapshot
        if let Some(ref a) = self.snapshots.snap_diff_a {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("  [A] ", Style::default().fg(Color::Yellow)),
                Span::raw(&a.name),
            ]));
            lines.push(Line::from(Span::styled(
                "  Navigate to B then press D",
                Style::default().fg(Color::DarkGray),
            )));
        }

        // Show selected snapshot detail
        if let Some(idx) = self.snapshots.snap_list_state.selected() {
            if let Some(snap) = snaps.get(idx) {
                lines.push(Line::from(""));
                lines.push(info_line("  Pkgs  ", &snap.package_count.to_string()));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "  Restore with:",
                    Style::default().fg(Color::Yellow),
                )));
                lines.push(Line::from(Span::styled(
                    format!("  pacman -S - < {}.txt", snap.name),
                    Style::default().fg(Color::Gray),
                )));
            }
        }

        f.render_widget(
            Paragraph::new(lines)
                .block(styled_block("Info"))
                .wrap(Wrap { trim: false }),
            cols[1],
        );
    }
}