use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState},
    Frame,
};

use crate::core::pacman_log::{LogEvent, LogEventKind, PacmanLog};

pub fn render(
    f: &mut Frame,
    area: Rect,
    events: &[LogEvent],
    state: &mut TableState,
    _filter: &LogFilter,
    search: &str,
    search_mode: bool,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0)])
        .split(area);

    // Filter bar — shows search state or event counts
    let (installs, upgrades, removes) = PacmanLog::summary(events);
    let filter_text = if search_mode {
        format!(" Search: {}█   │  Esc to clear", search)
    } else if !search.is_empty() {
        format!(
            " Filter: \"{}\"  {} events  │  Esc clear  a:all i/u/r/w:type",
            search,
            events.len()
        )
    } else {
        format!(
            "  {} events   ↑{} installs  ↻{} upgrades  ✗{} removes   │  \
            /:search  a:all  i:installs  u:upgrades  r:removes  w:warnings",
            events.len(),
            installs,
            upgrades,
            removes,
        )
    };
    let bar_style = if search_mode {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    f.render_widget(
        Paragraph::new(filter_text)
            .style(bar_style)
            .block(Block::default().borders(Borders::ALL)),
        chunks[0],
    );

    // Log table
    let rows: Vec<Row> = events
        .iter()
        .map(|e| {
            let (label, color) = kind_label_color(&e.kind);
            Row::new(vec![
                Cell::from(e.timestamp.clone()).style(Style::default().fg(Color::DarkGray)),
                Cell::from(label).style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
                Cell::from(e.package.clone()).style(Style::default().fg(Color::White)),
                Cell::from(e.detail.clone()).style(Style::default().fg(Color::Gray)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(17), // timestamp
            Constraint::Length(9),  // kind
            Constraint::Min(20),    // package
            Constraint::Min(30),    // detail
        ],
    )
    .header(
        Row::new(vec!["Timestamp", "Action", "Package", "Detail"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" Pacman Log  ({} events) ", events.len()))
            .border_style(Style::default().fg(Color::DarkGray)),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ");

    f.render_stateful_widget(table, chunks[1], state);
}

fn kind_label_color(kind: &LogEventKind) -> (&'static str, Color) {
    match kind {
        LogEventKind::Installed => ("INSTALL", Color::Green),
        LogEventKind::Upgraded => ("UPGRADE", Color::Cyan),
        LogEventKind::Removed => ("REMOVE ", Color::Red),
        LogEventKind::Warning => ("WARN   ", Color::Yellow),
        LogEventKind::Other => ("info   ", Color::DarkGray),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LogFilter {
    All,
    Installs,
    Upgrades,
    Removes,
    Warnings,
}

impl LogFilter {
    pub fn apply<'a>(&self, events: &'a [LogEvent]) -> Vec<&'a LogEvent> {
        events
            .iter()
            .filter(|e| match self {
                LogFilter::All => true,
                LogFilter::Installs => e.kind == LogEventKind::Installed,
                LogFilter::Upgrades => e.kind == LogEventKind::Upgraded,
                LogFilter::Removes => e.kind == LogEventKind::Removed,
                LogFilter::Warnings => e.kind == LogEventKind::Warning,
            })
            .collect()
    }
}
