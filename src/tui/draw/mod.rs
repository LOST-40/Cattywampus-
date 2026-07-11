use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, ListItem, ListState, Paragraph, TableState, Tabs},
    Frame,
};

use crate::core::package_manager::PackageManager;
use crate::core::pacman_log::LogEvent;
use crate::core::systemd_manager::ServiceState;
use crate::intelligence::anomaly_detector::{Anomaly, Severity};
use crate::tui::app::{App, Tab};
use crate::tui::components::{
    config_editor, confirmation, health_timeline, log_view, snapshot_diff,
};

pub mod anomalies;
pub mod dashboard;
pub mod packages;
pub mod processes;
pub mod services;
pub mod snapshots;

// ── Top-level draw ─────────────────────────────────────────────────────────────

impl App {
    pub fn draw(&mut self, f: &mut Frame) {
        let c = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(f.area());

        self.draw_tabs(f, c[0]);

        match self.active_tab {
            Tab::Dashboard => self.draw_dashboard(f, c[1]),
            Tab::Packages => self.draw_packages(f, c[1]),
            Tab::DepTree => self.draw_dep_tree(f, c[1]),
            Tab::Processes => self.draw_processes(f, c[1]),
            Tab::Services => self.draw_services(f, c[1]),
            Tab::Snapshots => self.draw_snapshots(f, c[1]),
            Tab::SnapshotDiff => {
                snapshot_diff::render(
                    f,
                    c[1],
                    self.snapshots.snap_diff_a.as_ref(),
                    self.snapshots.snap_diff_b.as_ref(),
                    self.snapshots.snap_diff.as_ref(),
                    &mut self.snapshots.diff_added_state,
                    &mut self.snapshots.diff_removed_state,
                );
            }
            Tab::Config => {
                let files = self.cfg_tracker.scan();
                let changed = self.changed_configs.clone();
                config_editor::render(f, c[1], &files, &changed, &mut self.cfg_table_state);
            }
            Tab::Anomalies => self.draw_anomalies(f, c[1]),
            Tab::History => {
                health_timeline::render(f, c[1], &self.health.health_history_db)
            }
            Tab::PacmanLog => {
                let all = self.log_events.clone();
                let query = self.log_search.clone();
                let filtered: Vec<LogEvent> = self
                    .log_filter
                    .apply(&all)
                    .into_iter()
                    .filter(|&e| {
                        if query.is_empty() {
                            return true;
                        }
                        let q = query.to_lowercase();
                        e.package.to_lowercase().contains(&q)
                            || e.detail.to_lowercase().contains(&q)
                    })
                    .cloned()
                    .collect();
                log_view::render(
                    f,
                    c[1],
                    &filtered,
                    &mut self.log_table_state,
                    &self.log_filter,
                    &query,
                    self.log_search_mode,
                );
            }
        }

        self.draw_statusbar(f, c[2]);

        if let Some(ref modal) = self.confirm_modal.clone() {
            confirmation::render(f, modal);
        }
    }

    fn draw_tabs(&self, f: &mut Frame, area: Rect) {
        let has_crit = self
            .health
            .stats
            .as_ref()
            .map(|s| {
                self.anomaly_detector
                    .detect(s)
                    .iter()
                    .any(|a| a.severity == Severity::Critical)
            })
            .unwrap_or(false);
        let failed = self
            .services
            .services
            .iter()
            .filter(|s| s.state == ServiceState::Failed)
            .count();
        let aur = PackageManager::aur_packages(&self.packages.packages).len();
        let mut al = String::new();

        if has_crit {
            al.push_str(" ⚠anomaly");
        }
        if failed > 0 {
            al.push_str(&format!(" ⚠{}svc-fail", failed));
        }
        if !self.changed_configs.is_empty() {
            al.push_str(" ⚠cfg");
        }
        if aur > 0 {
            al.push_str(&format!(" AUR:{}", aur));
        }
        if self.packages.pkg_loading {
            al.push_str(" ↻");
        }
        if !self.alert_history.is_empty() {
            al.push_str(&format!(" 🔔{}", self.alert_history.len()));
        }

        let title = format!(
            "  PAC-MANAGER 🚀  v1.2.0{}  ",
            if al.is_empty() {
                String::new()
            } else {
                format!("  │{}", al)
            }
        );

        f.render_widget(
            Tabs::new(
                Tab::titles()
                    .into_iter()
                    .map(|t| Line::from(Span::raw(t)))
                    .collect::<Vec<_>>(),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(title)
                    .border_style(Style::default().fg(Color::Cyan)),
            )
            .select(self.tab_index)
            .style(Style::default().fg(Color::DarkGray))
            .highlight_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            area,
        );
    }

    pub fn draw_statusbar(&self, f: &mut Frame, area: Rect) {
        let hint = match self.active_tab {
            Tab::Packages => " /:search  A:aur-search  i:install  d:remove  f:files │",
            Tab::Processes => " c:cpu  m:mem  K:kill │",
            Tab::Services => " Enter:start  X:stop  R:restart  e:enable  D:disable  L:journal │",
            Tab::Snapshots => " S:snapshot  D:diff │",
            Tab::Config => " B:backup-config  E:export-health │",
            Tab::Dashboard => " P:clean-paccache  E:export-health │",
            Tab::PacmanLog => " /:search  a:all  i/u/r/w:filter │",
            _ => "",
        };

        let (text, style) = if let Some((msg, err, _)) = &self.status_msg {
            (
                format!(" {}  {}  {}", if *err { "✗" } else { "✓" }, msg, hint),
                Style::default().fg(if *err { Color::Red } else { Color::Green }),
            )
        } else {
            let h = self
                .health
                .health
                .as_ref()
                .map(|h| format!("Health:{:.0}%({})  ", h.score, h.summary()))
                .unwrap_or_default();
            let root_warn = if !self.is_root { "⚠no-root  " } else { "" };
            (
                format!(
                    " {}{}{}q:quit  1-…tabs  j/k/g/G:nav  r:refresh",
                    h, root_warn, hint
                ),
                Style::default().fg(Color::DarkGray),
            )
        };

        f.render_widget(Paragraph::new(text).style(style), area);
    }
}

// ── Shared drawing helpers (renamed from terse aliases) ───────────────────────

/// Styled block with padded title
pub fn styled_block(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(format!(" {} ", title))
        .border_style(Style::default().fg(Color::DarkGray))
        .title_style(Style::default().fg(Color::White))
}

/// Key-value info line: cyan label + white value.
/// Returns `Line<'static>` so callers can safely pass `&format!(...)` or
/// `&x.to_string()` temporaries without hitting "temporary dropped while
/// borrowed" errors.
pub fn info_line(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(label.to_string(), Style::default().fg(Color::Cyan)),
        Span::raw("  "),
        Span::raw(value.to_string()),
    ])
}

/// Color for a health score (green / yellow / red)
pub fn health_color(score: f32) -> Color {
    if score >= 75.0 {
        Color::Green
    } else if score >= 50.0 {
        Color::Yellow
    } else {
        Color::Red
    }
}

/// Color for a resource-usage percentage (green / yellow / red)
pub fn resource_color(pct: f32) -> Color {
    if pct > 85.0 {
        Color::Red
    } else if pct > 65.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}

/// Colored span showing a per-category health sub-score
pub fn score_span(label: &str, score: f32) -> Span<'static> {
    Span::styled(
        format!("{}{:.0}", label, score),
        Style::default().fg(health_color(score)),
    )
}

/// Scroll a `TableState` by `delta`, clamped to `[0, len-1]`
pub fn scroll_table(s: &mut TableState, len: usize, delta: i32) {
    if len == 0 {
        return;
    }
    let cur = s.selected().unwrap_or(0) as i32;
    s.select(Some((cur + delta).clamp(0, len as i32 - 1) as usize));
}

/// Scroll a `ListState` by `delta`, clamped to `>= 0`
pub fn scroll_list(s: &mut ListState, delta: i32) {
    let cur = s.selected().unwrap_or(0) as i32;
    s.select(Some((cur + delta).max(0) as usize));
}

/// Build anomaly `ListItem`s for rendering
pub fn anomaly_list_items(anomalies: &[Anomaly]) -> Vec<ListItem<'static>> {
    if anomalies.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "  ✓  None detected",
            Style::default().fg(Color::Green),
        )))]
    } else {
        anomalies
            .iter()
            .map(|a| {
                let (icon, color) = if a.severity == Severity::Critical {
                    ("✗", Color::Red)
                } else {
                    ("⚠", Color::Yellow)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("  {} [{}]  ", icon, a.severity),
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(a.message.clone()),
                ]))
            })
            .collect()
    }
}