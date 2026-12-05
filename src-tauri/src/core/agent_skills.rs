//! A3: エージェント用スキル（wsctl-terminals）の安全なインストールと状態確認

use crate::core::paths::canonicalize;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const SKILL_NAME: &str = "wsctl-terminals";
pub const BUNDLED_SKILL_MD: &str = include_str!("../../../skills/wsctl-terminals/SKILL.md");

/// 以前の版に同梱していた SKILL.md の SHA-256 一覧（R4: 更新あり判定用）
const KNOWN_PREVIOUS_SKILL_HASHES: &[&str] = &[
    // v0.1.2 同梱版
    "dad6d26a8ab2658c243d253f798179d722ec388c4badd2663c52afd0dcf01903",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillInstallState {
    NotInstalled,
    UpToDate,
    Outdated,
    Modified,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillTargetInfo {
    pub id: &'static str,
    pub scope: &'static str,
    pub label_en: &'static str,
    pub label_ja: &'static str,
    pub target_path: PathBuf,
    pub state: SkillInstallState,
    pub existing_content: Option<String>,
    pub bundled_content: &'static str,
    pub reload_hint_en: &'static str,
    pub reload_hint_ja: &'static str,
}

struct TargetSpec {
    id: &'static str,
    scope: &'static str,
    label_en: &'static str,
    label_ja: &'static str,
    segments: &'static [&'static str],
    reload_hint_en: &'static str,
    reload_hint_ja: &'static str,
}

const TARGETS: &[TargetSpec] = &[
    TargetSpec {
        id: "workspace-claude",
        scope: "workspace",
        label_en: "Claude Code (Workspace: .claude/skills/)",
        label_ja: "Claude Code（ワークスペース: .claude/skills/）",
        segments: &[".claude", "skills", SKILL_NAME, "SKILL.md"],
        reload_hint_en: "Claude Code loads skills automatically, or run /reload-skills.",
        reload_hint_ja: "Claude Code は自動で読み込みます（反映されない場合は /reload-skills を実行）。",
    },
    TargetSpec {
        id: "workspace-agents",
        scope: "workspace",
        label_en: "Shared Agents (Workspace: .agents/skills/ — Codex, Gemini, Antigravity)",
        label_ja: "共通エージェント（ワークスペース: .agents/skills/ — Codex / Gemini / Antigravity）",
        segments: &[".agents", "skills", SKILL_NAME, "SKILL.md"],
        reload_hint_en: "Codex loads automatically (or restart); Gemini CLI and Antigravity use /skills reload.",
        reload_hint_ja: "Codex は自動反映（未反映時は再起動）、Gemini CLI と Antigravity は /skills reload を実行してください。",
    },
    TargetSpec {
        id: "user-claude",
        scope: "user",
        label_en: "Claude Code (User: ~/.claude/skills/)",
        label_ja: "Claude Code（利用者全体: ~/.claude/skills/）",
        segments: &[".claude", "skills", SKILL_NAME, "SKILL.md"],
        reload_hint_en: "Claude Code loads skills automatically, or run /reload-skills.",
        reload_hint_ja: "Claude Code は自動で読み込みます（反映されない場合は /reload-skills を実行）。",
    },
    TargetSpec {
        id: "user-agents",
        scope: "user",
        label_en: "Shared Agents (User: ~/.agents/skills/ — Codex, Gemini)",
        label_ja: "共通エージェント（利用者全体: ~/.agents/skills/ — Codex / Gemini）",
        segments: &[".agents", "skills", SKILL_NAME, "SKILL.md"],
        reload_hint_en: "Codex loads automatically (or restart); Gemini CLI uses /skills reload.",
        reload_hint_ja: "Codex は自動反映（未反映時は再起動）、Gemini CLI は /skills reload を実行してください。",
    },
    TargetSpec {
        id: "user-antigravity",
        scope: "user",
        label_en: "Antigravity CLI (User: ~/.gemini/config/skills/)",
        label_ja: "Antigravity CLI（利用者全体: ~/.gemini/config/skills/）",
        segments: &[".gemini", "config", "skills", SKILL_NAME, "SKILL.md"],
        reload_hint_en: "Run /skills reload in Antigravity CLI to apply the skill.",
        reload_hint_ja: "Antigravity CLI で /skills reload を実行して反映してください。",
    },
];

fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// 途中のディレクトリおよび対象ファイルにシンボリックリンクがないことを検証する
fn reject_symlinks(base: &Path, segments: &[&str]) -> Result<PathBuf, String> {
    let mut current = base.to_path_buf();
    for segment in segments {
        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "Refused to access symlink path: {}",
                    current.display()
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(current)
}

fn resolve_target<'a>(
    target_id: &str,
    workspace_root: Option<&Path>,
    home_dir: Option<&Path>,
) -> Result<(&'a TargetSpec, PathBuf), String> {
    let spec = TARGETS
        .iter()
        .find(|item| item.id == target_id)
        .ok_or_else(|| format!("Unknown skill target: {target_id}"))?;
    let base = match spec.scope {
        "workspace" => workspace_root
            .ok_or_else(|| {
                "Open a workspace folder first to install a workspace skill.".to_owned()
            })?
            .to_path_buf(),
        "user" => home_dir
            .ok_or_else(|| "Could not determine the user home directory.".to_owned())?
            .to_path_buf(),
        _ => return Err("Unsupported skill scope.".into()),
    };
    Ok((spec, base))
}

fn classify_skill_state(
    existing: &str,
    bundled: &str,
    previous_hashes: &[&str],
) -> SkillInstallState {
    let existing_hash = sha256_hex(existing);
    if existing_hash == sha256_hex(bundled) {
        SkillInstallState::UpToDate
    } else if previous_hashes.iter().any(|hash| *hash == existing_hash) {
        SkillInstallState::Outdated
    } else {
        SkillInstallState::Modified
    }
}

fn inspect_target(spec: &TargetSpec, base: &Path) -> Result<SkillTargetInfo, String> {
    let target_path = reject_symlinks(base, spec.segments)?;
    let (state, existing_content) = match fs::read_to_string(&target_path) {
        Ok(content) => {
            let state =
                classify_skill_state(&content, BUNDLED_SKILL_MD, KNOWN_PREVIOUS_SKILL_HASHES);
            (state, Some(content))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (SkillInstallState::NotInstalled, None)
        }
        Err(error) => return Err(error.to_string()),
    };
    Ok(SkillTargetInfo {
        id: spec.id,
        scope: spec.scope,
        label_en: spec.label_en,
        label_ja: spec.label_ja,
        target_path,
        state,
        existing_content,
        bundled_content: BUNDLED_SKILL_MD,
        reload_hint_en: spec.reload_hint_en,
        reload_hint_ja: spec.reload_hint_ja,
    })
}

pub fn list_status(workspace_root: Option<&Path>, home_dir: Option<&Path>) -> Vec<SkillTargetInfo> {
    let mut results = Vec::new();
    for spec in TARGETS {
        let base = match spec.scope {
            "workspace" => workspace_root,
            "user" => home_dir,
            _ => None,
        };
        let Some(base) = base else { continue };
        if let Ok(info) = inspect_target(spec, base) {
            results.push(info);
        }
    }
    results
}

pub fn target_status(
    target_id: &str,
    workspace_root: Option<&Path>,
    home_dir: Option<&Path>,
) -> Result<SkillTargetInfo, String> {
    let (spec, base) = resolve_target(target_id, workspace_root, home_dir)?;
    inspect_target(spec, &base)
}

pub fn install(
    target_id: &str,
    workspace_root: Option<&Path>,
    home_dir: Option<&Path>,
    allow_overwrite_modified: bool,
) -> Result<SkillTargetInfo, String> {
    let (spec, base) = resolve_target(target_id, workspace_root, home_dir)?;
    let current = inspect_target(spec, &base)?;
    if current.state == SkillInstallState::Modified && !allow_overwrite_modified {
        return Err(
            "Existing skill file has been modified by the user. Confirm before overwriting.".into(),
        );
    }

    let parent = current
        .target_path
        .parent()
        .ok_or_else(|| "Invalid skill target path.".to_owned())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;

    // ディレクトリ作成後にもシンボリックリンクとルート配下であることを再検証する
    let target_path = reject_symlinks(&base, spec.segments)?;
    let canonical_base = canonicalize(&base).map_err(|error| error.to_string())?;
    let canonical_parent = canonicalize(parent).map_err(|error| error.to_string())?;
    if !canonical_parent.starts_with(&canonical_base) {
        return Err("Resolved skill directory escapes its allowed root.".into());
    }

    // 同一ディレクトリの一時ファイルから原子的に置き換える
    let mut temp =
        tempfile::NamedTempFile::new_in(&canonical_parent).map_err(|error| error.to_string())?;
    temp.write_all(BUNDLED_SKILL_MD.as_bytes())
        .map_err(|error| error.to_string())?;
    temp.flush().map_err(|error| error.to_string())?;
    temp.persist(&target_path)
        .map_err(|error| error.error.to_string())?;

    inspect_target(spec, &base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_skill_to_workspace_and_user_targets_and_detects_modifications() {
        let ws = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let ws_root = canonicalize(ws.path()).unwrap();
        let home_root = canonicalize(home.path()).unwrap();

        let initial = list_status(Some(&ws_root), Some(&home_root));
        assert_eq!(initial.len(), 5);
        assert!(initial
            .iter()
            .all(|item| item.state == SkillInstallState::NotInstalled));

        let installed =
            install("workspace-claude", Some(&ws_root), Some(&home_root), false).unwrap();
        assert_eq!(installed.state, SkillInstallState::UpToDate);
        assert_eq!(
            fs::read_to_string(&installed.target_path).unwrap(),
            BUNDLED_SKILL_MD
        );

        // 利用者が変更した場合は allow_overwrite_modified=false では上書き拒否される
        fs::write(&installed.target_path, "custom user edits\n").unwrap();
        let modified = target_status("workspace-claude", Some(&ws_root), Some(&home_root)).unwrap();
        assert_eq!(modified.state, SkillInstallState::Modified);
        assert!(install("workspace-claude", Some(&ws_root), Some(&home_root), false).is_err());

        // 明示承認があれば上書きできる
        let overwritten =
            install("workspace-claude", Some(&ws_root), Some(&home_root), true).unwrap();
        assert_eq!(overwritten.state, SkillInstallState::UpToDate);

        // 利用者全体ターゲット（差し替えた一時ホーム）へもインストールできる
        let user_installed =
            install("user-antigravity", Some(&ws_root), Some(&home_root), false).unwrap();
        assert_eq!(user_installed.state, SkillInstallState::UpToDate);
        assert!(user_installed
            .target_path
            .starts_with(home_root.join(".gemini/config/skills")));

        // 不正なターゲット ID は拒否
        assert!(install("../evil", Some(&ws_root), Some(&home_root), true).is_err());
    }

    #[test]
    fn classifies_up_to_date_outdated_and_modified_skills() {
        let old_content = "# old bundled skill\n";
        let old_hash = sha256_hex(old_content);
        let new_content = "# new bundled skill\n";
        let known = [old_hash.as_str()];

        assert_eq!(
            classify_skill_state(new_content, new_content, &known),
            SkillInstallState::UpToDate
        );
        assert_eq!(
            classify_skill_state(old_content, new_content, &known),
            SkillInstallState::Outdated
        );
        assert_eq!(
            classify_skill_state("# user custom edits\n", new_content, &known),
            SkillInstallState::Modified
        );
    }

    #[test]
    fn the_skill_bundled_with_v0_1_3_is_offered_as_an_update() {
        // v0.1.2 と v0.1.3 の同梱内容
        let released = "dad6d26a8ab2658c243d253f798179d722ec388c4badd2663c52afd0dcf01903";
        assert!(KNOWN_PREVIOUS_SKILL_HASHES.contains(&released));
        assert_ne!(sha256_hex(BUNDLED_SKILL_MD), released);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_segments_during_skill_installation() {
        let ws = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let ws_root = canonicalize(ws.path()).unwrap();
        std::os::unix::fs::symlink(outside.path(), ws_root.join(".claude")).unwrap();

        assert!(install("workspace-claude", Some(&ws_root), None, true).is_err());
        assert!(!outside
            .path()
            .join("skills/wsctl-terminals/SKILL.md")
            .exists());
    }
}
