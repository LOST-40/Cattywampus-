use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::core::snapshot_manager::{Snapshot, SnapshotDiff};

pub fn render(
    f: &mut Frame,
    area: Rect,
    snap_a: Option<&Snapshot>,
    snap_b: Option<&Snapshot>,
    diff: Option<&SnapshotDiff>,
    added_state: &mut ListState,
    removed_state: &mut ListState,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(0)])
        .split(area);

    // Header — which two snapshots are being compared
    let header = match (snap_a, snap_b) {
        (Some(a), Some(b)) => {
            let d = diff
                .map(|d| {
                    format!(
                        " +{} added  -{} removed  {} unchanged",
                        d.added.len(),
                        d.removed.len(),
                        d.unchanged
                    )
                })
                .unwrap_or_default();
            vec![
                Line::from(vec![
                    Span::styled("  Compare  ", Style::default().fg(Color::Cyan)),
                    Span::styled(
                        &a.name,
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("  →  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        &b.name,
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(vec![Span::styled(d, Style::default().fg(Color::Yellow))]),
                Line::from(vec![Span::styled(
                    "  Select snapshots with j/k in Snapshots tab, then press D to diff",
                    Style::default().fg(Color::DarkGray),
                )]),
            ]
        }
        _ => vec![
            Line::from(""),
            Line::from("  Select two snapshots in the Snapshots tab and press D to diff them."),
            Line::from(Span::styled(
                "  (Navigate to Snapshots → select A with Space → move to B → press D)",
                Style::default().fg(Color::DarkGray),
            )),
        ],
    };

    f.render_widget(
        Paragraph::new(header).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Snapshot Diff ")
                .border_style(Style::default().fg(Color::DarkGray)),
        ),
        chunks[0],
    );

    if let Some(diff) = diff {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(chunks[1]);

        // Added packages (green)
        let added_items: Vec<ListItem> = if diff.added.is_empty() {
            vec![ListItem::new(Line::from(Span::styled(
                "  (no packages added)",
                Style::default().fg(Color::DarkGray),
            )))]
        } else {
            diff.added
                .iter()
                .map(|name| {
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            "  + ",
                            Style::default()
                                .fg(Color::Green)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(name.as_str(), Style::default().fg(Color::Green)),
                    ]))
                })
                .collect()
        };

        f.render_stateful_widget(
            List::new(added_items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(format!(" Added ({}) ", diff.added.len()))
                        .border_style(Style::default().fg(Color::Green)),
                )
                .highlight_style(Style::default().bg(Color::DarkGray)),
            cols[0],
            added_state,
        );

        // Removed packages (red)
        let removed_items: Vec<ListItem> = if diff.removed.is_empty() {
            vec![ListItem::new(Line::from(Span::styled(
                "  (no packages removed)",
                Style::default().fg(Color::DarkGray),
            )))]
        } else {
            diff.removed
                .iter()
                .map(|name| {
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            "  - ",
                            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(name.as_str(), Style::default().fg(Color::Red)),
                    ]))
                })
                .collect()
        };

        f.render_stateful_widget(
            List::new(removed_items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(format!(" Removed ({}) ", diff.removed.len()))
                        .border_style(Style::default().fg(Color::Red)),
                )
                .highlight_style(Style::default().bg(Color::DarkGray)),
            cols[1],
            removed_state,
        );
    } else {
        // No diff yet — show empty placeholder
        f.render_widget(
            Paragraph::new("  No diff loaded yet.").block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::DarkGray)),
            ),
            chunks[1],
        );
    }
}
