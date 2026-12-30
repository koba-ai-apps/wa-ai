//! 新しい会話の「プリセット」（よく使う選びの組み合わせ）の保存（`<置き場>\presets.json`）。
//! PC・AI・フォルダ・モデル・エフォート・権限を1つにまとめて名前なしで覚え、新しい会話の画面の「プリセット」メニューから1回で戻す。
//! 書き方は設定（`settings_store`）と同じ（一時ファイル → `sync_all` → `rename`）。読めない・壊れている時は無い物として動く。上限は `MAX_PRESETS` 件（古い物から捨てる）。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 覚えるプリセットの数の上限。
pub const MAX_PRESETS: usize = 8;

/// 選びの組み合わせ1つ。AI・権限は画面の名前（`AiKind::label`・`PermissionMode::label`）で持つ（サーバーの表が変わっても読める）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub pc_id: String,
    pub ai: String,
    pub folder: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: String,
}

impl Preset {
    /// メニューに出す名前（例: 「Claude opus ・ リポジトリ」）。
    pub fn title(&self) -> String {
        let folder = self.folder.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("");
        let model = self.model.as_deref().map(|m| format!(" {m}")).unwrap_or_default();
        format!("{}{model} ・ {folder}", self.ai)
    }
}

/// presets.json の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetFile {
    pub version: u32,
    pub presets: Vec<Preset>,
}

/// 本番の置き場（設定と同じフォルダの `presets.json`）。
pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("presets.json")
}

/// 読む。無い・壊れている時は空。形の違う1件だけは飛ばして、読めた物は残す。
pub fn load(path: &Path) -> Vec<Preset> {
    let Some(root) = crate::bad_file::read_object(path) else { return Vec::new() };
    let Some(serde_json::Value::Array(list)) = root.get("presets") else { return Vec::new() };
    let mut out: Vec<Preset> = list.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).filter(|p: &Preset| !p.folder.is_empty()).collect();
    out.truncate(MAX_PRESETS);
    out
}

/// 書く。
pub fn save(path: &Path, presets: &[Preset]) -> std::io::Result<()> {
    if crate::bad_file::blocked(path) {
        return Ok(()); // 起動の時に読めなかった＝上書きしない
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(&PresetFile { version: 1, presets: presets.to_vec() }).map_err(std::io::Error::other)?;
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&body)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(folder: &str) -> Preset {
        Preset { pc_id: "pc1".into(), ai: "Claude".into(), folder: folder.into(), model: Some("opus".into()), effort: Some("high".into()), permission: "毎回聞く".into() }
    }

    #[test]
    fn titles_show_the_ai_the_model_and_the_last_folder_name() {
        assert_eq!(p("C:/Users/x/own-tools").title(), "Claude opus ・ own-tools");
        let mut q = p("D:/加工/段取り表/");
        q.model = None;
        assert_eq!(q.title(), "Claude ・ 段取り表");
    }

    #[test]
    fn saves_and_loads_the_same_list_and_a_broken_file_is_empty_and_a_broken_entry_is_skipped() {
        let d = std::env::temp_dir().join(format!("tact-presets-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let path = d.join("presets.json");
        assert!(load(&path).is_empty());
        let list = vec![p("a"), p("b")];
        save(&path, &list).unwrap();
        assert_eq!(load(&path), list);
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::write(&path, r#"{"presets":[{"pc_id":"x","ai":"Claude","folder":"f","model":null,"effort":null,"permission":"毎回聞く"},{"nope":1},{"pc_id":"y","ai":"Codex","folder":"","model":null,"effort":null,"permission":"x"}]}"#.as_bytes()).unwrap();
        assert_eq!(load(&path).len(), 1, "形の違う物・フォルダの無い物は飛ばす");
        std::fs::write(&path, b"{ broken").unwrap();
        assert!(load(&path).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
