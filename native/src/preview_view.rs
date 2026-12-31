//! Markdown と画像のプレビュー（PV1）。外部の内容は読み込まない。

use std::hash::{Hash as _, Hasher as _};
use std::path::{Component, Path, PathBuf};

use gpui::prelude::*;
use gpui::{
    div, img, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, ImageSource,
    ListOffset, ObjectFit, SharedString, Window,
};
use gpui_kit::component::{
    dock::{BasePanel, Panel, PanelEvent},
    text::{TextView, TextViewState},
};
use sdedit_core::files;

use crate::i18n::tr;
use crate::theme;

pub const IMAGE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif"];

/// GPUI が読めない AVIF は、macOS の `sips` で PNG にして表示する。
fn converted(path: &Path) -> Result<PathBuf, String> {
    let avif = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("avif"));
    if !avif {
        return Ok(path.to_path_buf());
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (
        path,
        path.metadata().and_then(|found| found.modified()).ok(),
    )
        .hash(&mut hasher);
    let out = std::env::temp_dir().join(format!("sdedit-preview-{:x}.png", hasher.finish()));
    if !out.is_file() {
        let done = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(path)
            .arg("--out")
            .arg(&out)
            .output()
            .map_err(|error| error.to_string())?;
        if !done.status.success() || !out.is_file() {
            return Err(tr("Cannot read the image.", "画像を読み込めません。").into());
        }
    }
    Ok(out)
}

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| value.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| value.to_owned())
}

/// 相対パスを、Markdown のファイルの場所（`/` 始まりはルート）から解決する。
/// スキームのある URL、アンカーだけ、ルートの外は `None`。
pub fn resolve_target(href: &str, file: &Path, root: &Path) -> Option<PathBuf> {
    let scheme = href.split_once(':').is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if href.is_empty() || href.starts_with('#') || href.starts_with("//") || scheme {
        return None;
    }
    let location = href.split(['#', '?']).next().unwrap_or_default();
    let relative = decode(location);
    let mut path = match relative.strip_prefix('/') {
        Some(_) => root.to_path_buf(),
        None => file.parent()?.to_path_buf(),
    };
    for component in Path::new(relative.trim_start_matches('/')).components() {
        match component {
            Component::ParentDir => {
                path.pop();
            }
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    path.starts_with(root).then_some(path)
}

#[derive(Debug)]
pub enum PreviewEvent {
    Open(PathBuf),
}

pub struct PreviewView {
    pub root: PathBuf,
    pub path: PathBuf,
    /// Markdown の内容。画像なら `None`。
    pub text: Option<SharedString>,
    markdown: Entity<TextViewState>,
    blocks: Vec<crate::outline::Block>,
    /// エディタに合わせて最後に移動した区画。
    followed: Option<usize>,
    /// 表示に使う画像のファイル。AVIF は変換した PNG。
    image: PathBuf,
    /// 画像の倍率（％）。`None` は枠に合わせる。
    zoom: Option<u32>,
    message: String,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for PreviewView {}
impl EventEmitter<PreviewEvent> for PreviewView {}

impl PreviewView {
    pub fn new(root: PathBuf, path: PathBuf, text: Option<String>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root: root.clone(),
            path: PathBuf::new(),
            text: None,
            markdown: cx.new(|cx| TextViewState::markdown("", cx)),
            blocks: Vec::new(),
            followed: None,
            image: PathBuf::new(),
            zoom: None,
            message: String::new(),
            focus: cx.focus_handle(),
        };
        view.show(root, path, text, cx);
        view
    }

    pub fn show(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        text: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.path != path {
            self.zoom = None;
            self.followed = None;
        }
        // 画像は、大きさと範囲を確かめてから表示する。
        self.message = match text {
            None => files::read_image(&root, &path).err().unwrap_or_default(),
            Some(_) => String::new(),
        };
        self.image = path.clone();
        if text.is_none() && self.message.is_empty() {
            match converted(&path) {
                Ok(image) => self.image = image,
                Err(error) => self.message = error,
            }
        }
        self.root = root;
        self.path = path;
        self.text = text.map(SharedString::from);
        if let Some(text) = &self.text {
            self.blocks = crate::outline::blocks(text);
            self.markdown
                .update(cx, |state, cx| state.set_text(text, cx));
        }
        cx.notify();
    }

    fn scroll_to(&self, block: usize, cx: &App) {
        self.markdown.read(cx).list_state().scroll_to(ListOffset {
            item_ix: block,
            offset_in_item: px(0.),
        });
    }

    /// エディタの先頭に見えている行に合わせる。同じ区画の中では動かさない。
    pub fn follow(&mut self, line: usize, cx: &mut Context<Self>) {
        let block = crate::outline::block_at(&self.blocks, line);
        if self.followed != Some(block) {
            self.followed = Some(block);
            self.scroll_to(block, cx);
            cx.notify();
        }
    }

    fn link(&mut self, href: &str, cx: &mut Context<Self>) {
        let web = ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| href.starts_with(scheme));
        if let Some(anchor) = href.strip_prefix('#') {
            let anchor = decode(anchor);
            let found = self
                .blocks
                .iter()
                .position(|block| block.anchor.as_deref() == Some(anchor.as_str()));
            if let Some(block) = found {
                self.scroll_to(block, cx);
                cx.notify();
            }
        } else if web {
            cx.open_url(href);
        } else if let Some(path) = resolve_target(href, &self.path, &self.root) {
            cx.emit(PreviewEvent::Open(path));
        }
    }
}

impl Focusable for PreviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PreviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div().track_focus(&self.focus).size_full().flex().flex_col();
        if !self.message.is_empty() {
            return base.child(
                div()
                    .p_3()
                    .text_color(rgb(theme::muted()))
                    .child(self.message.clone()),
            );
        }
        if self.text.is_some() {
            let (file, root) = (self.path.clone(), self.root.clone());
            let view = cx.weak_entity();
            return base.child(
                div().flex_1().min_h_0().px_4().child(
                    TextView::new(&self.markdown)
                        .selectable(true)
                        .scrollable(true)
                        // ワークスペースの画像と `data:` だけを読む。
                        .image_source(move |uri| {
                            let uri_text: &str = uri.as_ref();
                            if uri_text.starts_with("data:") {
                                return uri.clone().into();
                            }
                            let path = resolve_target(uri_text, &file, &root)
                                .filter(|path| files::read_image(&root, path).is_ok());
                            ImageSource::from(path.unwrap_or_default())
                        })
                        .on_link_click(move |href, _, _, cx| {
                            let href = href.clone();
                            let _ = view.update(cx, |view, cx| view.link(&href, cx));
                        }),
                ),
            );
        }
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(theme::line()))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(label)
        };
        let zoom = self.zoom;
        let step = move |up: bool| {
            let current = zoom.unwrap_or(100);
            Some(match up {
                true => (current * 2).min(800),
                false => (current / 2).max(25),
            })
        };
        let image = img(self.image.clone()).object_fit(ObjectFit::Contain);
        base.child(
            div()
                .flex()
                .gap_2()
                .px_2()
                .py_1()
                .child(
                    button("zoom-out", "−").on_click(cx.listener(move |view, _, _, cx| {
                        view.zoom = step(false);
                        cx.notify();
                    })),
                )
                .child(
                    button("zoom-in", "+").on_click(cx.listener(move |view, _, _, cx| {
                        view.zoom = step(true);
                        cx.notify();
                    })),
                )
                .child(
                    button("zoom-fit", tr("Fit", "合わせる")).on_click(cx.listener(
                        |view, _, _, cx| {
                            view.zoom = None;
                            cx.notify();
                        },
                    )),
                )
                .child(
                    div()
                        .text_color(rgb(theme::muted()))
                        .children(zoom.map(|zoom| format!("{zoom}%"))),
                ),
        )
        .child(
            div()
                .id("image")
                .flex_1()
                .min_h_0()
                .overflow_scroll()
                .child(match zoom {
                    None => image.size_full().into_any_element(),
                    // 倍率は、枠の幅を基準にする。
                    Some(zoom) => image
                        .w(gpui::relative(zoom as f32 / 100.))
                        .into_any_element(),
                }),
        )
    }
}

impl BasePanel for PreviewView {
    fn panel_name(&self) -> &'static str {
        "Preview"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for PreviewView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = {
            let name = self.path.file_name().unwrap_or_default().to_string_lossy();
            format!("{}: {name}", tr("Preview", "プレビュー"))
        };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_links_only_inside_the_folder() {
        let (root, file) = (Path::new("/w"), Path::new("/w/docs/a.md"));
        let resolve = |href| resolve_target(href, file, root);
        assert_eq!(resolve("b%20c.md#x"), Some("/w/docs/b c.md".into()));
        assert_eq!(resolve("../img.png"), Some("/w/img.png".into()));
        assert_eq!(resolve("/README.md"), Some("/w/README.md".into()));
        for href in [
            "../../etc/passwd",
            "https://example.com",
            "file:///x",
            "#a",
            "//host/x",
        ] {
            assert_eq!(resolve(href), None, "{href}");
        }
    }

    #[test]
    fn converts_avif_images_for_display() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        let avif = dir.path().join("a.avif");
        std::fs::write(&png, include_bytes!("../../src-tauri/icons/32x32.png")).unwrap();
        let made = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "avif"])
            .arg(&png)
            .arg("--out")
            .arg(&avif)
            .output()
            .unwrap();
        assert!(made.status.success());
        let shown = converted(&avif).unwrap();
        assert!(std::fs::read(shown).unwrap().starts_with(b"\x89PNG"));
        assert_eq!(converted(&png).unwrap(), png);
    }

    #[gpui::test]
    fn counts_blocks_as_the_text_view_does(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_kit::init);
        let text = "---\ntitle: a\n---\n\n# A\n\ntext[^1]\n\n- one\n- two\n\n```rs\nfn a() {}\n```\n\n\
                    | a | b |\n|---|---|\n| 1 | 2 |\n\n> quote\n\n<div>html</div>\n\n***\n\n[x]: https://example.com\n\n\
                    ## B\n\nlast\n\n[^1]: note\n";
        let (view, cx) = cx.add_window_view(|_, cx| {
            PreviewView::new("/w".into(), "/w/a.md".into(), Some(text.into()), cx)
        });
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            let shown = view.markdown.read(cx).list_state().item_count();
            assert_eq!(shown, view.blocks.len(), "{:?}", view.blocks);
        });
    }
}
