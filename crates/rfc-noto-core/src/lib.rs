//! Shared pieces of the rfc-noto tools: document naming, text decoding, non-ASCII
//! character counting, finding the people whose names are written in Han characters, and
//! the record format the scanner writes and the font builder reads.

pub mod chars;
pub mod decode;
pub mod doc;
pub mod lang;
pub mod people;
pub mod record;
pub mod runs;

pub use chars::count_non_ascii;
pub use decode::{Decoded, decode};
pub use doc::{DocId, Format, Source};
pub use lang::{RunLangs, is_cjk_language, lang_runs};
pub use people::{HanPerson, han_people};
pub use record::{CharCounts, DocRecord, FileRecord, format_codepoint, parse_codepoint};
pub use runs::{RunCollector, RunCounts, cjk_runs, is_cjk_letter};
