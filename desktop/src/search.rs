//! Filtering and selection in the history list.
use clipnest::history::Entry;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    All,
    Text,
    Image,
    Shot,
    Favorite,
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Text,
        Self::Image,
        Self::Shot,
        Self::Favorite,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Text => "文字",
            Self::Image => "图片",
            Self::Shot => "截图",
            Self::Favorite => "收藏",
        }
    }

    /// Images include screenshots.
    fn accepts(self, entry: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Text => entry.kind == "text",
            Self::Image => entry.kind != "text",
            Self::Shot => entry.kind == "shot",
            Self::Favorite => entry.favorite,
        }
    }
}

pub fn kind_label(entry: &Entry) -> &'static str {
    match entry.kind {
        "text" => "文字",
        "shot" => "截图",
        _ => "图片",
    }
}

/// A trimmed, non-empty search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query(String);

impl Query {
    pub fn new(input: &str) -> Option<Self> {
        let text = input.trim();
        (!text.is_empty()).then(|| Self(text.to_owned()))
    }

    pub fn text(&self) -> &str {
        &self.0
    }

    fn matches(&self, entry: &Entry) -> bool {
        let query = self.0.to_lowercase();
        entry
            .text
            .as_ref()
            .is_some_and(|text| text.to_lowercase().contains(&query))
            || entry.info.contains(&query)
            || kind_label(entry).contains(&query)
    }
}

/// Literal matches first, then semantic matches in ranked order.
pub fn filter(
    items: &[Arc<Entry>],
    category: Category,
    query: Option<&Query>,
    ranked: &[u64],
) -> Vec<Arc<Entry>> {
    let eligible = items.iter().filter(|e| category.accepts(e)).cloned();
    let Some(query) = query else {
        return eligible.collect();
    };
    let (mut hits, mut rest): (Vec<_>, Vec<_>) = eligible.partition(|e| query.matches(e));
    for id in ranked {
        if let Some(at) = rest.iter().position(|e| e.id == *id) {
            hits.push(rest.remove(at));
        }
    }
    hits
}

/// The selected row moved by `step`. A stale selection falls back to the first row.
pub fn selected(items: &[Arc<Entry>], id: Option<u64>, step: isize) -> Option<usize> {
    let last = items.len().checked_sub(1)?;
    let at = items.iter().position(|e| Some(e.id) == id).unwrap_or(0);
    Some(at.saturating_add_signed(step).min(last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipnest::history::Content;

    fn entry(id: u64, kind: &'static str, text: Option<&str>, info: &str) -> Arc<Entry> {
        Arc::new(Entry {
            id,
            favorite: false,
            shared: false,
            kind,
            time: 0,
            info: info.into(),
            text: text.map(Into::into),
            thumb: None,
            content: Arc::new(Content::Text(String::new())),
        })
    }

    fn rows() -> Vec<Arc<Entry>> {
        vec![
            entry(4, "shot", Some("松林 Pine"), "800 × 600"),
            entry(3, "text", Some("封面"), "2 字"),
            entry(2, "image", None, "910 × 920"),
        ]
    }

    fn found(rows: &[Arc<Entry>], category: Category, query: &str, ranked: &[u64]) -> Vec<u64> {
        filter(rows, category, Query::new(query).as_ref(), ranked)
            .iter()
            .map(|e| e.id)
            .collect()
    }

    #[test]
    fn images_include_shots_but_shots_are_only_shots() {
        assert_eq!(found(&rows(), Category::Image, "", &[]), [4, 2]);
        assert_eq!(found(&rows(), Category::Shot, "", &[]), [4]);
    }

    #[test]
    fn finds_recognized_text_dimensions_and_plain_text() {
        assert_eq!(found(&rows(), Category::All, " PiNE ", &[]), [4]);
        assert_eq!(found(&rows(), Category::Image, "910", &[]), [2]);
        assert_eq!(found(&rows(), Category::Text, "封面", &[]), [3]);
    }

    #[test]
    fn stale_selection_falls_back_and_moves_stay_in_range() {
        let rows = rows();
        assert_eq!(selected(&rows, Some(100), 0), Some(0));
        assert_eq!(selected(&rows, None, 1), Some(1));
        assert_eq!(selected(&rows, Some(2), 1), Some(2));
        assert_eq!(selected(&rows, Some(4), -1), Some(0));
        assert_eq!(selected(&[], Some(2), 0), None);
    }

    #[test]
    fn favorites_are_independent_of_sharing() {
        let mut rows = rows();
        Arc::make_mut(&mut rows[0]).favorite = true;
        Arc::make_mut(&mut rows[1]).shared = true;
        assert_eq!(found(&rows, Category::Favorite, "", &[]), [4]);
        assert_eq!(found(&rows, Category::Favorite, "Pine", &[]), [4]);
    }

    #[test]
    fn semantic_results_follow_literal_ones_and_ignore_stale_ids() {
        assert_eq!(
            found(&rows(), Category::All, "pine", &[10, 2, 4, 3]),
            [4, 2, 3]
        );
        assert_eq!(
            found(&rows(), Category::Image, "同义词", &[3, 2, 1, 4]),
            [2, 4]
        );
    }
}
