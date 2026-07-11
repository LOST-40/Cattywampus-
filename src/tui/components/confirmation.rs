use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

#[derive(Debug, Clone)]
pub struct ConfirmModal {
    pub title: String,
    pub body: Vec<String>,
    pub command: Vec<String>,
    pub focused_yes: bool,
}

impl ConfirmModal {
    pub fn new(title: &str, body: Vec<String>, command: Vec<String>) -> Self {
        Self {
            title: title.to_string(),
            body,
            command,
            focused_yes: false, // default to "No" for safety
        }
    }

    pub fn toggle(&mut self) {
        self.focused_yes = !self.focused_yes;
    }

    pub fn confirmed(&self) -> bool {
        self.focused_yes
    }
}

/// Render a centered confirmation modal over whatever is currently displayed.
/// Call `f.render_widget(Clear, popup_area)` first to blank the background.
pub fn render(f: &mut Frame, modal: &ConfirmModal) {
    let area = centered_rect(60, 40, f.area());

    // Clear background
    f.render_widget(Clear, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Min(0),    // body
            Constraint::Length(1), // spacer
            Constraint::Length(3), // buttons
        ])
        .split(area);

    // Outer block
    f.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" ⚠  {} ", modal.title))
            .title_alignment(Alignment::Center)
            .border_style(Style::default().fg(Color::Yellow)),
        area,
    );

    // Body text
    let mut lines: Vec<Line> = modal
        .body
        .iter()
        .map(|l| Line::from(Span::raw(l.as_str())))
        .collect();
    lines.push(Line::from(""));
    if !modal.command.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("  Command: ", Style::default().fg(Color::DarkGray)),
            Span::styled(modal.command.join(" "), Style::default().fg(Color::White)),
        ]));
    }

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Left), chunks[0]);

    // Buttons
    let btn_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let (no_style, yes_style) = if modal.focused_yes {
        (
            Style::default().fg(Color::DarkGray),
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        (
            Style::default()
                .fg(Color::White)
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
            Style::default().fg(Color::DarkGray),
        )
    };

    f.render_widget(
        Paragraph::new("   ✗  No / Cancel  ")
            .alignment(Alignment::Center)
            .style(no_style)
            .block(Block::default().borders(Borders::ALL)),
        btn_chunks[0],
    );
    f.render_widget(
        Paragraph::new("   ✓  Yes, proceed  ")
            .alignment(Alignment::Center)
            .style(yes_style)
            .block(Block::default().borders(Borders::ALL)),
        btn_chunks[1],
    );

    // Footer hint
    let hint = Paragraph::new("  ← → or Tab to switch   Enter to confirm   Esc to cancel  ")
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::DarkGray));
    // Render just below the modal if space allows
    let hint_area = Rect {
        x: area.x,
        y: area.y + area.height,
        width: area.width,
        height: 1,
    };
    if hint_area.y < f.area().height {
        f.render_widget(hint, hint_area);
    }
}

/// Returns a centered rect with given percentage width/height of the terminal
fn centered_rect(pct_w: u16, pct_h: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - pct_h) / 2),
            Constraint::Percentage(pct_h),
            Constraint::Percentage((100 - pct_h) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - pct_w) / 2),
            Constraint::Percentage(pct_w),
            Constraint::Percentage((100 - pct_w) / 2),
        ])
        .split(popup_layout[1])[1]
}
