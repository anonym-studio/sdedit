// ウィンドウの位置・サイズの保存とマルチモニター環境での安全な復元（RL-13）
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE_NAME: &str = "window-state.json";
const MIN_WIDTH: u32 = 480;
const MIN_HEIGHT: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WindowBounds {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MonitorRect {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

pub(crate) fn load_bounds(dir: &Path) -> Option<WindowBounds> {
    let raw = fs::read_to_string(state_path(dir)).ok()?;
    let bounds: WindowBounds = serde_json::from_str(&raw).ok()?;
    if bounds.width < MIN_WIDTH || bounds.height < MIN_HEIGHT {
        return None;
    }
    Some(bounds)
}

pub(crate) fn save_bounds(dir: &Path, bounds: WindowBounds) -> Result<(), String> {
    if bounds.width < MIN_WIDTH || bounds.height < MIN_HEIGHT {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let json = serde_json::to_string(&bounds).map_err(|error| error.to_string())?;
    fs::write(state_path(dir), json).map_err(|error| error.to_string())
}

// 画面構成が変わっても表示範囲に収まるよう検証・クランプする
pub(crate) fn fit_to_monitors(
    saved: WindowBounds,
    monitors: &[MonitorRect],
) -> Option<WindowBounds> {
    if monitors.is_empty() {
        return None;
    }
    let width = saved.width.max(MIN_WIDTH);
    let height = saved.height.max(MIN_HEIGHT);
    let saved_right = saved.x.saturating_add(width as i32);
    let saved_bottom = saved.y.saturating_add(height as i32);

    let target = monitors.iter().find(|monitor| {
        let m_right = monitor.x.saturating_add(monitor.width as i32);
        let m_bottom = monitor.y.saturating_add(monitor.height as i32);
        let overlap_w = saved_right.min(m_right) - saved.x.max(monitor.x);
        let overlap_h = saved_bottom.min(m_bottom) - saved.y.max(monitor.y);
        overlap_w >= 100 && overlap_h >= 80
    })?;

    let clamped_w = width.min(target.width.max(MIN_WIDTH));
    let clamped_h = height.min(target.height.max(MIN_HEIGHT));
    let max_x = target
        .x
        .saturating_add(target.width.saturating_sub(clamped_w) as i32);
    let max_y = target
        .y
        .saturating_add(target.height.saturating_sub(clamped_h) as i32);
    Some(WindowBounds {
        x: saved.x.clamp(target.x, max_x.max(target.x)),
        y: saved.y.clamp(target.y, max_y.max(target.y)),
        width: clamped_w,
        height: clamped_h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_window_bounds_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let bounds = WindowBounds {
            x: 120,
            y: 80,
            width: 1280,
            height: 820,
        };
        save_bounds(dir.path(), bounds).unwrap();
        assert_eq!(load_bounds(dir.path()), Some(bounds));
    }

    #[test]
    fn fit_to_monitors_clamps_and_rejects_offscreen_bounds() {
        let primary = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // 画面内に十分重なる場合はモニター内に収める
        let fitted = fit_to_monitors(
            WindowBounds {
                x: 1500,
                y: 900,
                width: 1000,
                height: 600,
            },
            &[primary],
        )
        .unwrap();
        assert_eq!(fitted.x, 920);
        assert_eq!(fitted.y, 480);

        // 切断された外部モニター上の座標は None を返して既定位置へ戻す
        let offscreen = fit_to_monitors(
            WindowBounds {
                x: 2500,
                y: 100,
                width: 1000,
                height: 700,
            },
            &[primary],
        );
        assert_eq!(offscreen, None);
    }
}
