use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState, Wrap},
    Frame,
};

use crate::core::config_tracker::ConfigFile;
use crate::utils::helpers::{format_bytes, truncate};

/// Render the config tracker tab
pub fn render(
    f: &mut Frame,
    area: Rect,
    files: &[ConfigFile],
    changed: &[std::path::PathBuf],
    state: &mut TableState,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(area);

    // File table
    let rows: Vec<Row> = files
        .iter()
        .map(|cf| {
            let is_changed = changed.contains(&cf.path);
            let name_style = if is_changed {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let flag = if is_changed {
                "⚠ CHANGED"
            } else {
                "  ok     "
            };
            let flag_style = if is_changed {
                Style::default().fg(Color::Yellow)
            } else {
                Style::default().fg(Color::Green)
            };

            Row::new(vec![
                Cell::from(truncate(&cf.path.to_string_lossy(), 35)).style(name_style),
                Cell::from(format_bytes(cf.size)),
                Cell::from(cf.modified.clone()),
                Cell::from(format!("{}…", &cf.checksum[..8])),
                Cell::from(flag).style(flag_style),
            ])
        })
        .collect();

    let changed_count = changed.len();
    let title = if changed_count > 0 {
        format!(" Config Files — ⚠ {} changed ", changed_count)
    } else {
        format!(" Config Files ({}) — all unchanged ", files.len())
    };

    let table = Table::new(
        rows,
        [
            Constraint::Min(25),
            Constraint::Length(10),
            Constraint::Length(17),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(
        Row::new(vec!["Path", "Size", "Modified", "Checksum", "Status"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(Style::default().fg(Color::DarkGray)),
    )
    .row_highlight_style(Style::default().bg(Color::DarkGray))
    .highlight_symbol("▶ ");

    f.render_stateful_widget(table, cols[0], state);

    // Info panel
    let watched_paths = [
        "/etc/pacman.conf",
        "/etc/pacman.d/",
        "/etc/fstab",
        "/etc/hosts",
        "/etc/locale.conf",
        "/etc/mkinitcpio.conf",
    ];

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  Config Tracker",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("  Monitors key Arch config files"),
        Line::from("  using FNV-1a checksums. Detects"),
        Line::from("  changes between sessions."),
        Line::from(""),
        Line::from(Span::styled(
            "  Watching:",
            Style::default().fg(Color::Yellow),
        )),
    ];

    for path in &watched_paths {
        let exists = std::path::Path::new(path).exists();
        let color = if exists {
            Color::White
        } else {
            Color::DarkGray
        };
        let marker = if exists { "✓" } else { "✗" };
        lines.push(Line::from(vec![
            Span::styled(format!("  {} ", marker), Style::default().fg(color)),
            Span::styled(*path, Style::default().fg(color)),
        ]));
    }

    lines.push(Line::from(""));

    if changed_count > 0 {
        lines.push(Line::from(Span::styled(
            format!("  ⚠  {} file(s) changed!", changed_count),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )));
        for path in changed {
            lines.push(Line::from(vec![
                Span::styled("    → ", Style::default().fg(Color::Yellow)),
                Span::raw(path.to_string_lossy().to_string()),
            ]));
        }
    } else {
        lines.push(Line::from(Span::styled(
            "  ✓  All files unchanged",
            Style::default().fg(Color::Green),
        )));
    }

    // Show selected file detail
    if let Some(idx) = state.selected() {
        if let Some(cf) = files.get(idx) {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "  Selected:",
                Style::default().fg(Color::Cyan),
            )));
            lines.push(Line::from(vec![
                Span::styled("  Size  ", Style::default().fg(Color::DarkGray)),
                Span::raw(format_bytes(cf.size)),
            ]));
            lines.push(Line::from(vec![
                Span::styled("  Mod   ", Style::default().fg(Color::DarkGray)),
                Span::raw(&cf.modified),
            ]));
            lines.push(Line::from(vec![
                Span::styled("  Hash  ", Style::default().fg(Color::DarkGray)),
                Span::raw(&cf.checksum),
            ]));
        }
    }

    f.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Info ")
                    .border_style(Style::default().fg(Color::DarkGray)),
            )
            .wrap(Wrap { trim: false }),
        cols[1],
    );
}
