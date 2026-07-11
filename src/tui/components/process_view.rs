use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState},
    Frame,
};

use crate::core::process_monitor::{ProcessInfo, SortBy};
use crate::utils::helpers::{bar_str, format_bytes};

pub fn render(
    f: &mut Frame,
    area: Rect,
    processes: &[ProcessInfo],
    state: &mut TableState,
    sort: SortBy,
    _total_mem: u64,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0)])
        .split(area);

    // Header bar — sort indicator + controls
    let sort_label = match sort {
        SortBy::Cpu => "CPU ▼",
        SortBy::Memory => "MEM ▼",
        SortBy::Pid => "PID ▼",
        SortBy::Name => "NAME ▼",
    };
    let header_text = format!(
        "  {} processes shown   Sort: {}   │  c:sort-cpu  m:sort-mem  p:sort-pid  n:sort-name  │  K:kill selected",
        processes.len(),
        sort_label,
    );
    f.render_widget(
        Paragraph::new(header_text)
            .style(Style::default().fg(Color::DarkGray))
            .block(Block::default().borders(Borders::ALL)),
        chunks[0],
    );

    // Process table
    let rows: Vec<Row> = processes
        .iter()
        .map(|proc| {
            let cpu_color = if proc.cpu_pct > 80.0 {
                Color::Red
            } else if proc.cpu_pct > 40.0 {
                Color::Yellow
            } else {
                Color::Green
            };
            let mem_color = if proc.mem_pct > 20.0 {
                Color::Red
            } else if proc.mem_pct > 10.0 {
                Color::Yellow
            } else {
                Color::White
            };

            let cpu_bar = bar_str(proc.cpu_pct, 8);
            let mem_bar = bar_str(proc.mem_pct.min(100.0), 8);

            Row::new(vec![
                Cell::from(proc.pid.to_string()).style(Style::default().fg(Color::DarkGray)),
                Cell::from(proc.name.chars().take(20).collect::<String>()).style(
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Cell::from(proc.status.clone()).style(Style::default().fg(Color::Cyan)),
                Cell::from(format!("{:5.1}%", proc.cpu_pct)).style(Style::default().fg(cpu_color)),
                Cell::from(cpu_bar).style(Style::default().fg(cpu_color)),
                Cell::from(format_bytes(proc.mem_bytes)).style(Style::default().fg(mem_color)),
                Cell::from(format!("{:4.1}%", proc.mem_pct)).style(Style::default().fg(mem_color)),
                Cell::from(mem_bar).style(Style::default().fg(mem_color)),
                Cell::from(proc.cmd.chars().take(50).collect::<String>())
                    .style(Style::default().fg(Color::DarkGray)),
            ])
        })
        .collect();

    let table = Table::new(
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
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Processes ")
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
