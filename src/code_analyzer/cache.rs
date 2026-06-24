use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub hash: String,
    pub mtime: u64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub entries: HashMap<String, CacheEntry>,
}

pub struct Cache {
    cache_dir: PathBuf,
    manifest_path: PathBuf,
}

impl Cache {
    pub fn new(cache_dir: PathBuf) -> std::io::Result<Self> {
        let manifest_path = cache_dir.join("manifest.json");
        Ok(Self {
            cache_dir,
            manifest_path,
        })
    }

    pub fn load_manifest(&self) -> Manifest {
        if let Ok(content) = fs::read_to_string(&self.manifest_path) {
            serde_json::from_str(&content).unwrap_or_else(|_| Manifest {
                entries: HashMap::new(),
            })
        } else {
            Manifest {
                entries: HashMap::new(),
            }
        }
    }

    pub fn save_manifest(&self, manifest: &Manifest) -> std::io::Result<()> {
        fs::create_dir_all(&self.cache_dir)?;
        let content = serde_json::to_string_pretty(manifest)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.manifest_path, content)
    }

    pub fn file_hash(path: &Path) -> std::io::Result<String> {
        let content = fs::read(path)?;
        let mut hasher = Sha256::new();
        hasher.update(&content);
        Ok(format!("{:x}", hasher.finalize()))
    }

    pub fn needs_update(&self, file_path: &Path) -> bool {
        let manifest = self.load_manifest();
        let key = file_path.to_string_lossy().to_string();

        let metadata = match fs::metadata(file_path) {
            Ok(m) => m,
            Err(_) => return true,
        };

        let mtime = metadata
            .modified()
            .map(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            })
            .unwrap_or(0);

        let current_hash = match Self::file_hash(file_path) {
            Ok(h) => h,
            Err(_) => return true,
        };

        match manifest.entries.get(&key) {
            Some(entry) => entry.hash != current_hash || entry.mtime != mtime,
            None => true,
        }
    }

    pub fn update_entry(&self, file_path: &Path) -> std::io::Result<()> {
        let mut manifest = self.load_manifest();

        let metadata = fs::metadata(file_path)?;
        let mtime = metadata
            .modified()
            .map(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            })
            .unwrap_or(0);

        let hash = Self::file_hash(file_path)?;
        let key = file_path.to_string_lossy().to_string();

        manifest.entries.insert(
            key,
            CacheEntry {
                hash,
                mtime,
                path: file_path.to_string_lossy().to_string(),
            },
        );

        self.save_manifest(&manifest)
    }

    pub fn get_changed_files<'a>(&self, files: &'a [PathBuf]) -> Vec<&'a PathBuf> {
        files.iter().filter(|f| self.needs_update(f)).collect()
    }

    pub fn clear(&self) -> std::io::Result<()> {
        let mut manifest = self.load_manifest();
        manifest.entries.clear();
        self.save_manifest(&manifest)
    }
}
