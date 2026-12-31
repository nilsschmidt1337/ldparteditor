use ldraw::{Author, Change, Document, Edit, HeaderField, Kind, LICENCES};

/// The first lines of a new file. A title of a subpart gets the `~` that keeps it out of lists of parts.
pub(super) fn header(author: &Author, kind: Kind, name: &str, title: &str) -> Vec<String> {
    let mark = if kind == Kind::Subpart && !title.starts_with('~') { "~" } else { "" };
    let licence = if author.licence.is_empty() { LICENCES[0] } else { &author.licence };
    vec![
        format!("0 {mark}{title}"),
        HeaderField::Name.line(&format!("{}{name}", kind.prefix())),
        HeaderField::Author.line(&author.to_string()),
        HeaderField::Kind.line(kind.header()),
        HeaderField::Licence.line(licence),
        String::new(),
    ]
}

/// A part with nothing but its header.
pub fn new_part(author: &Author, kind: Kind, name: &str, title: &str) -> Document {
    let mut lines = header(author, kind, name, title);
    lines.extend(["0 BFC CERTIFY CCW", "", ""].map(str::to_owned));
    Document::parse(&lines.join("\r\n"))
}

/// How far the header reaches at most.
const HEADER: usize = 10;

/// Lets the header of a part say its new name and what it is now.
pub fn renamed(document: &Document, kind: Kind, name: &str) -> Edit {
    if document.len() < 2 {
        return Edit::default();
    }
    let new = |text: &str| -> Option<String> {
        let words: Vec<&str> = text.split_ascii_whitespace().take(2).collect();
        match words[..] {
            ["0", "Name:"] => Some(format!("0 Name: {}{name}", kind.prefix())),
            ["0", "!LDRAW_ORG"] if text.contains("Flexible_Section") && kind == Kind::Part => {
                Some("0 !LDRAW_ORG Unofficial_Part Flexible_Section".into())
            }
            ["0", "!LDRAW_ORG"] if kind == Kind::Part && Kind::of_header(text) == Some(Kind::Part) => None,
            ["0", "!LDRAW_ORG"] => Some(format!("0 !LDRAW_ORG {}", kind.header())),
            _ => None,
        }
    };
    let lines = document.lines().take(HEADER);
    lines.filter_map(|line| Some(Change::Replace(line.id(), new(line.text())?))).collect()
}
