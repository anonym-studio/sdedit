//! 字下げの判定と切り替え（ED1）。今の版の `editorMeta.ts` と同じ規則。

use gpui_kit::component::input::TabSize;

/// 言語の既定。
fn default_for(language: &str) -> TabSize {
    let (hard_tabs, tab_size) = match language {
        "go" | "make" => (true, 4),
        "python" | "rust" | "java" | "c" | "cpp" | "csharp" | "kotlin" | "php" | "swift" => {
            (false, 4)
        }
        _ => (false, 2),
    };
    TabSize {
        tab_size,
        hard_tabs,
    }
}

/// 先頭の200行の字下げから推定する。分からなければ、言語の既定。
pub fn detect(text: &str, language: &str) -> TabSize {
    let (mut tabs, mut spaced, mut twos, mut fours, mut previous) = (0, 0, 0, 0, 0usize);
    for line in text.split('\n').take(200) {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with('\t') {
            tabs += 1;
            previous = 0;
            continue;
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if spaces == 0 {
            previous = 0;
            continue;
        }
        spaced += 1;
        match spaces.abs_diff(previous) {
            2 => twos += 1,
            4 => fours += 1,
            8 => {}
            _ => match spaces {
                2 => twos += 1,
                4 => fours += 1,
                _ => {}
            },
        }
        previous = spaces;
    }
    let spaces = |tab_size| TabSize {
        tab_size,
        hard_tabs: false,
    };
    if tabs > 0 && tabs >= spaced {
        TabSize {
            tab_size: 4,
            hard_tabs: true,
        }
    } else if spaced > 0 && twos > fours {
        spaces(2)
    } else if spaced > 0 && fours > twos {
        spaces(4)
    } else if spaced > 0 && twos > 0 {
        spaces(2)
    } else {
        default_for(language)
    }
}

/// 押すたびに、空白2、空白4、タブの順に替える。
pub fn next(current: TabSize) -> TabSize {
    let (hard_tabs, tab_size) = match (current.hard_tabs, current.tab_size) {
        (false, 2) => (false, 4),
        (false, 4) => (true, 4),
        _ => (false, 2),
    };
    TabSize {
        tab_size,
        hard_tabs,
    }
}

pub fn label(indent: TabSize) -> String {
    let name = if indent.hard_tabs {
        "Tab Size"
    } else {
        "Spaces"
    };
    format!("{name}: {}", indent.tab_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_indentation_and_cycles_it() {
        assert_eq!(label(detect("a\n  b\n    c\n", "text")), "Spaces: 2");
        assert_eq!(label(detect("a\n    b\n        c\n", "text")), "Spaces: 4");
        assert_eq!(label(detect("a\n\tb\n", "rust")), "Tab Size: 4");
        assert_eq!(label(detect("", "rust")), "Spaces: 4");
        assert_eq!(label(detect("", "go")), "Tab Size: 4");
        assert_eq!(label(detect("", "json")), "Spaces: 2");
        let mut indent = detect("", "json");
        for expected in ["Spaces: 4", "Tab Size: 4", "Spaces: 2"] {
            indent = next(indent);
            assert_eq!(label(indent), expected);
        }
    }
}
