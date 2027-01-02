use std::collections::HashMap;

/// Generic type for extensions and elements not currently implemented.
///
/// Text before the first child is stored in [`content`](Self::content), as
/// for a text-only element. Subsequent text runs occur in `children` in
/// document order as [`Element::text`] nodes. For example, `a<x/>b` has
/// content `a`, followed by an `x` child and a text child containing `b`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: HashMap<String, String>,
    pub content: Option<String>,
    pub children: Vec<Element>,
}

impl Element {
    /// Create a text child. Its content is ordinary text, escaped by the writer.
    /// The reserved name `#text` cannot be an XML element name.
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            name: "#text".into(),
            content: Some(content.into()),
            ..Default::default()
        }
    }

    /// Whether this child represents character data rather than an XML tag.
    pub fn is_text(&self) -> bool {
        self.name == "#text"
    }

    pub(crate) fn has_only_indentation(&self) -> bool {
        !self.children.is_empty()
            && self
                .content
                .iter()
                .chain(
                    self.children
                        .iter()
                        .filter(|c| c.is_text())
                        .filter_map(|c| c.content.as_ref()),
                )
                .filter(|s| !s.is_empty())
                .all(|s| s.contains('\n') && s.trim_matches([' ', '\t', '\n']).is_empty())
    }

    pub(crate) fn append_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.children.last_mut() {
            None => self.content.get_or_insert_with(String::new).push_str(text),
            Some(last) if last.is_text() => {
                last.content.get_or_insert_with(String::new).push_str(text)
            }
            Some(_) => self.children.push(Self::text(text)),
        }
    }
}
