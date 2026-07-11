use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table, TableState, Wrap},
    Frame,
};

use crate::core::package_manager::{Package, PackageFile, PackageSource};
use crate::utils::helpers::{bar_str, format_bytes, truncate};

/// Detail panel mode
#[derive(Debug, Clone, PartialEq)]
pub enum DetailMode {
    Info,
    Files,
}

/// Render the package table + detail panel (info or file browser)
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    packages: &[Package],
    state: &mut TableState,
    search_bar_text: &str,
    search_active: bool,
    total_packages: usize,
    total_size: u64,
    owned_files: &[PackageFile],
    detail_mode: &DetailMode,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),  // search/info bar
            Constraint::Min(0),     // package table
            Constraint::Length(10), // detail panel
        ])
        .split(area);

    // Search / info bar
    let bar_style = if search_active {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    f.render_widget(
        Paragraph::new(search_bar_text)
            .style(bar_style)
            .block(Block::default().borders(Borders::ALL)),
        chunks[0],
    );

    // Package table
    let rows: Vec<Row> = packages
        .iter()
        .map(|p| {
            let t_style = if p.is_explicit {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            let _aur_badge = if p.source == PackageSource::Aur {
                Span::styled(
                    " AUR",
                    Style::default()
                        .fg(Color::Magenta)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Span::raw("")
            };
            Row::new(vec![
                Cell::from(p.name.clone()),
                Cell::from(p.version.clone()),
                Cell::from(if p.is_explicit { "E" } else { "D" }).style(t_style),
                Cell::from(p.source.badge()).style(Style::default().fg(Color::Magenta)),
                Cell::from(format_bytes(p.size)),
                Cell::from(p.install_date.clone()),
                Cell::from(truncate(&p.description, 55)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Min(20),
            Constraint::Length(16),
            Constraint::Length(3),
            Constraint::Length(4), // AUR badge
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Min(40),
        ],
    )
    .header(
        Row::new(vec![
            "Name",
            "Version",
            "T",
            "Src",
            "Size",
            "Installed",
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
            .title(format!(
                " Packages — {} shown / {} total  {}  (E=explicit D=dep  Tab:info↔files) ",
                packages.len(),
                total_packages,
                format_bytes(total_size)
            ))
            .border_style(Style::default().fg(Color::DarkGray)),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ");

    f.render_stateful_widget(table, chunks[1], state);

    // Detail panel — toggled by Tab key
    if let Some(idx) = state.selected() {
        if let Some(pkg) = packages.get(idx) {
            match detail_mode {
                DetailMode::Info => render_info(f, chunks[2], pkg, packages),
                DetailMode::Files => render_files(f, chunks[2], pkg, owned_files),
            }
        }
    }
}

fn render_info(f: &mut Frame, area: Rect, pkg: &Package, all: &[Package]) {
    let deps_str = if pkg.depends.is_empty() {
        "none".to_string()
    } else {
        pkg.depends.join("  │  ")
    };

    let rdeps: Vec<&str> = all
        .iter()
        .filter(|p| p.depends.iter().any(|d| d == &pkg.name))
        .map(|p| p.name.as_str())
        .take(10)
        .collect();
    let rdeps_str = if rdeps.is_empty() {
        "none (top-level or leaf)".to_string()
    } else {
        rdeps.join("  │  ")
    };

    let max_size = all.iter().map(|p| p.size).max().unwrap_or(1).max(1);
    let size_pct = (pkg.size as f32 / max_size as f32) * 100.0;
    let aur_label = if pkg.source == PackageSource::Aur {
        "  [AUR]"
    } else {
        ""
    };

    let lines = vec![
        Line::from(vec![
            Span::styled("  Name      ", Style::default().fg(Color::Cyan)),
            Span::styled(
                format!("{}{}", pkg.name, aur_label),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw("   "),
            Span::styled("Version   ", Style::default().fg(Color::Cyan)),
            Span::raw(&pkg.version),
            Span::raw("   "),
            Span::styled("Installed ", Style::default().fg(Color::Cyan)),
            Span::raw(&pkg.install_date),
            Span::raw("   "),
            Span::styled("Type  ", Style::default().fg(Color::Cyan)),
            Span::styled(
                if pkg.is_explicit {
                    "Explicit"
                } else {
                    "Dependency"
                },
                Style::default().fg(if pkg.is_explicit {
                    Color::Green
                } else {
                    Color::Gray
                }),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Size      ", Style::default().fg(Color::Cyan)),
            Span::raw(format_bytes(pkg.size)),
            Span::raw("  "),
            Span::styled(bar_str(size_pct, 20), Style::default().fg(Color::Blue)),
            Span::styled(
                "  (relative to largest)",
                Style::default().fg(Color::DarkGray),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Depends   ", Style::default().fg(Color::Cyan)),
            Span::raw(truncate(&deps_str, 110)),
        ]),
        Line::from(vec![
            Span::styled("  Req. by   ", Style::default().fg(Color::Cyan)),
            Span::styled(truncate(&rdeps_str, 110), Style::default().fg(Color::Gray)),
        ]),
        Line::from(vec![
            Span::styled("  Desc      ", Style::default().fg(Color::Cyan)),
            Span::raw(&pkg.description),
        ]),
        Line::from(vec![
            Span::styled("  Files     ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                "press Tab to browse owned files (pacman -Ql)",
                Style::default().fg(Color::DarkGray),
            ),
        ]),
    ];

    f.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Package Details — Tab to switch to file browser ")
                    .border_style(Style::default().fg(Color::DarkGray)),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_files(f: &mut Frame, area: Rect, pkg: &Package, files: &[PackageFile]) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(area);

    // File list
    let items: Vec<ListItem> = if files.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "  No files found (press Tab — may still be loading)",
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        files
            .iter()
            .map(|f| {
                let (icon, style) = if f.is_dir {
                    ("  ", Style::default().fg(Color::Cyan))
                } else {
                    ("  ", Style::default().fg(Color::White))
                };
                ListItem::new(Line::from(vec![
                    Span::styled(icon, style),
                    Span::styled(&f.path, style),
                ]))
            })
            .collect()
    };

    f.render_widget(
        List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(
                    " Files owned by {}  ({} total) — Tab back to info ",
                    pkg.name,
                    files.len()
                ))
                .border_style(Style::default().fg(Color::DarkGray)),
        ),
        cols[0],
    );

    // Stats sidebar
    let dir_count = files.iter().filter(|f| f.is_dir).count();
    let file_count = files.len() - dir_count;

    // Group by top-level dir
    let mut dirs: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let p = std::path::Path::new(&f.path);
            p.components()
                .nth(1)
                .map(|c| format!("/{}", c.as_os_str().to_string_lossy()))
        })
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    dirs.sort();

    let mut stat_lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "  File Stats",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        kv("  Files  ", file_count.to_string()),
        kv("  Dirs   ", dir_count.to_string()),
        Line::from(""),
        Line::from(Span::styled(
            "  Top dirs:",
            Style::default().fg(Color::Yellow),
        )),
    ];
    for d in dirs.iter().take(8) {
        stat_lines.push(Line::from(vec![
            Span::styled("    ", Style::default()),
            Span::styled(d.as_str(), Style::default().fg(Color::Gray)),
        ]));
    }

    f.render_widget(
        Paragraph::new(stat_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Location Summary ")
                .border_style(Style::default().fg(Color::DarkGray)),
        ),
        cols[1],
    );
}

fn kv(label: &'static str, val: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(label, Style::default().fg(Color::Cyan)),
        Span::raw(val),
    ])
}
