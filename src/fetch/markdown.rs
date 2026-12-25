//! HTML to readable Markdown, a port of the original fetch.py renderer.
//!
//! Drops navigation, scripts and hidden elements; keeps headings, lists, fenced preformatted text,
//! one-line table rows and links. The most text of a page's single <main> or <article> wins when it
//! is more than half of the page text.

use ego_tree::NodeRef;
use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};

const DROPPED: &[&str] = &[
    "script", "style", "noscript", "svg", "canvas", "iframe", "object", "head", "nav", "footer",
    "aside", "button", "select", "textarea",
];
const DROPPED_ROLES: &[&str] = &[
    "navigation",
    "banner",
    "contentinfo",
    "complementary",
    "search",
    "dialog",
];
const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const BLOCKS: &[&str] = &[
    "address",
    "article",
    "blockquote",
    "details",
    "div",
    "dl",
    "dd",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "form",
    "header",
    "hr",
    "main",
    "ol",
    "p",
    "section",
    "summary",
    "table",
    "td",
    "th",
    "ul",
];
/// The most text in a table cell for its row to count as one Markdown table line.
const CELL: usize = 1000;
/// Longest link address kept in Markdown output.
const MAX_ADDRESS: usize = 500;

/// Collapse runs of whitespace to one space, like Python's re.sub(r"\s+", " ", text).
pub fn inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    if pending_space {
        out.push(' ');
    }
    out
}

fn shown(node: &NodeRef<'_, Node>) -> bool {
    let Node::Element(el) = node.value() else {
        return false;
    };
    let tag = el.name();
    if DROPPED.contains(&tag) {
        return false;
    }
    if let Some(role) = el.attr("role") {
        if DROPPED_ROLES.contains(&role) {
            return false;
        }
    }
    if el.attr("hidden").is_some() {
        return false;
    }
    if el.attr("aria-hidden") == Some("true") {
        return false;
    }
    true
}

fn resolve(base: &str, address: &str) -> Option<String> {
    let base = url::Url::parse(base).ok()?;
    let joined = base.join(address).ok()?;
    Some(joined.to_string())
}

fn strip_fragment(url: &str) -> &str {
    match url.find('#') {
        Some(i) => &url[..i],
        None => url,
    }
}

fn text_content(node: &NodeRef<'_, Node>) -> String {
    let mut s = String::new();
    for d in node.descendants() {
        if let Node::Text(t) = d.value() {
            s.push_str(&t.text);
        }
    }
    s
}

fn render(node: NodeRef<'_, Node>, base: &str, out: &mut Vec<String>) {
    match node.value() {
        Node::Text(t) => out.push(inline(&t.text)),
        Node::Element(el) => {
            if !shown(&node) {
                return;
            }
            let tag = el.name();
            // Streamed pages put content in <template>, but one with only text holds data,
            // like a site's settings as JSON.
            if tag == "template" && !node.children().any(|c| c.value().is_element()) {
                return;
            }
            if tag == "pre" {
                out.push(format!(
                    "\n\n{f}\n{}\n{f}\n\n",
                    text_content(&node).trim_matches('\n'),
                    f = "```"
                ));
                return;
            }
            if tag == "tr" {
                if let Some(row) = cells(&node, base) {
                    if row.iter().any(|c| !c.is_empty()) {
                        out.push("\n| ".to_string());
                        out.push(row.join(" | "));
                    }
                    return;
                }
            }
            if tag == "br" {
                out.push("\n".to_string());
            } else if BLOCKS.contains(&tag) {
                out.push("\n\n".to_string());
            } else if HEADINGS.contains(&tag) {
                let level = tag[1..].parse::<usize>().unwrap_or(1);
                out.push(format!("\n\n{} ", "#".repeat(level)));
            } else if tag == "li" {
                out.push("\n- ".to_string());
            }

            let start = out.len();
            for child in node.children() {
                render(child, base, out);
            }
            if tag == "a" {
                let label = out[start..].join("").trim().to_string();
                if !label.is_empty() {
                    if let Some(href) = resolve(base, el.attr("href").unwrap_or("")) {
                        if (href.starts_with("http://") || href.starts_with("https://"))
                            && strip_fragment(&href) != strip_fragment(base)
                            && href.chars().count() <= MAX_ADDRESS
                        {
                            out.truncate(start);
                            out.push(format!("[{label}]({href})"));
                        }
                    }
                }
            }
            if BLOCKS.contains(&tag) || HEADINGS.contains(&tag) {
                out.push("\n\n".to_string());
            }
        }
        _ => {}
    }
}

fn collapse_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            run += 1;
            if run <= 2 {
                out.push('\n');
            }
        } else {
            run = 0;
            out.push(ch);
        }
    }
    out
}

fn finish(out: Vec<String>) -> String {
    let raw = out.join("");
    let mut lines: Vec<String> = Vec::new();
    let mut code = false;
    for line in raw.split('\n') {
        if line.trim() == "```" {
            code = !code;
            lines.push("```".to_string());
        } else if code {
            lines.push(line.trim_end().to_string());
        } else {
            lines.push(line.trim().to_string());
        }
    }
    collapse_newlines(&lines.join("\n")).trim().to_string()
}

fn text_of(nodes: &[NodeRef<'_, Node>], base: &str) -> String {
    let mut out = Vec::new();
    for node in nodes {
        render(*node, base, &mut out);
    }
    finish(out)
}

fn cells(row: &NodeRef<'_, Node>, base: &str) -> Option<Vec<String>> {
    let mut found: Vec<NodeRef<'_, Node>> = Vec::new();
    for child in row.children() {
        match child.value() {
            Node::Text(t) => {
                if !t.text.trim().is_empty() {
                    return None;
                }
            }
            Node::Element(_) => {
                if shown(&child) {
                    found.push(child);
                }
            }
            _ => {}
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut result = Vec::with_capacity(found.len());
    for cell in &found {
        let Node::Element(el) = cell.value() else {
            return None;
        };
        if el.name() != "td" && el.name() != "th" {
            return None;
        }
        if cell.descendants().skip(1).any(
            |d| matches!(d.value(), Node::Element(e) if matches!(e.name(), "tr" | "pre" | "table")),
        ) {
            return None;
        }
        if inline(&text_content(cell)).chars().count() > CELL {
            return None;
        }
        result.push(inline(&text_of(std::slice::from_ref(cell), base)));
    }
    Some(result)
}

/// Title and readable text of an HTML document.
pub fn page_text(body: &str, base: &str) -> (String, String) {
    let document = Html::parse_document(body);
    let title_selector = Selector::parse("title").expect("static selector");
    let title = document
        .select(&title_selector)
        .next()
        .map(|el| inline(&el.text().collect::<String>()).trim().to_string())
        .unwrap_or_default();

    let root = document.root_element();
    let root_ref: NodeRef<'_, Node> = *root;
    let mut text = text_of(&[root_ref], base);

    let main_selector = Selector::parse("main").expect("static selector");
    let article_selector = Selector::parse("article").expect("static selector");
    let mut containers: Vec<ElementRef<'_>> = document.select(&main_selector).collect();
    if containers.is_empty() {
        containers = document.select(&article_selector).collect();
    }
    if containers.len() == 1 {
        let main_ref: NodeRef<'_, Node> = *containers[0];
        let main = text_of(&[main_ref], base);
        if main.chars().count() * 2 > text.chars().count() {
            text = main;
        }
    }
    (title, text)
}

/// How many links lead to other pages, menus included. A bot check has next to none.
pub fn links(body: &str) -> usize {
    let document = Html::parse_document(body);
    let selector = Selector::parse("a").expect("static selector");
    document
        .select(&selector)
        .filter(|a| {
            let href = a.value().attr("href").unwrap_or("").trim().to_lowercase();
            !href.is_empty()
                && !href.starts_with('#')
                && !href.starts_with("javascript:")
                && !href.starts_with("mailto:")
                && !href.starts_with("tel:")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_only_other_pages() {
        assert_eq!(
            links(
                r##"<a href="/a">A</a><a href="#top">Top</a><a href=" ">None</a><a>None</a><a href="mailto:a@site.test">Mail</a>"##
            ),
            1
        );
    }

    #[test]
    fn templates_with_only_text_are_dropped() {
        let body = r#"<html><body><p>Docs</p><template id="config">{"theme": "dark", "name": "Docs"}</template></body></html>"#;
        assert_eq!(page_text(body, "https://site.test/").1, "Docs");
    }

    #[test]
    fn link_markdown() {
        let body = format!(
            r##"<html><body><p><a href="#details">Details</a> of this page, <a href="/other#top">another page</a> and <a href="/ad?t={}">an ad</a></p></body></html>"##,
            "x".repeat(600)
        );
        assert_eq!(
            page_text(&body, "https://site.test/page").1,
            "Details of this page, [another page](https://site.test/other#top) and an ad"
        );
    }

    #[test]
    fn elements() {
        let body = "<html><title>T</title><nav>Menu</nav><h2>Steps</h2><ul><li>One</li><li>Two</li></ul><table><tr><td>a</td><td>b</td></tr></table><pre>x  = 1\n  y</pre><footer>Legal</footer></html>";
        let (title, text) = page_text(body, "https://site.test/");
        assert_eq!(title, "T");
        assert_eq!(
            text,
            "## Steps\n\n- One\n- Two\n\n| a | b\n\n```\nx  = 1\n  y\n```"
        );
    }

    #[test]
    fn table_row_is_one_line() {
        let body = r#"<html><body><table><tr><th><p>Name</p></th><th>Size<br>(MB)</th></tr><tr><td></td><td> </td></tr><tr><td><ul><li>a</li><li>b</li></ul></td><td><a href="/x">1</a></td></tr></table></body></html>"#;
        assert_eq!(
            page_text(body, "https://site.test/").1,
            "| Name | Size (MB)\n| - a - b | [1](https://site.test/x)"
        );
    }

    #[test]
    fn table_that_lays_out_a_page_is_blocks() {
        let text = "word ".repeat(300);
        let body = format!(
            "<html><body><table><tr><td>Menu</td><td><table><tr><td>a</td><td>b</td></tr></table></td></tr><tr><td>1<br>2</td><td><pre>x  = 1\n  y</pre></td></tr><tr><td><p>{text}</p><p>End</p></td></tr></table></body></html>"
        );
        assert_eq!(
            page_text(&body, "https://site.test/").1,
            format!(
                "Menu\n\n| a | b\n\n1\n2\n\n```\nx  = 1\n  y\n```\n\n{}\n\nEnd",
                text.trim()
            )
        );
    }

    #[test]
    fn form_content_is_kept() {
        let body = r#"<html><body>Shop<form><h1>Board</h1><label>Price <b>10</b></label><input value="1"><select><option>IT</option></select><textarea>Note</textarea><button>Buy</button></form></body></html>"#;
        assert_eq!(
            page_text(body, "https://site.test/").1,
            "Shop\n\n# Board\n\nPrice 10"
        );
    }

    #[test]
    fn main_or_article_wins_when_most_text() {
        let body = r#"<html><body><nav>Menu</nav><main><p>Main content here</p></main><aside>Side</aside></body></html>"#;
        assert_eq!(page_text(body, "https://site.test/").1, "Main content here");
    }

    #[test]
    fn hidden_and_role_elements_are_dropped() {
        let body = r#"<html><body><p hidden>Hidden attribute</p><p aria-hidden="true">Aria hidden</p><div role="navigation">Menu</div><div role="banner">Banner</div><p>Shown</p><nav>Nav tag</nav></body></html>"#;
        assert_eq!(page_text(body, "https://site.test/").1, "Shown");
    }

    #[test]
    fn article_wins_when_there_is_no_main() {
        let body = r#"<html><body><header>Site header</header><article><h1>Post title</h1><p>This article has the bulk of the meaningful text on this page.</p></article><aside>Related links and other things</aside></body></html>"#;
        let (title, text) = page_text(body, "https://site.test/");
        assert_eq!(title, "");
        assert_eq!(
            text,
            "# Post title\n\nThis article has the bulk of the meaningful text on this page."
        );
    }

    #[test]
    fn pre_with_special_characters_is_fenced() {
        let body = r#"<html><body><p>Usage:</p><pre>if (a &lt; b &amp;&amp; c &gt; d) {
    return a;
}</pre></body></html>"#;
        assert_eq!(
            page_text(body, "https://site.test/").1,
            "Usage:\n\n```\nif (a < b && c > d) {\n    return a;\n}\n```"
        );
    }

    #[test]
    fn nested_lists_keep_items() {
        let body =
            r#"<html><body><ul><li>One</li><li>Two<ul><li>Inner</li></ul></li></ul></body></html>"#;
        assert_eq!(
            page_text(body, "https://site.test/").1,
            "- One\n- Two\n\n- Inner"
        );
    }

    #[test]
    fn links_resolve_relative_and_skip_same_page() {
        let body = r##"<html><body><p><a href="#section">Jump</a> · <a href="docs/page.html">Docs</a> · <a href="mailto:x@site.test">Mail</a></p></body></html>"##;
        assert_eq!(
            page_text(body, "https://site.test/start#top").1,
            "Jump · [Docs](https://site.test/docs/page.html) · Mail"
        );
    }

    #[test]
    fn empty_document_is_empty() {
        assert_eq!(
            page_text("", "https://site.test/"),
            ("".to_string(), "".to_string())
        );
        assert_eq!(links(""), 0);
        assert_eq!(links("<a href=\"\">x</a>"), 0);
    }
}
