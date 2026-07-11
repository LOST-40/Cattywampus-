use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{BarChart, Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use std::collections::VecDeque;

use crate::database::models::HealthRecord;
use crate::utils::helpers::bar_str;

/// Render the persistent health history from SQLite.
///
/// Accepts a `VecDeque` because the in-memory ring buffer in `App` uses
/// `pop_front()` (O(1)) rather than `Vec::remove(0)` (O(n)). `VecDeque`
/// supports `iter()`, `rev()`, `len()`, and `is_empty()` identically to
/// `&[T]`, so no other changes were needed in the rendering code.
pub fn render(f: &mut Frame, area: Rect, records: &VecDeque<HealthRecord>) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(12), // score chart
            Constraint::Length(10), // cpu/mem chart
            Constraint::Min(0),     // table
        ])
        .split(area);

    render_score_chart(f, chunks[0], records);
    render_resource_chart(f, chunks[1], records);
    render_history_table(f, chunks[2], records);
}

fn render_score_chart(f: &mut Frame, area: Rect, records: &VecDeque<HealthRecord>) {
    if records.is_empty() {
        f.render_widget(
            Paragraph::new("  No history yet — data accumulates every second")
                .block(styled_block("Health Score History")),
            area,
        );
        return;
    }

    // Take last 60 records for the bar chart
    let window: Vec<&HealthRecord> = records.iter().rev().take(60).collect();
    let data: Vec<(&str, u64)> = window.iter().map(|r| ("", r.score as u64)).collect();

    let chart = BarChart::default()
        .block(styled_block(&format!(
            "Health Score History  (last {} records — avg {:.0}%)",
            records.len(),
            avg_score(records)
        )))
        .data(&data)
        .bar_width(1)
        .bar_gap(0)
        .max(100)
        .bar_style(Style::default().fg(score_color(avg_score(records))))
        .value_style(Style::default().fg(Color::Reset));

    f.render_widget(chart, area);
}

fn render_resource_chart(f: &mut Frame, area: Rect, records: &VecDeque<HealthRecord>) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    let window: Vec<&HealthRecord> = records.iter().rev().take(40).collect();

    // CPU chart
    let cpu_data: Vec<(&str, u64)> = window.iter().map(|r| ("", r.cpu_usage as u64)).collect();
    f.render_widget(
        BarChart::default()
            .block(styled_block("CPU Usage History"))
            .data(&cpu_data)
            .bar_width(1)
            .bar_gap(0)
            .max(100)
            .bar_style(Style::default().fg(Color::Cyan))
            .value_style(Style::default().fg(Color::Reset)),
        cols[0],
    );

    // Memory chart
    let mem_data: Vec<(&str, u64)> = window.iter().map(|r| ("", r.memory_pct as u64)).collect();
    f.render_widget(
        BarChart::default()
            .block(styled_block("Memory Usage History"))
            .data(&mem_data)
            .bar_width(1)
            .bar_gap(0)
            .max(100)
            .bar_style(Style::default().fg(Color::Magenta))
            .value_style(Style::default().fg(Color::Reset)),
        cols[1],
    );
}

fn render_history_table(f: &mut Frame, area: Rect, records: &VecDeque<HealthRecord>) {
    // Show most recent 100 records, newest first
    let shown: Vec<&HealthRecord> = records.iter().rev().take(100).collect();

    let rows: Vec<Row> = shown
        .iter()
        .map(|r| {
            let score_color = score_color(r.score);
            let cpu_color = resource_color(r.cpu_usage);
            let mem_color = resource_color(r.memory_pct);
            Row::new(vec![
                Cell::from(r.timestamp.clone()),
                Cell::from(format!("{:.0}%", r.score)).style(Style::default().fg(score_color)),
                Cell::from(bar_str(r.score, 10)).style(Style::default().fg(score_color)),
                Cell::from(format!("{:.1}%", r.cpu_usage)).style(Style::default().fg(cpu_color)),
                Cell::from(format!("{:.1}%", r.memory_pct)).style(Style::default().fg(mem_color)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(20),
            Constraint::Length(7),
            Constraint::Length(12),
            Constraint::Length(8),
            Constraint::Length(8),
        ],
    )
    .header(
        Row::new(vec!["Timestamp", "Health", "Graph", "CPU", "Memory"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(styled_block(&format!(
        "History Log  ({} total records)",
        records.len()
    )));

    f.render_widget(table, area);
}

fn avg_score(records: &VecDeque<HealthRecord>) -> f32 {
    if records.is_empty() {
        return 0.0;
    }
    records.iter().map(|r| r.score).sum::<f32>() / records.len() as f32
}

fn score_color(score: f32) -> Color {
    if score >= 75.0 {
        Color::Green
    } else if score >= 50.0 {
        Color::Yellow
    } else {
        Color::Red
    }
}

fn resource_color(pct: f32) -> Color {
    if pct > 85.0 {
        Color::Red
    } else if pct > 65.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn styled_block(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(format!(" {} ", title))
        .border_style(Style::default().fg(Color::DarkGray))
}
