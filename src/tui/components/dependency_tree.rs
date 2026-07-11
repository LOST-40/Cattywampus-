use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

use crate::core::package_manager::Package;
use crate::utils::helpers::format_bytes;

/// A flattened tree node for rendering
struct TreeNode {
    name: String,
    depth: usize,
    size: u64,
    is_explicit: bool,
    has_children: bool,
}

/// Render dependency tree for the selected package
pub fn render(
    f: &mut Frame,
    area: Rect,
    packages: &[Package],
    selected_pkg: Option<&Package>,
    list_state: &mut ListState,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(area);

    // Build and render tree
    let nodes = selected_pkg
        .map(|pkg| build_tree(pkg, packages, 0, 4, &mut vec![]))
        .unwrap_or_default();

    let items: Vec<ListItem> = nodes
        .iter()
        .map(|node| {
            let indent = "  ".repeat(node.depth);
            let connector = if node.depth == 0 {
                ""
            } else if node.has_children {
                "├─ "
            } else {
                "└─ "
            };
            let color = if node.depth == 0 {
                Color::Cyan
            } else if node.is_explicit {
                Color::Green
            } else {
                Color::Gray
            };
            ListItem::new(Line::from(vec![
                Span::raw(format!("{}{}", indent, connector)),
                Span::styled(
                    &node.name,
                    Style::default().fg(color).add_modifier(if node.depth == 0 {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
                ),
                Span::styled(
                    format!("  {}", format_bytes(node.size)),
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();

    let title = selected_pkg
        .map(|p| format!(" Dependency Tree: {} ", p.name))
        .unwrap_or_else(|| " Dependency Tree — select a package ".to_string());

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(title)
                .border_style(Style::default().fg(Color::DarkGray)),
        )
        .highlight_style(Style::default().bg(Color::DarkGray));

    f.render_stateful_widget(list, cols[0], list_state);

    // Stats panel
    let stats_lines = if let Some(pkg) = selected_pkg {
        let direct_deps = pkg.depends.len();
        let transitive = count_transitive_deps(pkg, packages, &mut vec![]);
        let rdeps_count = packages
            .iter()
            .filter(|p| p.depends.iter().any(|d| d == &pkg.name))
            .count();
        let total_dep_size: u64 = collect_dep_names(pkg, packages, &mut vec![])
            .iter()
            .filter_map(|name| packages.iter().find(|p| &p.name == name))
            .map(|p| p.size)
            .sum();

        vec![
            Line::from(""),
            Line::from(Span::styled(
                format!("  {}", pkg.name),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            stat_line("  Direct deps  ", direct_deps.to_string()),
            stat_line("  All deps     ", transitive.to_string()),
            stat_line("  Required by  ", rdeps_count.to_string()),
            stat_line("  Own size     ", format_bytes(pkg.size)),
            stat_line("  +Deps size   ", format_bytes(total_dep_size)),
            stat_line("  Total size   ", format_bytes(pkg.size + total_dep_size)),
            Line::from(""),
            Line::from(Span::styled("  Legend", Style::default().fg(Color::Yellow))),
            Line::from(vec![
                Span::styled("  ■ ", Style::default().fg(Color::Cyan)),
                Span::raw("root package"),
            ]),
            Line::from(vec![
                Span::styled("  ■ ", Style::default().fg(Color::Green)),
                Span::raw("explicit install"),
            ]),
            Line::from(vec![
                Span::styled("  ■ ", Style::default().fg(Color::Gray)),
                Span::raw("dependency"),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  j/k  navigate    2  packages",
                Style::default().fg(Color::DarkGray),
            )),
        ]
    } else {
        vec![
            Line::from(""),
            Line::from("  Select a package in the"),
            Line::from("  Packages tab to explore"),
            Line::from("  its dependency tree here."),
        ]
    };

    f.render_widget(
        Paragraph::new(stats_lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Stats ")
                    .border_style(Style::default().fg(Color::DarkGray)),
            )
            .wrap(Wrap { trim: false }),
        cols[1],
    );
}

fn stat_line(label: &'static str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(label, Style::default().fg(Color::Cyan)),
        Span::raw(value),
    ])
}

/// Recursively build flattened tree nodes (DFS), limiting depth
fn build_tree(
    pkg: &Package,
    all: &[Package],
    depth: usize,
    max_depth: usize,
    visited: &mut Vec<String>,
) -> Vec<TreeNode> {
    if visited.contains(&pkg.name) || depth > max_depth {
        return vec![];
    }
    visited.push(pkg.name.clone());

    let has_children = !pkg.depends.is_empty() && depth < max_depth;
    let mut nodes = vec![TreeNode {
        name: pkg.name.clone(),
        depth,
        size: pkg.size,
        is_explicit: pkg.is_explicit,
        has_children,
    }];

    if depth < max_depth {
        for dep_name in &pkg.depends {
            if let Some(dep_pkg) = all.iter().find(|p| &p.name == dep_name) {
                nodes.extend(build_tree(dep_pkg, all, depth + 1, max_depth, visited));
            } else {
                // Dep not in installed list — show as placeholder
                nodes.push(TreeNode {
                    name: format!("{} (not installed)", dep_name),
                    depth: depth + 1,
                    size: 0,
                    is_explicit: false,
                    has_children: false,
                });
            }
        }
    }
    nodes
}

fn count_transitive_deps(pkg: &Package, all: &[Package], visited: &mut Vec<String>) -> usize {
    collect_dep_names(pkg, all, visited).len()
}

fn collect_dep_names(pkg: &Package, all: &[Package], visited: &mut Vec<String>) -> Vec<String> {
    let mut result = vec![];
    for dep_name in &pkg.depends {
        if visited.contains(dep_name) {
            continue;
        }
        visited.push(dep_name.clone());
        result.push(dep_name.clone());
        if let Some(dep_pkg) = all.iter().find(|p| &p.name == dep_name) {
            result.extend(collect_dep_names(dep_pkg, all, visited));
        }
    }
    result
}
