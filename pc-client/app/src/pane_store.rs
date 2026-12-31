//! 真ん中の枠の並びの保存（`<置き場>\panes.json`）。再起動しても、どの会話をどの枠に開いていたか・境目の位置・フォーカスの枠が戻る。
//!
//! - 書くのは設定（`settings_store`）と同じ「書いてから入れ替え」（一時ファイル → `sync_all` → `rename`）。読めない・壊れている時は無い物として動く（枠1枚の既定）。
//! - 中身は会話の id（サーバーの番号）と比だけ。会話の字・鍵・パスワードは入れない。

use crate::winpos::PRect;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// panes.json の中身。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneFile {
    pub version: u32,
    /// 枠の並び（左から右・4枚は左上・右上・左下・右下の順）。各枠の会話の id（空の枠は null）。
    pub panes: Vec<Option<String>>,
    /// フォーカスの枠の番（0 始まり）。
    pub focus: usize,
    /// 横の比（列ごと・足すと 1）。
    pub cols: Vec<f32>,
    /// 2×2 の時の上の段の高さの比。
    pub row: f32,
    /// Wa-Ai のウィンドウの外へ出した会話のウィンドウ（前の版が書いた物には無い＝無い物として動く）。
    pub floats: Vec<FloatFile>,
    /// 画面共有の別のウィンドウの大きさと場所（開いたままにはしない・次に開く時に使う）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_window: Option<ScreenWindowFile>,
    /// 右の欄の幅（点・`panes` と同じ並び）。無い・読めない値は None（既定の幅）。
    #[serde(deserialize_with = "widths")]
    pub side_widths: Vec<Option<f32>>,
    /// 「リモート」のウィンドウの覚え（前に見ていた PC・「見る」を選んだ PC）。
    #[serde(deserialize_with = "remote", skip_serializing_if = "is_no_remote")]
    pub remote: RemoteFile,
}

/// 「リモート」のウィンドウの覚え（PC の id だけ）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteFile {
    /// 最後に映した PC。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_pc: Option<String>,
    /// 最後に「見る」を選んだ PC（ここに無い PC は、選ぶと「操作する」で始まる）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub view_only: Vec<String>,
}

fn is_no_remote(r: &RemoteFile) -> bool {
    *r == RemoteFile::default()
}

/// 読めない覚えは無い物（枠の並びまで捨てない）。
fn remote<'de, D: serde::Deserializer<'de>>(d: D) -> Result<RemoteFile, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// 数でない値は None（幅の書き損じで枠の並びまで捨てない）。
fn width<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_f64().map(|n| n as f32))
}

fn widths<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Option<f32>>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_array().map_or_else(Vec::new, |a| a.iter().map(|x| x.as_f64().map(|n| n as f32)).collect()))
}

/// 画面共有の別のウィンドウの覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenWindowFile {
    /// 最大化していない時の外形（物理ピクセル・仮想デスクトップの座標）。
    pub rect: PRect,
    /// そのモニターの拡大率（％）。
    pub scale: u32,
    pub maximized: bool,
}

/// 外へ出したウィンドウ 1 枚（会話・位置・大きさ・そのモニターの拡大率）。位置が今のモニターに見えなければ、戻す時に見える所へ寄せる（`winpos::restore_rect`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FloatFile {
    pub sid: String,
    /// ウィンドウの外形（物理ピクセル・仮想デスクトップの座標）。
    pub rect: PRect,
    /// ウィンドウがあったモニターの拡大率（％・96 DPI が 100）。
    pub scale: u32,
    /// このウィンドウの右の欄の幅（点）。
    #[serde(deserialize_with = "width", skip_serializing_if = "Option::is_none")]
    pub side_w: Option<f32>,
}

/// 本番の置き場（設定と同じフォルダの `panes.json`）。
pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("panes.json")
}

/// 読む。無い・壊れている時は None（起動を止めない・枠1枚の既定で動く）。
pub fn load(path: &Path) -> Option<PaneFile> {
    let f: PaneFile = crate::bad_file::read(path, |b| serde_json::from_slice(b).ok())?;
    (!f.panes.is_empty()).then_some(f)
}

/// 書く（同じフォルダの一時ファイルへ書き、`sync_all` でディスクへ出してから入れ替える）。
pub fn save(path: &Path, f: &PaneFile) -> std::io::Result<()> {
    if crate::bad_file::blocked(path) {
        return Ok(()); // 起動の時に読めなかった＝上書きしない
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(f).map_err(std::io::Error::other)?;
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

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-panes-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        d.join("panes.json")
    }

    #[test]
    fn saves_and_loads_the_same_thing_and_leaves_no_temp_file() {
        let p = tmp("roundtrip");
        let f = PaneFile { version: 1, panes: vec![Some("a".into()), None, Some("c".into())], focus: 2, cols: vec![0.25, 0.25, 0.5], row: 0.5, floats: vec![FloatFile { sid: "z".into(), rect: PRect::new(10, 20, 910, 720), scale: 150, side_w: Some(512.5) }], screen_window: Some(ScreenWindowFile { rect: PRect::new(30, 40, 1230, 840), scale: 125, maximized: true }), side_widths: vec![Some(640.0), None, Some(300.25)], remote: RemoteFile { last_pc: Some("pc-b".into()), view_only: vec!["pc-c".into()] } };
        save(&p, &f).unwrap();
        assert_eq!(load(&p), Some(f));
        // 前の版が書いた物（画面共有のウィンドウの覚えが無い）も読める
        std::fs::write(&p, br#"{"version":1,"panes":["a"],"focus":0,"cols":[1.0],"row":0.5,"floats":[]}"#).unwrap();
        assert_eq!(load(&p).map(|f| (f.screen_window, f.remote)), Some((None, RemoteFile::default())));
        // 「リモート」の覚えの書き損じは、覚えだけ捨てて枠の並びは読む
        std::fs::write(&p, br#"{"version":1,"panes":["a","b"],"remote":{"last_pc":7}}"#).unwrap();
        assert_eq!(load(&p).map(|f| (f.panes.len(), f.remote)), Some((2, RemoteFile::default())));
        // 幅の書き損じは、その値だけ捨てて枠の並びは読む
        std::fs::write(&p, br#"{"version":1,"panes":["a","b"],"side_widths":["wide",500],"floats":[{"sid":"z","side_w":null}]}"#).unwrap();
        assert_eq!(load(&p).map(|f| (f.panes.len(), f.side_widths, f.floats[0].side_w)), Some((2, vec![None, Some(500.0)], None)));
        std::fs::write(&p, br#"{"version":1,"panes":["a"],"side_widths":"x"}"#).unwrap();
        assert_eq!(load(&p).map(|f| (f.panes.len(), f.side_widths)), Some((1, vec![])));
        assert!(!p.with_extension("json.tmp").exists(), "入れ替えが済めば一時ファイルは残らない");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_missing_or_broken_or_empty_file_is_no_layout() {
        let p = tmp("broken");
        assert_eq!(load(&p), None);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert_eq!(load(&p), None);
        std::fs::write(&p, br#"{"version":1,"panes":[]}"#).unwrap();
        assert_eq!(load(&p), None, "枠が0枚の物は使わない");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
