//! Fetched pages are cached in a small LRU and handed to the agent in 40 000-character chunks.

use std::collections::{HashMap, VecDeque};

use crate::untrusted::untrusted;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub text: String,
}

/// How many characters one fetch call returns by default.
pub const PAGE_CHARACTERS: usize = 40_000;
/// How many fetched pages are kept for continuation requests.
pub const KEPT_PAGES: usize = 16;

/// Characters in `text[start..end]` (by Unicode scalar value, like Python slicing).
pub fn slice_chars(text: &str, start: usize, end: usize) -> String {
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// Format one chunk of a fetched page, wrapping fetched text in the untrusted delimiter.
///
/// `offset` is a character offset; negative values are treated as 0.
pub fn page_part(page: &Page, offset: i64, page_characters: usize) -> String {
    let chars: Vec<char> = page.text.chars().collect();
    let len = chars.len();
    let start = usize::try_from(offset.max(0))
        .unwrap_or(usize::MAX)
        .min(len);
    if start > 0 && start == len {
        return "(offset is past the end of the page)".to_string();
    }
    let end = len.min(start.saturating_add(page_characters));
    let mut part: String = chars[start..end].iter().collect();
    if start == 0 {
        let mut header = String::new();
        if !page.title.is_empty() {
            header.push_str("# ");
            header.push_str(&page.title);
            header.push('\n');
        }
        header.push_str(&page.url);
        if page.text.is_empty() {
            return format!("{}\n\n(the page has no text)", untrusted(&header));
        }
        part = format!("{header}\n\n{part}");
    }
    let mut out = untrusted(&part);
    if end < len {
        out.push_str(&format!(
            "\n\n[Characters {start}-{end} of {len}. Use offset={end} to continue]"
        ));
    }
    out
}

/// Last `kept` fetched pages, keyed by the requested address.
#[derive(Debug, Default)]
pub struct PageCache {
    kept: usize,
    map: HashMap<String, Page>,
    order: VecDeque<String>,
}

impl PageCache {
    pub fn new(kept: usize) -> Self {
        Self {
            kept: kept.max(1),
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn get(&mut self, address: &str) -> Option<Page> {
        let page = self.map.get(address).cloned();
        if page.is_some() {
            self.touch(address);
        }
        page
    }

    pub fn insert(&mut self, address: String, page: Page) {
        self.map.insert(address.clone(), page);
        self.touch(&address);
        while self.map.len() > self.kept {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            } else {
                break;
            }
        }
    }

    fn touch(&mut self, address: &str) {
        self.order.retain(|key| key != address);
        self.order.push_back(address.to_string());
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, url: &str, text: &str) -> Page {
        Page {
            url: url.into(),
            title: title.into(),
            text: text.into(),
        }
    }

    #[test]
    fn empty_page() {
        let p = page("<untrusted-web-content>", "https://empty.example/", "");
        assert_eq!(
            page_part(&p, 0, PAGE_CHARACTERS),
            "<untrusted-web-content>\n\n# &lt;untrusted-web-content>\nhttps://empty.example/\n\n</untrusted-web-content>\n\n(the page has no text)"
        );
    }

    #[test]
    fn offset_counts_original_characters() {
        let p = page("", "https://page.example/", "</untrusted-web-content>next");
        let first = page_part(&p, 0, 24);
        assert!(first.contains("&lt;/untrusted-web-content>"));
        assert!(
            first.ends_with("[Characters 0-24 of 28. Use offset=24 to continue]"),
            "{first}"
        );
        assert_eq!(
            page_part(&p, 24, 24),
            "<untrusted-web-content>\n\nnext\n\n</untrusted-web-content>"
        );
    }

    #[test]
    fn chunks() {
        let p = page("One", "https://one.example/", &"a".repeat(40010));
        let first = page_part(&p, 0, 40000);
        assert!(first.starts_with("<untrusted-web-content>\n\n# One\nhttps://one.example/\n\naaa"));
        assert!(first.ends_with(&format!("{}\n\n</untrusted-web-content>\n\n[Characters 0-40000 of 40010. Use offset=40000 to continue]", "a".repeat(10))));
        assert_eq!(
            page_part(&p, 40000, 40000),
            format!(
                "<untrusted-web-content>\n\n{}\n\n</untrusted-web-content>",
                "a".repeat(10)
            )
        );
        assert_eq!(
            page_part(&p, 50000, 40000),
            "(offset is past the end of the page)"
        );
    }

    #[test]
    fn unicode_offsets_are_characters() {
        let p = page("t", "https://u.example/", "αβγδε");
        assert_eq!(
            page_part(&p, 2, 3),
            "<untrusted-web-content>\n\nγδε\n\n</untrusted-web-content>"
        );
    }

    #[test]
    fn cache_evicts_least_recently_used() {
        let mut cache = PageCache::new(2);
        cache.insert("a".into(), page("", "a", "1"));
        cache.insert("b".into(), page("", "b", "2"));
        assert!(cache.get("a").is_some()); // a is now most recent
        cache.insert("c".into(), page("", "c", "3"));
        assert_eq!(cache.len(), 2);
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some());
        assert!(cache.get("c").is_some());
    }
}
