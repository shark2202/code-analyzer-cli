use petgraph::graph::{DiGraph, NodeIndex};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub node_type: String,
    pub file: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub edge_type: String,
}

#[derive(Clone)]
pub struct GraphBuilder {
    graph: DiGraph<GraphNode, GraphEdge>,
    node_map: HashMap<String, NodeIndex>,
}

impl GraphBuilder {
    pub fn new() -> Self {
        Self {
            graph: DiGraph::new(),
            node_map: HashMap::new(),
        }
    }

    pub fn add_node(
        &mut self,
        id: &str,
        label: &str,
        node_type: &str,
        file: &str,
        line: Option<usize>,
    ) -> NodeIndex {
        if let Some(&idx) = self.node_map.get(id) {
            return idx;
        }

        let idx = self.graph.add_node(GraphNode {
            id: id.to_string(),
            label: label.to_string(),
            node_type: node_type.to_string(),
            file: file.to_string(),
            line,
        });

        self.node_map.insert(id.to_string(), idx);
        idx
    }

    pub fn add_edge(&mut self, source: &str, target: &str, edge_type: &str) {
        let source_idx = self.add_node_if_missing(source);
        let target_idx = self.add_node_if_missing(target);

        self.graph.add_edge(
            source_idx,
            target_idx,
            GraphEdge {
                source: source.to_string(),
                target: target.to_string(),
                edge_type: edge_type.to_string(),
            },
        );
    }

    fn add_node_if_missing(&mut self, id: &str) -> NodeIndex {
        if let Some(&idx) = self.node_map.get(id) {
            return idx;
        }

        let parts: Vec<&str> = id.split(':').collect();
        let file = parts.get(0).unwrap_or(&id).to_string();
        let name = parts.get(1).unwrap_or(&id).to_string();

        self.add_node(id, &name, "unknown", &file, None)
    }

    pub fn node_count(&self) -> usize {
        self.graph.node_count()
    }

    pub fn edge_count(&self) -> usize {
        self.graph.edge_count()
    }

    pub fn into_graph(self) -> DiGraph<GraphNode, GraphEdge> {
        self.graph
    }

    pub fn graph(&self) -> &DiGraph<GraphNode, GraphEdge> {
        &self.graph
    }

    pub fn get_node(&self, id: &str) -> Option<&GraphNode> {
        self.node_map
            .get(id)
            .and_then(|idx| self.graph.node_weight(*idx))
    }

    pub fn get_neighbors(&self, id: &str) -> Vec<&GraphNode> {
        if let Some(&idx) = self.node_map.get(id) {
            let mut neighbors = Vec::new();

            for neighbor in self.graph.neighbors(idx) {
                if let Some(node) = self.graph.node_weight(neighbor) {
                    neighbors.push(node);
                }
            }

            neighbors
        } else {
            Vec::new()
        }
    }

    pub fn god_nodes(&self, limit: usize) -> Vec<(String, usize)> {
        let mut degree_map: HashMap<String, usize> = HashMap::new();

        for idx in self.graph.node_indices() {
            if let Some(n) = self.graph.node_weight(idx) {
                let degree = self.graph.neighbors(idx).count();
                degree_map.insert(n.id.clone(), degree);
            }
        }

        let mut sorted: Vec<_> = degree_map.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1));
        sorted.into_iter().take(limit).collect()
    }
}

impl Default for GraphBuilder {
    fn default() -> Self {
        Self::new()
    }
}
