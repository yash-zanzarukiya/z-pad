use crate::atomic::atomic_write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use zpad_core::{BinEntry, KeymapConfig, Settings, StorageError, Tab, TabId, TabsIndex};

pub const DISCARDED_EXPIRY_DAYS: u64 = 3;
const DAY_MS: u64 = 86_400_000;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub enum LoadedTabsIndex {
    Clean(TabsIndex),
    Corrupt {
        index: TabsIndex,
        backup_path: PathBuf,
    },
}

/// Manages Z Pad's own persistent data under `z-pad-gpui` (release) or `z-pad-gpui-dev` (debug).
#[derive(Debug, Clone)]
pub struct AppStore {
    base_dir: PathBuf,
}

impl AppStore {
    pub fn default_location() -> Result<Self, StorageError> {
        let dir_name = if cfg!(debug_assertions) {
            "z-pad-gpui-dev"
        } else {
            "z-pad-gpui"
        };
        let root = dirs::data_dir().ok_or_else(|| StorageError::Io {
            path: PathBuf::from(dir_name),
            reason: "could not resolve OS app data directory".to_string(),
        })?;
        let store = Self {
            base_dir: root.join(dir_name),
        };
        store.ensure_dirs()?;
        Ok(store)
    }

    pub fn at(base_dir: PathBuf) -> Result<Self, StorageError> {
        let store = Self { base_dir };
        store.ensure_dirs()?;
        Ok(store)
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    fn tabs_index_path(&self) -> PathBuf {
        self.base_dir.join("tabs.json")
    }

    fn tabs_dir(&self) -> PathBuf {
        self.base_dir.join("tabs")
    }

    pub fn tab_content_path(&self, id: TabId) -> PathBuf {
        self.tabs_dir().join(format!("{id}.md"))
    }

    fn bin_dir(&self) -> PathBuf {
        self.base_dir.join("bin")
    }

    fn bin_entry_path(&self, id: TabId) -> PathBuf {
        self.bin_dir().join(format!("{id}.json"))
    }

    pub fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    pub fn keymap_path(&self) -> PathBuf {
        self.base_dir.join("keymap.json")
    }

    fn ensure_dirs(&self) -> Result<(), StorageError> {
        for sub in [self.tabs_dir(), self.bin_dir()] {
            std::fs::create_dir_all(&sub).map_err(|e| StorageError::Io {
                path: sub,
                reason: e.to_string(),
            })?;
        }
        Ok(())
    }

    pub fn load_tabs_index(&self) -> LoadedTabsIndex {
        let path = self.tabs_index_path();
        if !path.exists() {
            return LoadedTabsIndex::Clean(TabsIndex::default());
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return LoadedTabsIndex::Clean(TabsIndex::default());
        };
        match serde_json::from_str::<TabsIndex>(&raw) {
            Ok(index) => LoadedTabsIndex::Clean(index),
            Err(_) => {
                let backup = self
                    .base_dir
                    .join(format!("tabs.json.corrupt-{}", now_ms()));
                let _ = std::fs::rename(&path, &backup);
                LoadedTabsIndex::Corrupt {
                    index: TabsIndex::default(),
                    backup_path: backup,
                }
            }
        }
    }

    pub fn save_tabs_index(&self, index: &TabsIndex) -> Result<(), StorageError> {
        let json = serde_json::to_vec_pretty(index)
            .map_err(|e| StorageError::Serialize(e.to_string()))?;
        atomic_write(&self.tabs_index_path(), &json).map_err(|e| StorageError::Io {
            path: self.tabs_index_path(),
            reason: e.to_string(),
        })
    }

    pub fn load_tab_content(&self, id: TabId) -> String {
        let path = self.tab_content_path(id);
        std::fs::read_to_string(path).unwrap_or_default()
    }

    pub fn save_tab_content(&self, id: TabId, content: &str) -> Result<(), StorageError> {
        let path = self.tab_content_path(id);
        atomic_write(&path, content.as_bytes()).map_err(|e| StorageError::Io {
            path,
            reason: e.to_string(),
        })
    }

    pub fn delete_tab_content(&self, id: TabId) -> Result<(), StorageError> {
        let path = self.tab_content_path(id);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| StorageError::Io {
                path,
                reason: e.to_string(),
            })?;
        }
        Ok(())
    }

    pub fn save_to_bin(&self, tab: &Tab) -> Result<(), StorageError> {
        let entry = BinEntry {
            id: tab.meta.id,
            title: tab.meta.title.clone(),
            content: tab.content.clone(),
            view_mode: tab.meta.view_mode,
            tags: tab.meta.tags.clone(),
            removed_at: now_ms(),
            original_created_at: tab.meta.created_at,
        };
        let path = self.bin_entry_path(tab.meta.id);
        let json = serde_json::to_vec_pretty(&entry)
            .map_err(|e| StorageError::Serialize(e.to_string()))?;
        atomic_write(&path, &json).map_err(|e| StorageError::Io {
            path,
            reason: e.to_string(),
        })
    }

    pub fn load_bin_entries(&self) -> Vec<BinEntry> {
        let Ok(read_dir) = std::fs::read_dir(self.bin_dir()) else {
            return Vec::new();
        };
        let mut entries: Vec<BinEntry> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    return None;
                }
                let raw = std::fs::read_to_string(path).ok()?;
                serde_json::from_str::<BinEntry>(&raw).ok()
            })
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.removed_at));
        entries
    }

    pub fn delete_bin_entry(&self, id: TabId) -> Result<(), StorageError> {
        let path = self.bin_entry_path(id);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| StorageError::Io {
                path,
                reason: e.to_string(),
            })?;
        }
        Ok(())
    }

    pub fn clean_expired_bin(&self, current_ms: u64) -> usize {
        let max_age = DISCARDED_EXPIRY_DAYS * DAY_MS;
        let mut removed = 0usize;
        for entry in self.load_bin_entries() {
            if current_ms.saturating_sub(entry.removed_at) > max_age
                && self.delete_bin_entry(entry.id).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }

    pub fn load_settings(&self) -> Settings {
        let path = self.settings_path();
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        let path = self.settings_path();
        let json = serde_json::to_vec_pretty(settings)
            .map_err(|e| StorageError::Serialize(e.to_string()))?;
        atomic_write(&path, &json).map_err(|e| StorageError::Io {
            path,
            reason: e.to_string(),
        })
    }

    pub fn load_keymap(&self) -> KeymapConfig {
        let path = self.keymap_path();
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }
}

/// Single serialized owner for `settings.json` so concurrent updates never clobber each other.
pub struct SettingsStore {
    store: AppStore,
    state: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(store: AppStore) -> Self {
        let settings = store.load_settings();
        Self {
            store,
            state: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn update<F>(&self, f: F) -> Result<Settings, StorageError>
    where
        F: FnOnce(&mut Settings),
    {
        let mut guard = self.state.lock().map_err(|_| {
            StorageError::Serialize("settings mutex poisoned".to_string())
        })?;
        f(&mut guard);
        guard.clamp_font_size();
        self.store.save_settings(&guard)?;
        Ok(guard.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zpad_core::TabMeta;

    fn temp_store(label: &str) -> AppStore {
        let path = std::env::temp_dir().join(format!(
            "zpad-store-{label}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_dir_all(&path);
        AppStore::at(path).unwrap()
    }

    #[test]
    fn corrupt_tabs_index_is_backed_up_and_reported() {
        let store = temp_store("corrupt");
        std::fs::write(store.tabs_index_path(), "{not valid json").unwrap();
        match store.load_tabs_index() {
            LoadedTabsIndex::Corrupt { index, backup_path } => {
                assert!(index.tabs.is_empty());
                assert!(backup_path.exists());
            }
            LoadedTabsIndex::Clean(_) => panic!("expected Corrupt result"),
        }
        let _ = std::fs::remove_dir_all(store.base_dir());
    }

    #[test]
    fn bin_saves_and_expires_after_three_days() {
        let store = temp_store("bin");
        let meta = TabMeta::new_internal(100);
        let tab = Tab {
            meta: meta.clone(),
            content: "deleted note".into(),
            pristine_content: None,
            conflict: false,
        };
        store.save_to_bin(&tab).unwrap();
        assert_eq!(store.load_bin_entries().len(), 1);
        let future = now_ms() + (DISCARDED_EXPIRY_DAYS + 1) * DAY_MS;
        assert_eq!(store.clean_expired_bin(future), 1);
        assert!(store.load_bin_entries().is_empty());
        let _ = std::fs::remove_dir_all(store.base_dir());
    }

    #[test]
    fn settings_store_serializes_updates_without_lost_fields() {
        let store = temp_store("settings");
        let settings = SettingsStore::load(store.clone());
        settings.update(|s| s.font_size = 18.0).unwrap();
        settings.update(|s| s.soft_wrap = false).unwrap();
        let reloaded = store.load_settings();
        assert_eq!(reloaded.font_size, 18.0);
        assert!(!reloaded.soft_wrap);
        let _ = std::fs::remove_dir_all(store.base_dir());
    }
}
