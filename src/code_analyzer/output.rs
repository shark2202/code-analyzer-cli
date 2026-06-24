use super::detect::{self, DiscoveredFile};
use super::extract::{self, ExtractionResult};
use super::graph::{Cluster, CommunityDetector, GraphBuilder};
use super::{AnalysisOutput, Calls, Definitions, Imports, Meta, Stats, Structure};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Analyzer {
    files: Vec<DiscoveredFile>,
    extractions: HashMap<String, ExtractionResult>,
    graph: GraphBuilder,
}

impl Analyzer {
    pub fn new(files: Vec<DiscoveredFile>) -> Self {
        Self {
            files,
            extractions: HashMap::new(),
            graph: GraphBuilder::new(),
        }
    }

    pub fn analyze(&mut self) {
        self.extractions = extract::extract_all(&self.files);

        let mut node_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

        for (_file_key, result) in &self.extractions {
            for func in &result.functions {
                let node_id = format!("{}:{}", func.file, func.name);
                node_ids.insert(node_id.clone());
                self.graph.add_node(
                    &node_id,
                    &func.name,
                    "function",
                    &func.file,
                    Some(func.line),
                );
            }

            for class in &result.classes {
                if class.name.starts_with("impl@") {
                    continue;
                }
                let node_id = format!("{}:{}", class.file, class.name);
                node_ids.insert(node_id.clone());
                self.graph.add_node(
                    &node_id,
                    &class.name,
                    "class",
                    &class.file,
                    Some(class.line),
                );
            }
        }

        for (_file_key, result) in &self.extractions {
            for call in &result.calls {
                if node_ids.contains(&call.from) && node_ids.contains(&call.to) {
                    self.graph.add_edge(&call.from, &call.to, &call.edge_type);
                }
            }
        }
    }

    pub fn build_output(&self, path: &Path, incremental: bool) -> AnalysisOutput {
        let languages: Vec<String> = self
            .files
            .iter()
            .map(|f| f.language.clone())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let (dirs, file_infos) = detect::get_directory_structure(&self.files);

        let mut all_functions = Vec::new();
        let mut all_classes = Vec::new();
        let mut all_calls = Vec::new();
        let mut all_imports = Vec::new();

        for result in self.extractions.values() {
            all_functions.extend(result.functions.clone());
            all_classes.extend(result.classes.clone());
            all_calls.extend(result.calls.clone());
            all_imports.extend(result.imports.clone());
        }

        let clusters = CommunityDetector::detect(self.graph.graph(), 0.3);

        let stats = detect::count_stats(&self.files);
        let mut final_stats = stats;
        final_stats.total_functions = all_functions.len();
        final_stats.total_classes = all_classes
            .iter()
            .filter(|c| !c.name.starts_with("impl@"))
            .count();

        AnalysisOutput {
            schema_version: "1.0".to_string(),
            meta: Meta {
                path: path.to_string_lossy().to_string(),
                timestamp: timestamp.to_string(),
                languages,
                incremental,
            },
            structure: Some(Structure {
                files: file_infos,
                directories: dirs,
            }),
            definitions: Some(Definitions {
                functions: all_functions,
                classes: all_classes,
            }),
            calls: Some(Calls { edges: all_calls }),
            imports: Some(Imports { edges: all_imports }),
            clusters: if clusters.is_empty() {
                None
            } else {
                Some(clusters)
            },
            stats: Some(final_stats),
        }
    }

    pub fn to_json(&self, path: &Path, incremental: bool) -> Result<String, serde_json::Error> {
        let output = self.build_output(path, incremental);
        serde_json::to_string_pretty(&output)
    }

    pub fn to_file(
        &self,
        path: &Path,
        output_path: &Path,
        incremental: bool,
    ) -> std::io::Result<()> {
        let json = self
            .to_json(path, incremental)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        std::fs::write(output_path, json)
    }
}
