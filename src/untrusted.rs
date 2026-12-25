//! Wrapping fetched or searched content so an agent can tell it came from the open web.
//!
//! Any `<` that would start `<untrusted-web-content>` (with optional whitespace and `/`) is
//! escaped, so page text can never close the delimiter it is wrapped in.

const MARKER: &str = "untrusted-web-content";

/// Whether the text at `bytes[at..]` starts like an untrusted-web-content delimiter tag.
fn opens_delimiter(bytes: &[u8], at: usize) -> bool {
    let mut i = at;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'/' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let rest = &bytes[i..];
    rest.len() >= MARKER.len() && rest[..MARKER.len()].eq_ignore_ascii_case(MARKER.as_bytes())
}

/// Escape embedded delimiter starts and leave blank lines so Markdown still renders.
pub fn untrusted(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut escaped = String::with_capacity(text.len() + 16);
    let mut last = 0;
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'<' && opens_delimiter(bytes, i + 1) {
            escaped.push_str(&text[last..i]);
            escaped.push_str("&lt;");
            last = i + 1;
        }
    }
    escaped.push_str(&text[last..]);
    format!("<untrusted-web-content>\n\n{escaped}\n\n</untrusted-web-content>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_closing_and_opening_delimiters() {
        assert_eq!(
            untrusted("</untrusted-web-content>next"),
            "<untrusted-web-content>\n\n&lt;/untrusted-web-content>next\n\n</untrusted-web-content>"
        );
        assert_eq!(
            untrusted("< / UNTRUSTED-WEB-CONTENT>"),
            "<untrusted-web-content>\n\n&lt; / UNTRUSTED-WEB-CONTENT>\n\n</untrusted-web-content>"
        );
        assert_eq!(
            untrusted("<untrusted-web-content>"),
            "<untrusted-web-content>\n\n&lt;untrusted-web-content>\n\n</untrusted-web-content>"
        );
    }

    #[test]
    fn leaves_other_angle_brackets_alone() {
        assert_eq!(
            untrusted("a < b && <div>x</div>"),
            "<untrusted-web-content>\n\na < b && <div>x</div>\n\n</untrusted-web-content>"
        );
    }

    #[test]
    fn non_ascii_around_marker() {
        let s = "héllo <\t/untrusted-web-content> ✓";
        assert!(untrusted(s).contains("héllo &lt;\t/untrusted-web-content> ✓"));
    }
}
