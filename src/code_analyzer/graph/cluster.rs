use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Cluster {
    pub id: usize,
    pub members: Vec<String>,
    pub cohesion: f64,
}

pub struct CommunityDetector;

impl CommunityDetector {
    pub fn detect(
        graph: &DiGraph<super::build::GraphNode, super::build::GraphEdge>,
        _min_cohesion: f64,
    ) -> Vec<Cluster> {
        let n = graph.node_count();
        if n == 0 {
            return Vec::new();
        }

        let indices: Vec<NodeIndex> = graph.node_indices().collect();
        let node_id_to_idx: HashMap<NodeIndex, usize> = indices
            .iter()
            .enumerate()
            .map(|(i, idx)| (*idx, i))
            .collect();

        let mut community: Vec<usize> = (0..n).collect();
        let mut m: f64 = 0.0;
        let mut k: Vec<f64> = vec![0.0; n];

        for edge in graph.edge_indices() {
            if let Some((a, b)) = graph.edge_endpoints(edge) {
                let a_idx = *node_id_to_idx.get(&a).unwrap();
                let b_idx = *node_id_to_idx.get(&b).unwrap();
                k[a_idx] += 1.0;
                k[b_idx] += 1.0;
                m += 1.0;
            }
        }

        let m2 = m * 2.0;

        let mut improved = true;
        let mut iterations = 0;
        let max_iterations = 100;

        while improved && iterations < max_iterations {
            improved = false;
            iterations += 1;

            for node in 0..n {
                let current_comm = community[node];
                let node_idx = indices[node];

                let mut neighbors_communities: Vec<usize> = Vec::new();
                for edge in graph.edge_indices() {
                    if let Some((a, b)) = graph.edge_endpoints(edge) {
                        if a == node_idx {
                            let neighbor_comm = community[*node_id_to_idx.get(&b).unwrap()];
                            if neighbor_comm != current_comm
                                && !neighbors_communities.contains(&neighbor_comm)
                            {
                                neighbors_communities.push(neighbor_comm);
                            }
                        } else if b == node_idx {
                            let neighbor_comm = community[*node_id_to_idx.get(&a).unwrap()];
                            if neighbor_comm != current_comm
                                && !neighbors_communities.contains(&neighbor_comm)
                            {
                                neighbors_communities.push(neighbor_comm);
                            }
                        }
                    }
                }

                let mut best_comm = current_comm;
                let mut best_gain = 0.0;
                let ki = k[node];

                for &neighbor_comm in &neighbors_communities {
                    let mut sum_in_to_neighbor = 0.0;
                    let mut sum_tot_to_neighbor = 0.0;

                    for edge in graph.edge_indices() {
                        if let Some((a, b)) = graph.edge_endpoints(edge) {
                            let a_idx = *node_id_to_idx.get(&a).unwrap();
                            let b_idx = *node_id_to_idx.get(&b).unwrap();
                            let comm_a = community[a_idx];
                            let comm_b = community[b_idx];

                            if comm_a == neighbor_comm || comm_b == neighbor_comm {
                                sum_tot_to_neighbor += 1.0;
                            }
                            if comm_a == neighbor_comm && comm_b == neighbor_comm {
                                sum_in_to_neighbor += 1.0;
                            }
                        }
                    }

                    let gain = if m2 > 0.0 {
                        (sum_in_to_neighbor - (ki * sum_tot_to_neighbor) / m2) / m2
                    } else {
                        0.0
                    };

                    if gain > best_gain {
                        best_gain = gain;
                        best_comm = neighbor_comm;
                    }
                }

                if best_comm != current_comm {
                    community[node] = best_comm;
                    improved = true;
                }
            }
        }

        let mut community_groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for (node_idx, comm_id) in community.iter().enumerate() {
            community_groups
                .entry(*comm_id)
                .or_insert_with(Vec::new)
                .push(node_idx);
        }

        fn calculate_cohesion(
            graph: &DiGraph<super::build::GraphNode, super::build::GraphEdge>,
            node_id_to_idx: &HashMap<NodeIndex, usize>,
            indices: &[NodeIndex],
            members: &[usize],
        ) -> f64 {
            if members.len() <= 1 {
                return 1.0;
            }

            let n = members.len();
            let max_possible_edges = (n * (n - 1)) as f64;

            let mut internal_edges = 0.0;

            for edge in graph.edge_indices() {
                if let Some((a, b)) = graph.edge_endpoints(edge) {
                    let a_idx = *node_id_to_idx.get(&a).unwrap();
                    let b_idx = *node_id_to_idx.get(&b).unwrap();
                    if members.contains(&a_idx) && members.contains(&b_idx) {
                        internal_edges += 1.0;
                    }
                }
            }

            if max_possible_edges <= 0.0 {
                return 1.0;
            }

            internal_edges / max_possible_edges
        }

        let indices_clone = indices.clone();
        let node_id_to_idx_clone = node_id_to_idx.clone();

        let mut clusters: Vec<Cluster> = community_groups
            .into_iter()
            .map(|(comm_id, members)| {
                let cohesion =
                    calculate_cohesion(graph, &node_id_to_idx_clone, &indices_clone, &members);
                let member_labels: Vec<String> = members
                    .iter()
                    .map(|&idx| {
                        if let Some(node) = graph.node_weight(indices_clone[idx]) {
                            if node.label.is_empty() {
                                node.id.clone()
                            } else {
                                node.label.clone()
                            }
                        } else {
                            format!("node_{}", idx)
                        }
                    })
                    .collect();

                Cluster {
                    id: comm_id,
                    members: member_labels,
                    cohesion,
                }
            })
            .collect();

        clusters.sort_by(|a, b| {
            b.members.len().cmp(&a.members.len()).then_with(|| {
                b.cohesion
                    .partial_cmp(&a.cohesion)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });

        for (i, cluster) in clusters.iter_mut().enumerate() {
            cluster.id = i;
        }

        clusters
    }
}
