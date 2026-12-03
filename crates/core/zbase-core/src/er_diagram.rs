use crate::catalog::{TableForeignKeyInfo, TableSchemaInfo};
use crate::ddl::{qualified_table, quote_ident};
use crate::import_data::quote_sql_string;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const ER_CARD_WIDTH: f32 = 224.0;
pub const ER_HEADER_HEIGHT: f32 = 26.0;
pub const ER_ROW_HEIGHT: f32 = 17.0;
const COLLAPSED_MAX_COLS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErLayoutMode {
    #[default]
    Layered,
    PrefixCluster,
    Grid,
}

impl ErLayoutMode {
    pub const ALL: [Self; 3] = [Self::Layered, Self::PrefixCluster, Self::Grid];

    pub const fn to_index(self) -> usize {
        match self {
            Self::Layered => 0,
            Self::PrefixCluster => 1,
            Self::Grid => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::PrefixCluster,
            2 => Self::Grid,
            _ => Self::Layered,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Layered => "Layered",
            Self::PrefixCluster => "Cluster",
            Self::Grid => "Grid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutedErEdge {
    pub edge_idx: usize,
    pub from_idx: usize,
    pub to_idx: usize,
    pub label: String,
    pub points: Vec<(f32, f32)>,
    pub from_side: PortSide,
    pub to_side: PortSide,
}

#[derive(Debug, Clone, Default)]
pub struct ErDiagramOptions {
    pub layout_mode: ErLayoutMode,
    pub hide_system_tables: bool,
    pub only_related: bool,
    pub search_filter: String,
    pub expand_all_columns: bool,
    pub expanded_keys: HashSet<String>,
    pub manual_positions: HashMap<String, (f32, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ErTableNode {
    pub key: String,
    pub title: String,
    pub columns: Vec<(String, String, bool, bool)>,
    pub total_columns: usize,
    pub expanded: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErEdge {
    pub from_idx: usize,
    pub to_idx: usize,
    pub label: String,
    pub from_col_idx: Option<usize>,
    pub to_col_idx: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ErDiagramModel {
    pub nodes: Vec<ErTableNode>,
    pub edges: Vec<ErEdge>,
    pub canvas_w: f32,
    pub canvas_h: f32,
}

pub fn is_system_table(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "sysdiagrams"
            | "__dbmigrationhistory"
            | "__efmigrationshistory"
            | "sqlite_sequence"
            | "dtproperties"
            | "msreplication_options"
    ) || lower.starts_with("spt_")
}

/// Lays out inspected tables and resolves FK relationship connectors using default options.
pub fn build_er_diagram(tables: &[TableSchemaInfo]) -> ErDiagramModel {
    build_er_diagram_with_options(tables, &ErDiagramOptions::default())
}

/// Builds an ER diagram with configurable filtering, column expansion, auto-layout mode, and manual positions.
pub fn build_er_diagram_with_options(
    tables: &[TableSchemaInfo],
    opts: &ErDiagramOptions,
) -> ErDiagramModel {
    let filtered_tables: Vec<&TableSchemaInfo> = tables
        .iter()
        .filter(|tbl| !(opts.hide_system_tables && is_system_table(&tbl.name)))
        .collect();

    let mut nodes = Vec::with_capacity(filtered_tables.len());
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();

    for (i, tbl) in filtered_tables.iter().enumerate() {
        let key = tbl.key();
        let expanded = opts.expand_all_columns || opts.expanded_keys.contains(&key);
        let max_cols = if expanded {
            tbl.columns.len().max(1)
        } else {
            COLLAPSED_MAX_COLS
        };
        let vis_cols: Vec<(String, String, bool, bool)> = tbl
            .columns
            .iter()
            .take(max_cols)
            .map(|c| {
                let is_fk = tbl
                    .foreign_keys
                    .iter()
                    .any(|fk| fk.column.eq_ignore_ascii_case(&c.name));
                (c.name.clone(), c.sql_type.clone(), c.is_primary_key, is_fk)
            })
            .collect();
        let total_columns = tbl.columns.len();
        let truncated = total_columns > vis_cols.len();
        let h = ER_HEADER_HEIGHT
            + (vis_cols.len().max(1) as f32) * ER_ROW_HEIGHT
            + if truncated { 20.0 } else { 10.0 };

        idx_by_key.insert(key.to_ascii_lowercase(), i);
        idx_by_key.entry(tbl.name.to_ascii_lowercase()).or_insert(i);
        nodes.push(ErTableNode {
            key,
            title: tbl.name.clone(),
            columns: vis_cols,
            total_columns,
            expanded,
            x: 0.0,
            y: 0.0,
            w: ER_CARD_WIDTH,
            h,
        });
    }

    let mut edges = Vec::new();
    for (from_idx, tbl) in filtered_tables.iter().enumerate() {
        for fk in &tbl.foreign_keys {
            let ref_full = format!("{}.{}", fk.ref_schema, fk.ref_table).to_ascii_lowercase();
            let target = idx_by_key
                .get(&ref_full)
                .or_else(|| idx_by_key.get(&fk.ref_table.to_ascii_lowercase()))
                .copied();
            if let Some(to_idx) = target {
                if to_idx != from_idx {
                    let from_col_idx =
                        find_visible_col_idx(&nodes[from_idx].columns, &fk.column);
                    let to_col_idx =
                        find_visible_col_idx(&nodes[to_idx].columns, &fk.ref_column);
                    edges.push(ErEdge {
                        from_idx,
                        to_idx,
                        label: format!("{} -> {}", fk.column, fk.ref_column),
                        from_col_idx,
                        to_col_idx,
                    });
                }
            }
        }
    }

    if opts.only_related && !nodes.is_empty() {
        let mut connected = vec![false; nodes.len()];
        for e in &edges {
            if let Some(flag) = connected.get_mut(e.from_idx) {
                *flag = true;
            }
            if let Some(flag) = connected.get_mut(e.to_idx) {
                *flag = true;
            }
        }
        let mut remap: Vec<Option<usize>> = vec![None; nodes.len()];
        let mut kept_nodes = Vec::new();
        for (old_i, node) in nodes.into_iter().enumerate() {
            if connected[old_i] {
                remap[old_i] = Some(kept_nodes.len());
                kept_nodes.push(node);
            }
        }
        nodes = kept_nodes;
        edges = edges
            .into_iter()
            .filter_map(|mut e| {
                e.from_idx = remap.get(e.from_idx).copied().flatten()?;
                e.to_idx = remap.get(e.to_idx).copied().flatten()?;
                Some(e)
            })
            .collect();
    }

    match opts.layout_mode {
        ErLayoutMode::Layered => layout_layered(&mut nodes, &edges),
        ErLayoutMode::PrefixCluster => layout_prefix_cluster(&mut nodes),
        ErLayoutMode::Grid => layout_grid(&mut nodes),
    }

    for node in &mut nodes {
        if let Some(&(mx, my)) = opts.manual_positions.get(&node.key) {
            node.x = mx;
            node.y = my;
        }
    }

    if opts.manual_positions.is_empty() && !nodes.is_empty() {
        let min_x = nodes.iter().map(|n| n.x).fold(f32::INFINITY, f32::min);
        let min_y = nodes.iter().map(|n| n.y).fold(f32::INFINITY, f32::min);
        let shift_x = 24.0 - min_x;
        let shift_y = 24.0 - min_y;
        for node in &mut nodes {
            node.x += shift_x;
            node.y += shift_y;
        }
    }

    let max_x = nodes
        .iter()
        .map(|n| n.x + n.w)
        .fold(0.0f32, f32::max);
    let max_y = nodes
        .iter()
        .map(|n| n.y + n.h)
        .fold(0.0f32, f32::max);

    ErDiagramModel {
        nodes,
        edges,
        canvas_w: (max_x + 32.0).max(500.0),
        canvas_h: (max_y + 32.0).max(260.0),
    }
}

fn find_visible_col_idx(columns: &[(String, String, bool, bool)], name: &str) -> Option<usize> {
    if columns.is_empty() {
        return None;
    }
    columns
        .iter()
        .position(|(cname, _, _, _)| cname.eq_ignore_ascii_case(name))
        .or_else(|| Some(columns.len().saturating_sub(1)))
}

fn layout_grid(nodes: &mut [ErTableNode]) {
    if nodes.is_empty() {
        return;
    }
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| {
        nodes[a]
            .title
            .to_ascii_lowercase()
            .cmp(&nodes[b].title.to_ascii_lowercase())
    });
    let cols_per_row = ((nodes.len() as f32).sqrt().ceil() as usize).clamp(3, 6);
    place_grid_indices(nodes, &order, 24.0, 24.0, cols_per_row, 44.0, 32.0);
}

fn layout_prefix_cluster(nodes: &mut [ErTableNode]) {
    if nodes.is_empty() {
        return;
    }
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, node) in nodes.iter().enumerate() {
        let cluster = extract_cluster_key(&node.title, &node.key);
        groups.entry(cluster).or_default().push(idx);
    }
    let mut sorted_groups: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    sorted_groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));

    let mut cur_y = 24.0f32;
    for (_, mut indices) in sorted_groups {
        indices.sort_by(|&a, &b| {
            nodes[a]
                .title
                .to_ascii_lowercase()
                .cmp(&nodes[b].title.to_ascii_lowercase())
        });
        let cols = if indices.len() <= 2 {
            indices.len().max(1)
        } else {
            4
        };
        let end_y = place_grid_indices(nodes, &indices, 24.0, cur_y, cols, 40.0, 26.0);
        cur_y = end_y + 38.0;
    }
}

fn extract_cluster_key(title: &str, key: &str) -> String {
    if let Some((prefix, _)) = title.split_once('_') {
        if prefix.len() >= 2 {
            return prefix.to_ascii_lowercase();
        }
    }
    if let Some((schema, _)) = key.split_once('.') {
        if !schema.is_empty() {
            return schema.to_ascii_lowercase();
        }
    }
    "other".into()
}

fn layout_layered(nodes: &mut [ErTableNode], edges: &[ErEdge]) {
    let n = nodes.len();
    if n == 0 {
        return;
    }
    let mut undir: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in edges {
        if e.from_idx < n && e.to_idx < n && e.from_idx != e.to_idx {
            undir[e.from_idx].push(e.to_idx);
            undir[e.to_idx].push(e.from_idx);
        }
    }

    let mut visited = vec![false; n];
    let mut fk_components: Vec<Vec<usize>> = Vec::new();
    let mut orphan_indices: Vec<usize> = Vec::new();

    for start in 0..n {
        if visited[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        visited[start] = true;
        while let Some(u) = stack.pop() {
            comp.push(u);
            for &v in &undir[u] {
                if !visited[v] {
                    visited[v] = true;
                    stack.push(v);
                }
            }
        }
        if comp.len() <= 1 && undir[start].is_empty() {
            orphan_indices.push(start);
        } else {
            fk_components.push(comp);
        }
    }

    fk_components.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a[0].cmp(&b[0])));

    let gap_x = 68.0f32;
    let gap_y = 26.0f32;
    let cluster_gap = 44.0f32;
    let max_row_width = 1280.0f32;

    let mut cursor_x = 24.0f32;
    let mut cursor_y = 24.0f32;
    let mut row_max_h = 0.0f32;

    for comp in fk_components {
        let comp_set: HashSet<usize> = comp.iter().copied().collect();
        let mut layer_of: HashMap<usize, usize> = comp.iter().map(|&idx| (idx, 0usize)).collect();

        // Longest-path layering: referenced parent (`to_idx`) sits on the left, child (`from_idx`) to the right.
        for _ in 0..comp.len() {
            let mut changed = false;
            for e in edges {
                if comp_set.contains(&e.from_idx) && comp_set.contains(&e.to_idx) {
                    let parent_layer = layer_of.get(&e.to_idx).copied().unwrap_or(0);
                    let child_layer = layer_of.get(&e.from_idx).copied().unwrap_or(0);
                    let next = (parent_layer + 1).min(comp.len().saturating_sub(1));
                    if next > child_layer {
                        layer_of.insert(e.from_idx, next);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let max_layer = layer_of.values().copied().max().unwrap_or(0);
        let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
        for &idx in &comp {
            let l = layer_of.get(&idx).copied().unwrap_or(0).min(max_layer);
            layers[l].push(idx);
        }
        for layer in &mut layers {
            layer.sort_by(|&a, &b| {
                nodes[a]
                    .title
                    .to_ascii_lowercase()
                    .cmp(&nodes[b].title.to_ascii_lowercase())
            });
        }

        // Barycenter ordering sweep to align connected neighbors vertically.
        let mut order_pos: HashMap<usize, f32> = HashMap::new();
        for layer in &layers {
            for (pos, &idx) in layer.iter().enumerate() {
                order_pos.insert(idx, pos as f32);
            }
        }
        for _ in 0..2 {
            for layer in layers.iter_mut().skip(1) {
                layer.sort_by(|&a, &b| {
                    let ba = barycenter_pos(a, &undir, &order_pos);
                    let bb = barycenter_pos(b, &undir, &order_pos);
                    ba.total_cmp(&bb).then_with(|| a.cmp(&b))
                });
                for (pos, &idx) in layer.iter().enumerate() {
                    order_pos.insert(idx, pos as f32);
                }
            }
        }

        let comp_w =
            layers.len() as f32 * ER_CARD_WIDTH + (layers.len().saturating_sub(1)) as f32 * gap_x;
        let comp_h = layers
            .iter()
            .map(|layer| {
                let sum_h: f32 = layer.iter().map(|&idx| nodes[idx].h).sum();
                sum_h + (layer.len().saturating_sub(1)) as f32 * gap_y
            })
            .fold(0.0f32, f32::max);

        if cursor_x > 24.0 && cursor_x + comp_w > max_row_width {
            cursor_x = 24.0;
            cursor_y += row_max_h + cluster_gap;
            row_max_h = 0.0;
        }

        for (l_idx, layer) in layers.iter().enumerate() {
            let x = cursor_x + l_idx as f32 * (ER_CARD_WIDTH + gap_x);
            let col_h: f32 = layer.iter().map(|&idx| nodes[idx].h).sum::<f32>()
                + (layer.len().saturating_sub(1)) as f32 * gap_y;
            let mut y = cursor_y + ((comp_h - col_h) * 0.5).max(0.0);
            for &idx in layer {
                nodes[idx].x = x;
                nodes[idx].y = y;
                y += nodes[idx].h + gap_y;
            }
        }

        cursor_x += comp_w + cluster_gap;
        row_max_h = row_max_h.max(comp_h);
    }

    if row_max_h > 0.0 {
        cursor_y += row_max_h + cluster_gap;
    }

    if !orphan_indices.is_empty() {
        orphan_indices.sort_by(|&a, &b| {
            nodes[a]
                .title
                .to_ascii_lowercase()
                .cmp(&nodes[b].title.to_ascii_lowercase())
        });
        let orphan_cols = ((orphan_indices.len() as f32).sqrt().ceil() as usize).clamp(3, 5);
        place_grid_indices(
            nodes,
            &orphan_indices,
            24.0,
            cursor_y,
            orphan_cols,
            40.0,
            26.0,
        );
    }
}

fn barycenter_pos(node_idx: usize, adj: &[Vec<usize>], pos_map: &HashMap<usize, f32>) -> f32 {
    let neighbors = &adj[node_idx];
    if neighbors.is_empty() {
        return pos_map.get(&node_idx).copied().unwrap_or(0.0);
    }
    let mut sum = 0.0f32;
    let mut cnt = 0usize;
    for &nb in neighbors {
        if let Some(&p) = pos_map.get(&nb) {
            sum += p;
            cnt += 1;
        }
    }
    if cnt == 0 {
        pos_map.get(&node_idx).copied().unwrap_or(0.0)
    } else {
        sum / cnt as f32
    }
}

fn place_grid_indices(
    nodes: &mut [ErTableNode],
    indices: &[usize],
    start_x: f32,
    start_y: f32,
    cols_per_row: usize,
    gap_x: f32,
    gap_y: f32,
) -> f32 {
    let cols = cols_per_row.max(1);
    let mut cur_y = start_y;
    let mut row_max_h = 0.0f32;
    for (pos, &idx) in indices.iter().enumerate() {
        let grid_col = pos % cols;
        if grid_col == 0 && pos > 0 {
            cur_y += row_max_h + gap_y;
            row_max_h = 0.0;
        }
        let x = start_x + grid_col as f32 * (ER_CARD_WIDTH + gap_x);
        nodes[idx].x = x;
        nodes[idx].y = cur_y;
        row_max_h = row_max_h.max(nodes[idx].h);
    }
    cur_y + row_max_h
}

/// Computes orthogonal FK-to-PK connector polylines anchored to exact column rows with obstacle avoidance.
pub fn route_er_edges(model: &ErDiagramModel) -> Vec<RoutedErEdge> {
    let mut out = Vec::with_capacity(model.edges.len());
    let mut port_lane_counts: HashMap<(usize, u8), usize> = HashMap::new();

    for (edge_idx, edge) in model.edges.iter().enumerate() {
        let (Some(from_node), Some(to_node)) =
            (model.nodes.get(edge.from_idx), model.nodes.get(edge.to_idx))
        else {
            continue;
        };
        let p1_y = row_port_y(from_node, edge.from_col_idx);
        let p2_y = row_port_y(to_node, edge.to_col_idx);

        let (from_side, to_side) = if from_node.x + from_node.w + 16.0 <= to_node.x {
            (PortSide::Right, PortSide::Left)
        } else if to_node.x + to_node.w + 16.0 <= from_node.x {
            (PortSide::Left, PortSide::Right)
        } else {
            (PortSide::Right, PortSide::Right)
        };

        let lane_key = (
            edge.from_idx.min(edge.to_idx),
            if from_side == to_side { 1 } else { 0 },
        );
        let lane = port_lane_counts.get(&lane_key).copied().unwrap_or(0);
        port_lane_counts.insert(lane_key, lane + 1);
        let lane_stagger = ((lane % 6) as f32) * 7.0;

        let p1 = (
            match from_side {
                PortSide::Left => from_node.x,
                PortSide::Right => from_node.x + from_node.w,
            },
            p1_y,
        );
        let p2 = (
            match to_side {
                PortSide::Left => to_node.x,
                PortSide::Right => to_node.x + to_node.w,
            },
            p2_y,
        );

        let points = if from_side == to_side {
            let out_x = p1.0.max(p2.0) + 22.0 + lane_stagger;
            vec![p1, (out_x, p1.1), (out_x, p2.1), p2]
        } else {
            let dir1 = if from_side == PortSide::Right { 1.0 } else { -1.0 };
            let dir2 = if to_side == PortSide::Left { -1.0 } else { 1.0 };
            let raw_mid_x = (p1.0 + p2.0) * 0.5 + ((lane % 5) as f32 - 2.0) * 5.0;
            let min_bound = p1.0.min(p2.0) + 14.0;
            let max_bound = p1.0.max(p2.0) - 14.0;
            let mid_x = if min_bound <= max_bound {
                raw_mid_x.clamp(min_bound, max_bound)
            } else {
                (p1.0 + p2.0) * 0.5
            };

            if let Some((blk_top, blk_bottom)) = find_vertical_blocker(
                &model.nodes,
                edge.from_idx,
                edge.to_idx,
                mid_x,
                p1.1,
                p2.1,
            ) {
                let stub1_x = p1.0 + dir1 * (18.0 + lane_stagger * 0.5);
                let stub2_x = p2.0 + dir2 * (18.0 + lane_stagger * 0.5);
                let above_y = blk_top - 14.0 - lane_stagger * 0.6;
                let below_y = blk_bottom + 14.0 + lane_stagger * 0.6;
                let cost_above = (p1.1 - above_y).abs() + (p2.1 - above_y).abs();
                let cost_below = (p1.1 - below_y).abs() + (p2.1 - below_y).abs();
                let detour_y = if cost_above <= cost_below {
                    above_y
                } else {
                    below_y
                };
                vec![
                    p1,
                    (stub1_x, p1.1),
                    (stub1_x, detour_y),
                    (stub2_x, detour_y),
                    (stub2_x, p2.1),
                    p2,
                ]
            } else {
                vec![p1, (mid_x, p1.1), (mid_x, p2.1), p2]
            }
        };

        out.push(RoutedErEdge {
            edge_idx,
            from_idx: edge.from_idx,
            to_idx: edge.to_idx,
            label: edge.label.clone(),
            points,
            from_side,
            to_side,
        });
    }
    out
}

fn row_port_y(node: &ErTableNode, col_idx: Option<usize>) -> f32 {
    let Some(idx) = col_idx else {
        return node.y + node.h * 0.5;
    };
    let y = node.y + ER_HEADER_HEIGHT + (idx as f32) * ER_ROW_HEIGHT + ER_ROW_HEIGHT * 0.5;
    let min_y = node.y + ER_HEADER_HEIGHT + 4.0;
    let max_y = (node.y + node.h - 8.0).max(min_y);
    y.clamp(min_y, max_y)
}

fn find_vertical_blocker(
    nodes: &[ErTableNode],
    from_idx: usize,
    to_idx: usize,
    x: f32,
    y1: f32,
    y2: f32,
) -> Option<(f32, f32)> {
    let y_min = y1.min(y2);
    let y_max = y1.max(y2);
    let pad = 8.0f32;
    let mut blk_top = f32::INFINITY;
    let mut blk_bottom = f32::NEG_INFINITY;
    let mut hit = false;

    for (idx, node) in nodes.iter().enumerate() {
        if idx == from_idx || idx == to_idx {
            continue;
        }
        let left = node.x - pad;
        let right = node.x + node.w + pad;
        let top = node.y - pad;
        let bottom = node.y + node.h + pad;
        if x >= left && x <= right && y_max >= top && y_min <= bottom {
            blk_top = blk_top.min(node.y);
            blk_bottom = blk_bottom.max(node.y + node.h);
            hit = true;
        }
    }
    if hit {
        Some((blk_top, blk_bottom))
    } else {
        None
    }
}

/// Generates a Mermaid `erDiagram` document from table schemas and foreign keys.
pub fn export_mermaid_erd(tables: &[TableSchemaInfo]) -> String {
    let mut out = String::from("erDiagram\n");
    for tbl in tables {
        let name = mermaid_ident(&tbl.name);
        out.push_str(&format!("    {name} {{\n"));
        for col in &tbl.columns {
            let ty = mermaid_ident(&col.sql_type);
            let cname = mermaid_ident(&col.name);
            let tag = if col.is_primary_key {
                " PK"
            } else if tbl
                .foreign_keys
                .iter()
                .any(|fk| fk.column.eq_ignore_ascii_case(&col.name))
            {
                " FK"
            } else {
                ""
            };
            out.push_str(&format!("        {ty} {cname}{tag}\n"));
        }
        out.push_str("    }\n");
    }
    for tbl in tables {
        let from = mermaid_ident(&tbl.name);
        for fk in &tbl.foreign_keys {
            let to = mermaid_ident(&fk.ref_table);
            out.push_str(&format!("    {from} }}o--|| {to} : \"{}\"\n", fk.column));
        }
    }
    out
}

/// Builds a parameterized/escaped lookup query to jump straight to the referenced parent row.
pub fn build_fk_jump_sql(
    fk: &TableForeignKeyInfo,
    cell_value: &str,
    is_numeric: bool,
    dialect_mssql: bool,
) -> String {
    let table_q = qualified_table(&fk.ref_schema, &fk.ref_table, dialect_mssql);
    let col_q = quote_ident(&fk.ref_column, dialect_mssql);
    let rhs = if is_numeric && cell_value.trim().parse::<f64>().is_ok() {
        cell_value.trim().to_string()
    } else {
        quote_sql_string(cell_value, dialect_mssql)
    };
    if dialect_mssql {
        format!("SELECT TOP 50 * FROM {table_q} WHERE {col_q} = {rhs};")
    } else {
        format!("SELECT * FROM {table_q} WHERE {col_q} = {rhs} LIMIT 50;")
    }
}

fn mermaid_ident(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TableColumnInfo;

    fn sample_tbl(name: &str, fks: Vec<TableForeignKeyInfo>) -> TableSchemaInfo {
        let mut cols = vec![TableColumnInfo {
            name: "Id".into(),
            sql_type: "INTEGER".into(),
            nullable: false,
            is_primary_key: true,
            default_expr: None,
        }];
        for fk in &fks {
            cols.push(TableColumnInfo {
                name: fk.column.clone(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: false,
                default_expr: None,
            });
        }
        TableSchemaInfo {
            schema: "dbo".into(),
            name: name.into(),
            columns: cols,
            indexes: vec![],
            foreign_keys: fks,
        }
    }

    #[test]
    fn builds_er_graph_mermaid_and_fk_jump_sql() {
        let parent = TableSchemaInfo {
            schema: "main".into(),
            name: "Invoices".into(),
            columns: vec![TableColumnInfo {
                name: "Id".into(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: true,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![],
        };
        let child = TableSchemaInfo {
            schema: "main".into(),
            name: "StockLedger".into(),
            columns: vec![TableColumnInfo {
                name: "InvoiceId".into(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: false,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![TableForeignKeyInfo {
                name: "FK_Stock_Inv".into(),
                column: "InvoiceId".into(),
                ref_schema: "main".into(),
                ref_table: "Invoices".into(),
                ref_column: "Id".into(),
            }],
        };

        let diagram = build_er_diagram(&[parent.clone(), child.clone()]);
        assert_eq!(diagram.nodes.len(), 2);
        assert_eq!(diagram.edges.len(), 1);
        assert_eq!(diagram.edges[0].from_idx, 1);
        assert_eq!(diagram.edges[0].to_idx, 0);

        let mmd = export_mermaid_erd(&[parent, child.clone()]);
        assert!(mmd.starts_with("erDiagram\n"));
        assert!(mmd.contains("StockLedger }o--|| Invoices : \"InvoiceId\""));

        let jump = build_fk_jump_sql(&child.foreign_keys[0], "42", true, false);
        assert_eq!(jump, "SELECT * FROM \"Invoices\" WHERE \"Id\" = 42 LIMIT 50;");
    }

    #[test]
    fn filters_system_tables_only_related_preserves_manual_positions_and_routes_around_blockers() {
        let sys = sample_tbl("sysdiagrams", vec![]);
        let mig = sample_tbl("__DbMigrationHistory", vec![]);
        let orders = sample_tbl("Orders", vec![]);
        let items = sample_tbl(
            "OrderItems",
            vec![TableForeignKeyInfo {
                name: "FK_OI_O".into(),
                column: "OrderId".into(),
                ref_schema: "dbo".into(),
                ref_table: "Orders".into(),
                ref_column: "Id".into(),
            }],
        );
        let orphan = sample_tbl("AuditLog", vec![]);
        let tables = vec![sys, mig, orders, items, orphan];

        assert!(is_system_table("sysdiagrams"));
        assert!(is_system_table("__DbMigrationHistory"));
        assert!(!is_system_table("Orders"));

        let opts = ErDiagramOptions {
            layout_mode: ErLayoutMode::Layered,
            hide_system_tables: true,
            only_related: true,
            ..Default::default()
        };
        let related = build_er_diagram_with_options(&tables, &opts);
        assert_eq!(related.nodes.len(), 2);
        assert_eq!(related.edges.len(), 1);
        // Parent ("Orders") is placed left of child ("OrderItems") in Layered mode.
        assert!(related.nodes[0].x < related.nodes[1].x);

        // PrefixCluster and Grid produce distinct valid layouts without panicking.
        let mut cluster_opts = ErDiagramOptions {
            layout_mode: ErLayoutMode::PrefixCluster,
            hide_system_tables: true,
            ..Default::default()
        };
        let clustered = build_er_diagram_with_options(&tables, &cluster_opts);
        assert_eq!(clustered.nodes.len(), 3);

        cluster_opts.layout_mode = ErLayoutMode::Grid;
        cluster_opts
            .manual_positions
            .insert("dbo.Orders".into(), (480.0, 220.0));
        let manual = build_er_diagram_with_options(&tables, &cluster_opts);
        let ord_node = manual
            .nodes
            .iter()
            .find(|n| n.title == "Orders")
            .expect("Orders present");
        assert_eq!((ord_node.x, ord_node.y), (480.0, 220.0));

        // Orthogonal routing avoids an intermediate blocker card placed directly on the midpoint.
        let blocker_model = ErDiagramModel {
            nodes: vec![
                ErTableNode {
                    key: "dbo.Child".into(),
                    title: "Child".into(),
                    columns: vec![("ParentId".into(), "int".into(), false, true)],
                    total_columns: 1,
                    expanded: false,
                    x: 20.0,
                    y: 40.0,
                    w: 200.0,
                    h: 60.0,
                },
                ErTableNode {
                    key: "dbo.Parent".into(),
                    title: "Parent".into(),
                    columns: vec![("Id".into(), "int".into(), true, false)],
                    total_columns: 1,
                    expanded: false,
                    x: 560.0,
                    y: 40.0,
                    w: 200.0,
                    h: 60.0,
                },
                ErTableNode {
                    key: "dbo.Blocker".into(),
                    title: "Blocker".into(),
                    columns: vec![("Id".into(), "int".into(), true, false)],
                    total_columns: 1,
                    expanded: false,
                    x: 290.0,
                    y: 30.0,
                    w: 200.0,
                    h: 90.0,
                },
            ],
            edges: vec![ErEdge {
                from_idx: 0,
                to_idx: 1,
                label: "ParentId -> Id".into(),
                from_col_idx: Some(0),
                to_col_idx: Some(0),
            }],
            canvas_w: 800.0,
            canvas_h: 200.0,
        };
        let routed = route_er_edges(&blocker_model);
        assert_eq!(routed.len(), 1);
        assert_eq!(routed[0].from_side, PortSide::Right);
        assert_eq!(routed[0].to_side, PortSide::Left);
        // Detour produces 6 polyline points bypassing the blocker vertically.
        assert_eq!(routed[0].points.len(), 6);
        assert!(
            routed[0].points[2].1 < 30.0 || routed[0].points[2].1 > 120.0,
            "detour Y must clear blocker box: {:?}",
            routed[0].points
        );
    }
}
