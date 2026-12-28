//! Prepares recognized text for translation and tidies the result.
use super::Direction;

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// Characters that are written without spaces around them.
fn dense(c: char) -> bool {
    han(c) || matches!(c, '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ffef}')
}

fn ends_sentence(c: char) -> bool {
    matches!(
        c,
        '.' | '!' | '?' | ':' | ';' | '。' | '！' | '？' | '：' | '；' | '…'
    )
}

/// Chinese text often contains English names, so a few characters decide.
pub fn detect(text: &str) -> Direction {
    let chinese = text.chars().filter(|c| han(*c)).count();
    let latin = text
        .chars()
        .filter(|c| c.is_alphabetic() && !han(*c))
        .count();
    if chinese > latin / 4 {
        Direction::ToEnglish
    } else {
        Direction::ToChinese
    }
}

/// Text recognition puts spaces between Chinese characters.
fn close_gaps(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line.trim().chars().peekable();
    while let Some(c) = rest.next() {
        if !c.is_whitespace() {
            out.push(c);
            continue;
        }
        while rest.peek().is_some_and(|c| c.is_whitespace()) {
            rest.next();
        }
        let between = out.chars().last().zip(rest.peek().copied());
        if !between.is_some_and(|(a, b)| dense(a) && dense(b)) {
            out.push(' ');
        }
    }
    out
}

/// Roughly how wide a line looks.
fn width(line: &str) -> usize {
    line.chars().map(|c| if dense(c) { 2 } else { 1 }).sum()
}

/// Splits "1. " or "• " from the rest of a list item.
pub fn item(line: &str) -> (&str, &str) {
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    let digits = line.len() - line.trim_start_matches(digit).len();
    let marks: &[char] = if digits > 0 {
        &['.', '．', '、', ')', '）']
    } else {
        &['•', '·', '-', '*', '–', '—', '●', '○', '▪', '□', '■']
    };
    let Some(rest) = line[digits..].strip_prefix(marks) else {
        return ("", line);
    };
    let text = rest.trim_start();
    // A version such as 1.5 or an option such as -v is not a list item.
    let marker = &line[digits..line.len() - rest.len()];
    let ambiguous = match marker {
        "、" | "）" => false,
        "." | "．" => text.starts_with(|c: char| c.is_ascii() || digit(c)),
        _ => text.starts_with(|c: char| c.is_ascii()),
    };
    if text.len() == rest.len() && ambiguous {
        return ("", line);
    }
    line.split_at(line.len() - text.len())
}

/// Joins lines that were only wrapped. Menus and lists keep their lines.
pub fn paragraphs(text: &str) -> Vec<String> {
    /// Shorter columns are buttons and labels rather than running text.
    const COLUMN: usize = 24;
    let lines: Vec<String> = text.lines().map(close_gaps).collect();
    let column = lines.iter().map(|line| width(line)).max().unwrap_or(0);
    let mut out: Vec<String> = Vec::new();
    // Whether the previous line reached the right edge of the text.
    let mut wrapped = false;
    for line in lines {
        let full = column >= COLUMN && width(&line) * 10 >= column * 7;
        if line.is_empty() {
            wrapped = false;
            continue;
        }
        match out.last_mut() {
            Some(last) if wrapped && item(&line).0.is_empty() => {
                let (before, after) = (last.chars().last(), line.chars().next());
                let lowercase = after.is_some_and(char::is_lowercase);
                if before == Some('-') && lowercase {
                    last.pop();
                } else if !before.zip(after).is_some_and(|(a, b)| dense(a) && dense(b)) {
                    last.push(' ');
                }
                last.push_str(&line);
            }
            _ => out.push(line.clone()),
        }
        wrapped = full && !line.chars().last().is_some_and(ends_sentence);
    }
    out
}

/// The offline model reads sentences that are separated by spaces.
pub fn space_sentences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        out.push(c);
        let more = rest
            .peek()
            .is_some_and(|c| !c.is_whitespace() && (han(*c) || c.is_alphanumeric()));
        if matches!(c, '。' | '！' | '？' | '；') && more {
            out.push(' ');
        }
    }
    out
}

/// The offline model writes Chinese with the punctuation of English.
pub fn chinese_punctuation(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (at, &c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| chars[at]);
        let after = chars.get(at + 1).copied();
        let wide = match c {
            ',' => '，',
            ':' => '：',
            ';' => '；',
            '?' => '？',
            '!' => '！',
            _ => {
                let gap = c == ' ' && out.ends_with(['。', '！', '？']);
                if !gap {
                    out.push(c);
                }
                continue;
            }
        };
        // Numbers and code keep theirs, as in 10:30.
        let chinese = before.is_some_and(dense) && after.is_none_or(|c| !c.is_ascii_digit())
            || before.is_some_and(|c| !c.is_ascii_digit()) && after.is_some_and(han);
        out.push(if chinese { wide } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_decides_the_direction() {
        for text in ["设置", "使用 React Hooks 管理状态", "打开 Settings 页面"] {
            assert_eq!(detect(text), Direction::ToEnglish, "{text}");
        }
        for text in ["Settings", "Click the 设置 button to continue", "404"] {
            assert_eq!(detect(text), Direction::ToChinese, "{text}");
        }
    }

    #[test]
    fn wrapped_lines_join_and_lists_stay() {
        let text = "The quick brown fox jumps over\nthe lazy dog and runs away from\nthe hunters.\n\nIt never came back.";
        assert_eq!(
            paragraphs(text),
            [
                "The quick brown fox jumps over the lazy dog and runs away from the hunters.",
                "It never came back."
            ]
        );
        let menu = "File\nEdit\nSelection\nView";
        assert_eq!(paragraphs(menu).len(), 4);
        let list = "1. Install the package on your computer\n2. Restart the application afterwards\n• Done with everything here";
        assert_eq!(paragraphs(list).len(), 3);
        assert_eq!(
            paragraphs(
                "Every setting is explained in the docu-\nmentation that ships with the app"
            ),
            ["Every setting is explained in the documentation that ships with the app"]
        );
    }

    #[test]
    fn chinese_list_items_stay_on_separate_lines() {
        let lines = ["１．在设置页面打开剪贴板历史记录", "２．选择需要翻译的内容"];
        assert_eq!(paragraphs(&lines.join("\n")), lines);
        assert_eq!(item("１．保存"), ("１．", "保存"));
        assert_eq!(item("2、Settings"), ("2、", "Settings"));
        assert_eq!(item("３．１４"), ("", "３．１４"));
    }

    #[test]
    fn converted_punctuation_drops_spaces_between_chinese_sentences() {
        assert_eq!(
            chinese_punctuation("完成! 继续吗? 请确认"),
            "完成！继续吗？请确认"
        );
        assert_eq!(chinese_punctuation("Done! Next? Yes"), "Done! Next? Yes");
    }

    #[test]
    fn list_marks_are_kept_apart() {
        assert_eq!(item("1. Save changes"), ("1. ", "Save changes"));
        assert_eq!(item("12、保存"), ("12、", "保存"));
        assert_eq!(item("• Done"), ("• ", "Done"));
        for line in ["1.5 is out", "-v prints more", "2026", "Save", ""] {
            assert_eq!(item(line), ("", line));
        }
    }

    #[test]
    fn chinese_lines_lose_the_spaces_of_text_recognition() {
        assert_eq!(
            paragraphs("剪 贴 板 历 史 默 认 只 保 存 在 内 存 中 ，\n退 出 后 自 动 清 空 。"),
            ["剪贴板历史默认只保存在内存中，退出后自动清空。"]
        );
        assert_eq!(paragraphs("打开 Settings 页面"), ["打开 Settings 页面"]);
        assert!(paragraphs(" \n\n").is_empty());
    }

    #[test]
    fn punctuation_follows_the_language() {
        assert_eq!(
            space_sentences("完成。请重试！（无）"),
            "完成。 请重试！（无）"
        );
        assert_eq!(
            chinese_punctuation("未加载配置文件:权限被拒绝。 请在10:30前重试,谢谢!"),
            "未加载配置文件：权限被拒绝。请在10:30前重试，谢谢！"
        );
        assert_eq!(chinese_punctuation("运行 a, b"), "运行 a, b");
    }
}
