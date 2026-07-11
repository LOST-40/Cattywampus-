use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use crate::core::package_manager::PackageManager;
use crate::tui::app::App;
use crate::tui::components::{dependency_tree, package_view};
use crate::utils::helpers::format_bytes;

impl App {
    pub fn draw_packages(&mut self, f: &mut Frame, area: Rect) {
        // Show AUR results panel below the main view when active
        let show_aur = !self.packages.aur_search_results.is_empty()
            || self.packages.aur_search_mode
            || self.packages.aur_searching;

        let (pkg_area, aur_area) = if show_aur {
            let c = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(0), Constraint::Length(10)])
                .split(area);
            (c[0], Some(c[1]))
        } else {
            (area, None)
        };

        // Build the info/search bar text
        let bar = if self.packages.aur_search_mode {
            format!(
                " AUR Search: {}█   (Enter to search with {}   Esc to cancel)",
                self.packages.aur_search_query,
                self.pkg_manager.aur_helper.label(),
            )
        } else if self.packages.search_mode {
            format!(" Search: {}█", self.packages.search_input)
        } else if !self.packages.search_input.is_empty() {
            format!(
                " Filter: \"{}\"  — {} / {} (Esc clear)",
                self.packages.search_input,
                self.packages.filtered_packages.len(),
                self.packages.packages.len(),
            )
        } else {
            format!(
                " {} pkgs  {} explicit  {} AUR  {}   \
                /:search  i:install  d:remove  f:files  A:aur-search  E:export",
                self.packages.packages.len(),
                self.packages.packages.iter().filter(|p| p.is_explicit).count(),
                PackageManager::aur_packages(&self.packages.packages).len(),
                format_bytes(self.packages.total_size),
            )
        };

        let pkgs = self.packages.filtered_packages.clone();
        let files = self.packages.owned_files.clone();
        let mode = self.packages.detail_mode.clone();
        let search_active = self.packages.search_mode || self.packages.aur_search_mode;

        package_view::render(
            f,
            pkg_area,
            &pkgs,
            &mut self.packages.pkg_table_state,
            &bar,
            search_active,
            self.packages.packages.len(),
            self.packages.total_size,
            &files,
            &mode,
        );

        // AUR search results panel
        if let Some(aur_rect) = aur_area {
            draw_aur_panel(
                f,
                aur_rect,
                &self.packages.aur_search_query,
                &self.packages.aur_search_results,
                self.packages.aur_searching,
                self.packages.aur_search_mode,
                self.pkg_manager.aur_helper.label(),
            );
        }
    }

    pub fn draw_dep_tree(&mut self, f: &mut Frame, area: Rect) {
        let sel = self
            .packages
            .pkg_table_state
            .selected()
            .and_then(|i| self.packages.filtered_packages.get(i))
            .or_else(|| self.packages.packages.first());
        let pkgs = self.packages.packages.clone();
        dependency_tree::render(f, area, &pkgs, sel, &mut self.dep_tree_state);
    }
}

fn draw_aur_panel(
    f: &mut Frame,
    area: Rect,
    query: &str,
    results: &[crate::core::package_manager::AurSearchResult],
    searching: bool,
    search_mode: bool,
    helper: &str,
) {
    if searching {
        f.render_widget(
            Paragraph::new(format!("  Searching AUR for \"{}\" via {}…", query, helper))
                .style(Style::default().fg(Color::Yellow))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" AUR Search ")
                        .border_style(Style::default().fg(Color::Magenta)),
                ),
            area,
        );
        return;
    }

    if results.is_empty() {
        let msg = if search_mode || query.is_empty() {
            format!(
                "  Type a package name and press Enter to search AUR via {}  \
                (A to open, Esc to close)",
                helper,
            )
        } else {
            format!(
                "  No results for \"{}\"  — try a different query (A to search again)",
                query
            )
        };
        f.render_widget(
            Paragraph::new(msg)
                .style(Style::default().fg(Color::DarkGray))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" AUR Search Results ")
                        .border_style(Style::default().fg(Color::Magenta)),
                ),
            area,
        );
        return;
    }

    let rows: Vec<Row> = results
        .iter()
        .map(|r| {
            let (name_style, badge) = if r.installed {
                (
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                    "installed",
                )
            } else {
                (Style::default().fg(Color::Magenta), "—")
            };
            Row::new(vec![
                Cell::from(r.name.clone()).style(name_style),
                Cell::from(r.version.clone()).style(Style::default().fg(Color::DarkGray)),
                Cell::from(badge).style(Style::default().fg(if r.installed {
                    Color::Green
                } else {
                    Color::DarkGray
                })),
                Cell::from(r.description.chars().take(72).collect::<String>())
                    .style(Style::default().fg(Color::Gray)),
            ])
        })
        .collect();

    f.render_widget(
        Table::new(rows, [
            Constraint::Min(22),
            Constraint::Length(16),
            Constraint::Length(10),
            Constraint::Min(50),
        ])
        .header(
            Row::new(vec!["Name", "Version", "Status", "Description"])
                .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        )
        .block(
            Block::default().borders(Borders::ALL)
                .title(format!(
                    " AUR: \"{}\"  ({} results)  — j/k:navigate  i:install  A:new search  Esc:clear ",
                    query, results.len(),
                ))
                .border_style(Style::default().fg(Color::Magenta)),
        )
        .row_highlight_style(Style::default().bg(Color::DarkGray).add_modifier(Modifier::BOLD))
        .highlight_symbol("▶ "),
        area,
    );
}