//! Document identity derived from a file name in the RFC or Internet-Draft mirror.

use serde::{Deserialize, Serialize};

/// Which mirror a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Rfc,
    Id,
}

impl Source {
    /// Directory name under `data/`.
    pub fn dir(self) -> &'static str {
        match self {
            Source::Rfc => "rfc-archive",
            Source::Id => "id-archive",
        }
    }
}

/// The text formats the scanner reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Txt,
    Xml,
    Html,
}

impl Format {
    /// The format for a file name, by its last extension; `None` for anything not read.
    pub fn from_file_name(name: &str) -> Option<Format> {
        let (_, ext) = name.rsplit_once('.')?;
        if ext.eq_ignore_ascii_case("txt") {
            Some(Format::Txt)
        } else if ext.eq_ignore_ascii_case("xml") {
            Some(Format::Xml)
        } else if ext.eq_ignore_ascii_case("html") {
            Some(Format::Html)
        } else {
            None
        }
    }

    /// XML and HTML carry character references (`&#x5B57;`, `&eacute;`); text does not.
    pub fn is_markup(self) -> bool {
        matches!(self, Format::Xml | Format::Html)
    }
}

/// A document and, for drafts, its revision: `draft-foo-bar-03.xml` is doc
/// `draft-foo-bar`, rev `03`; `rfc9949.html` is doc `rfc9949` with no revision.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocId {
    pub doc: String,
    pub rev: Option<String>,
}

impl DocId {
    /// Parse a file name (no directory). The last extension is dropped; a draft's
    /// trailing `-NN` becomes the revision.
    pub fn from_file_name(name: &str) -> DocId {
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        if stem.starts_with("draft-")
            && let Some((doc, rev)) = stem.rsplit_once('-')
            && rev.len() == 2
            && rev.bytes().all(|b| b.is_ascii_digit())
            && !doc.is_empty()
        {
            return DocId {
                doc: doc.to_string(),
                rev: Some(rev.to_string()),
            };
        }
        DocId {
            doc: stem.to_string(),
            rev: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_has_no_revision() {
        let id = DocId::from_file_name("rfc9949.html");
        assert_eq!(id.doc, "rfc9949");
        assert_eq!(id.rev, None);
    }

    #[test]
    fn draft_revision_is_split_off() {
        let id = DocId::from_file_name("draft-ietf-jsonpath-base-21.xml");
        assert_eq!(id.doc, "draft-ietf-jsonpath-base");
        assert_eq!(id.rev.as_deref(), Some("21"));
    }

    #[test]
    fn draft_without_revision_keeps_whole_stem() {
        let id = DocId::from_file_name("draft-foo-bar.txt");
        assert_eq!(id.doc, "draft-foo-bar");
        assert_eq!(id.rev, None);
        // Three digits is not a revision.
        let id = DocId::from_file_name("draft-foo-rfc2616-123.txt");
        assert_eq!(id.doc, "draft-foo-rfc2616-123");
        assert_eq!(id.rev, None);
    }

    #[test]
    fn non_draft_names_are_left_alone() {
        let id = DocId::from_file_name("1id-index.txt");
        assert_eq!(id.doc, "1id-index");
        assert_eq!(id.rev, None);
        let id = DocId::from_file_name("rfc-index.xml");
        assert_eq!(id.doc, "rfc-index");
        // No extension at all.
        assert_eq!(DocId::from_file_name("README").doc, "README");
    }

    #[test]
    fn format_by_extension() {
        assert_eq!(Format::from_file_name("a.TXT"), Some(Format::Txt));
        assert_eq!(Format::from_file_name("a.xml"), Some(Format::Xml));
        assert_eq!(Format::from_file_name("a.html"), Some(Format::Html));
        assert_eq!(Format::from_file_name("a.pdf"), None);
        assert_eq!(Format::from_file_name("a.txt.p7s"), None);
        assert_eq!(Format::from_file_name("README"), None);
    }
}
