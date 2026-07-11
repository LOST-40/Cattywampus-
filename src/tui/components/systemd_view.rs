use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table, TableState},
    Frame,
};

use crate::core::process_monitor::ProcessInfo;
use crate::core::systemd_manager::{ServiceEnabled, ServiceInfo, ServiceState};
use crate::utils::helpers::format_bytes;

#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    services: &[ServiceInfo],
    state: &mut TableState,
    journal_lines: &[String],
    journal_scroll: u16,
    filter: &ServiceFilter,
    processes: &[ProcessInfo],
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // filter/keybind bar
            Constraint::Min(0),    // service table + journal side-by-side
        ])
        .split(area);

    // Stats bar
    let active_count = services
        .iter()
        .filter(|s| s.state == ServiceState::Active)
        .count();
    let inactive_count = services
        .iter()
        .filter(|s| s.state == ServiceState::Inactive)
        .count();
    let failed_count = services
        .iter()
        .filter(|s| s.state == ServiceState::Failed)
        .count();
    let failed_style = if failed_count > 0 {
        Style::default().fg(Color::Red)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let bar = Line::from(vec![
        Span::styled(
            format!("  {} services  ", services.len()),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            format!("▶ {} active  ", active_count),
            Style::default().fg(Color::Green),
        ),
        Span::styled(
            format!("■ {} inactive  ", inactive_count),
            Style::default().fg(Color::Gray),
        ),
        Span::styled(format!("✗ {} failed  ", failed_count), failed_style),
        Span::styled("│  ", Style::default().fg(Color::DarkGray)),
        Span::styled("a", Style::default().fg(Color::Yellow)),
        Span::styled(":all  ", Style::default().fg(Color::DarkGray)),
        Span::styled("x", Style::default().fg(Color::Yellow)),
        Span::styled(":active  ", Style::default().fg(Color::DarkGray)),
        Span::styled("f", Style::default().fg(Color::Yellow)),
        Span::styled(":failed  ", Style::default().fg(Color::DarkGray)),
        Span::styled("│  Enter", Style::default().fg(Color::Yellow)),
        Span::styled(":start  ", Style::default().fg(Color::DarkGray)),
        Span::styled("X", Style::default().fg(Color::Yellow)),
        Span::styled(":stop  ", Style::default().fg(Color::DarkGray)),
        Span::styled("R", Style::default().fg(Color::Yellow)),
        Span::styled(":restart  ", Style::default().fg(Color::DarkGray)),
        Span::styled("e", Style::default().fg(Color::Yellow)),
        Span::styled(":enable  ", Style::default().fg(Color::DarkGray)),
        Span::styled("D", Style::default().fg(Color::Yellow)),
        Span::styled(":disable", Style::default().fg(Color::DarkGray)),
    ]);
    f.render_widget(
        Paragraph::new(bar).block(Block::default().borders(Borders::ALL)),
        chunks[0],
    );

    let visible: Vec<&ServiceInfo> = filter.apply(services);

    // Split main area: table left, journal right
    let main_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(chunks[1]);

    // Service table
    let rows: Vec<Row> = visible
        .iter()
        .map(|s| {
            let state_color = match s.state {
                ServiceState::Active => Color::Green,
                ServiceState::Inactive => Color::Gray,
                ServiceState::Failed => Color::Red,
                ServiceState::Unknown => Color::DarkGray,
            };
            let enabled_color = match s.enabled {
                ServiceEnabled::Enabled => Color::Cyan,
                ServiceEnabled::Disabled => Color::DarkGray,
                ServiceEnabled::Static => Color::Yellow,
                ServiceEnabled::Unknown => Color::DarkGray,
            };
            let pid_str = s.pid.map(|p| p.to_string()).unwrap_or_else(|| "—".into());

            // Look up CPU + RAM for this service's main PID from the process list
            let (cpu_str, cpu_color, mem_str, mem_color) = if let Some(pid) = s.pid {
                if let Some(proc) = processes.iter().find(|p| p.pid == pid) {
                    let cc = if proc.cpu_pct > 50.0 {
                        Color::Red
                    } else if proc.cpu_pct > 20.0 {
                        Color::Yellow
                    } else {
                        Color::Green
                    };
                    let mc = if proc.mem_pct > 20.0 {
                        Color::Red
                    } else if proc.mem_pct > 10.0 {
                        Color::Yellow
                    } else {
                        Color::Green
                    };
                    (
                        format!("{:.1}%", proc.cpu_pct),
                        cc,
                        format_bytes(proc.mem_bytes),
                        mc,
                    )
                } else {
                    ("—".into(), Color::DarkGray, "—".into(), Color::DarkGray)
                }
            } else {
                ("—".into(), Color::DarkGray, "—".into(), Color::DarkGray)
            };

            Row::new(vec![
                Cell::from(s.name.chars().take(28).collect::<String>())
                    .style(Style::default().fg(Color::White)),
                Cell::from(s.state.label()).style(
                    Style::default()
                        .fg(state_color)
                        .add_modifier(Modifier::BOLD),
                ),
                Cell::from(s.enabled.label()).style(Style::default().fg(enabled_color)),
                Cell::from(pid_str).style(Style::default().fg(Color::DarkGray)),
                Cell::from(cpu_str).style(Style::default().fg(cpu_color)),
                Cell::from(mem_str).style(Style::default().fg(mem_color)),
                Cell::from(s.description.chars().take(32).collect::<String>())
                    .style(Style::default().fg(Color::DarkGray)),
            ])
        })
        .collect();

    let filter_label = match filter {
        ServiceFilter::All => "All",
        ServiceFilter::Active => "Active",
        ServiceFilter::Failed => "Failed",
        ServiceFilter::Inactive => "Inactive",
    };

    let table = Table::new(
        rows,
        [
            Constraint::Min(22),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(7),
            Constraint::Length(7),  // CPU
            Constraint::Length(10), // RAM
            Constraint::Min(25),
        ],
    )
    .header(
        Row::new(vec![
            "Service",
            "State",
            "Enabled",
            "PID",
            "CPU",
            "RAM",
            "Description",
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" Services [{}] ({}) ", filter_label, visible.len()))
            .border_style(Style::default().fg(Color::DarkGray)),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ");

    f.render_stateful_widget(table, main_cols[0], state);

    // Journal panel
    let selected_name = state
        .selected()
        .and_then(|i| visible.get(i))
        .map(|s| s.name.as_str())
        .unwrap_or("—");

    // Journal rendered as a scrollable List (j/k scroll, c to clear)
    let journal_items: Vec<ListItem> = if journal_lines.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "  Select a service and press L to load  (c to clear)",
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        // Apply scroll offset
        let offset = journal_scroll as usize;
        journal_lines
            .iter()
            .skip(offset)
            .map(|l| {
                let style = if l.contains("error")
                    || l.contains("Error")
                    || l.contains("ERROR")
                    || l.contains("failed")
                {
                    Style::default().fg(Color::Red)
                } else if l.contains("warning") || l.contains("Warning") || l.contains("WARN") {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::Gray)
                };
                ListItem::new(Line::from(Span::styled(l.as_str(), style)))
            })
            .collect()
    };

    let scroll_hint = if !journal_lines.is_empty() {
        format!(
            " Journal: {}  ({} lines, j/k scroll, c clear) ",
            selected_name,
            journal_lines.len()
        )
    } else {
        format!(" Journal: {}  (L to load) ", selected_name)
    };

    f.render_widget(
        List::new(journal_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(scroll_hint)
                .border_style(Style::default().fg(Color::DarkGray)),
        ),
        main_cols[1],
    );
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceFilter {
    All,
    Active,
    Inactive,
    Failed,
}

impl ServiceFilter {
    pub fn apply<'a>(&self, services: &'a [ServiceInfo]) -> Vec<&'a ServiceInfo> {
        services
            .iter()
            .filter(|s| match self {
                ServiceFilter::All => true,
                ServiceFilter::Active => s.state == ServiceState::Active,
                ServiceFilter::Inactive => s.state == ServiceState::Inactive,
                ServiceFilter::Failed => s.state == ServiceState::Failed,
            })
            .collect()
    }
}
