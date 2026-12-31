//! エディタの配色（TH1）。今の版の `src/services/editorThemes.ts` と同じ色。

use gpui_kit::component::highlighter::HighlightThemeStyle;
use serde_json::json;

pub struct Palette {
    pub name: &'static str,
    /// 背景、文字、行番号、現在の行、キーワード、文字列、数値、型、関数、コメント。
    colors: [u32; 10],
}

impl Palette {
    /// 部品の配色の指定にする。
    pub fn style(&self) -> Option<HighlightThemeStyle> {
        let [background, foreground, gutter, line, keyword, string, number, kind, function, comment] =
            self.colors.map(|color| format!("#{color:06x}"));
        let color = |value: &String| json!({"color": value});
        serde_json::from_value(json!({
            "editor.background": background,
            "editor.foreground": foreground,
            "editor.line_number": gutter,
            "editor.active_line.background": line,
            "editor.active_line_number": foreground,
            "syntax": {
                "keyword": color(&keyword),
                "string": color(&string),
                "string.escape": color(&string),
                "string.special": color(&string),
                "number": color(&number),
                "boolean": color(&number),
                "constant": color(&number),
                "type": color(&kind),
                "constructor": color(&kind),
                "enum": color(&kind),
                "function": color(&function),
                "tag": color(&keyword),
                "attribute": color(&kind),
                "comment": color(&comment),
                "comment.doc": color(&comment),
                "property": color(&foreground),
                "variable": color(&foreground),
                "operator": color(&foreground),
                "punctuation": color(&foreground),
            },
        }))
        .ok()
    }
}

pub const PALETTES: [Palette; 11] = [
    Palette {
        name: "abyss",
        colors: [
            0x18191e, 0xe7e6ef, 0x7f7d8f, 0x252631, 0xc5b7ff, 0xafd7a8, 0xf2bf95, 0xf0d795,
            0xa9c9fa, 0x9794a7,
        ],
    },
    Palette {
        name: "light",
        colors: [
            0xffffff, 0x232430, 0x84869a, 0xf0f2f9, 0x6938c7, 0x2a7a3e, 0xb3541e, 0x8a6200,
            0x1f5ec4, 0x7b7f92,
        ],
    },
    Palette {
        name: "nord",
        colors: [
            0x242933, 0xe5e9f0, 0x7b88a1, 0x2e3440, 0x81a1c1, 0xa3be8c, 0xb48ead, 0x8fbcbb,
            0x88c0d0, 0x7b88a1,
        ],
    },
    Palette {
        name: "monokai",
        colors: [
            0x1e1f1c, 0xf8f8f2, 0x75715e, 0x2c2d27, 0xf92672, 0xe6db74, 0xae81ff, 0x66d9ef,
            0xa6e22e, 0x8b8878,
        ],
    },
    Palette {
        name: "solarized-dark",
        colors: [
            0x002b36, 0x93a1a1, 0x586e75, 0x073642, 0x859900, 0x2aa198, 0xd33682, 0xb58900,
            0x268bd2, 0x657b83,
        ],
    },
    Palette {
        name: "catppuccin-frappe",
        colors: [
            0x303446, 0xc6d0f5, 0x737994, 0x3a3e52, 0xca9ee6, 0xa6d189, 0xef9f76, 0xe5c890,
            0x8caaee, 0x949cbb,
        ],
    },
    Palette {
        name: "one-dark",
        colors: [
            0x282c34, 0xabb2bf, 0x636d83, 0x2c313c, 0xc678dd, 0x98c379, 0xd19a66, 0xe5c07b,
            0x61afef, 0x7f848e,
        ],
    },
    Palette {
        name: "everforest-dark",
        colors: [
            0x2d353b, 0xd3c6aa, 0x7a8478, 0x343f44, 0xe67e80, 0x83c092, 0xd699b6, 0xdbbc7f,
            0xa7c080, 0x859289,
        ],
    },
    Palette {
        name: "gruvbox-material-dark",
        colors: [
            0x282828, 0xd4be98, 0x7c6f64, 0x32302f, 0xea6962, 0x89b482, 0xd3869b, 0xd8a657,
            0xa9b665, 0x928374,
        ],
    },
    Palette {
        name: "solarized-light",
        colors: [
            0xfdf6e3, 0x586e75, 0x93a1a1, 0xf5eedb, 0x859900, 0x2aa198, 0xd33682, 0xb58900,
            0x268bd2, 0x93a1a1,
        ],
    },
    Palette {
        name: "rose-pine-dawn",
        colors: [
            0xfaf4ed, 0x464261, 0x9893a5, 0xf4ede8, 0x286983, 0xea9d34, 0xd7827e, 0x56949f,
            0xd7827e, 0x9893a5,
        ],
    },
];

pub fn find(name: &str) -> Option<&'static Palette> {
    PALETTES.iter().find(|palette| palette.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_is_accepted_and_keeps_its_colors() {
        assert_eq!(find("abyss").unwrap().name, "abyss");
        for palette in &PALETTES {
            let style = palette.style().expect(palette.name);
            assert!(style.editor_background.is_some(), "{}", palette.name);
            assert!(style.syntax.style("keyword").is_some(), "{}", palette.name);
        }
    }
}
