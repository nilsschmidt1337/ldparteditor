//! Pictures in the text of a part itself, see [`write_data`].

use ldraw::{Document, Meaning, Outline, read_data, write_data};

use crate::command::show;
use crate::{Done, Editor, Keys, Problem, Show, Tab, Viewing};

impl Editor {
    /// Puts a picture file into the text of the part, where surfaces find it by its name. Any file is taken, as other
    /// programs may show more kinds, but it says so if this one can't.
    pub fn embed_picture(&mut self, viewing: &mut Viewing, name: &str, content: &[u8]) -> Result<Done, Problem> {
        let limit = self.picture_limit;
        let lines = write_data(name, content, limit).ok_or(Problem::PictureSize(limit))?;
        let span = self.insert_text(lines.strip_suffix('\n').unwrap_or(&lines))?;
        viewing.writing.show = Some(Show::new(span, Keys::Text));
        show(viewing, Tab::Text)?;
        let is_shown =
            Outline::new(&Document::parse(&lines)).pictures.values().all(|text| read_data(text, limit).is_some());
        Ok((!is_shown).then_some("It is in the text, but it can't be shown here. Only simple PNG files can").into())
    }

    /// The pictures that begin in the lines commands work on, with safe names for files.
    pub(crate) fn embedded_pictures(&self) -> Result<Vec<(String, Vec<u8>)>, Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let pictures = Outline::new(part.document()).pictures;
        let names = part.marked().iter().filter_map(|line| match part.document().line(*line)?.meaning() {
            Meaning::PictureData(name) => Some(&**name),
            _ => None,
        });
        let read = |name: &str| {
            let content = pictures.get(name).and_then(|text| read_data(text, self.picture_limit));
            let content = content.ok_or(Problem::NoPicture(self.picture_limit))?;
            Ok::<_, Problem>((file_name(name), content))
        };
        let found: Vec<_> = names.map(read).collect::<Result<_, _>>()?;
        if found.is_empty() { Err(Problem::Nothing("picture")) } else { Ok(found) }
    }
}

/// The name without folders and with the ending of pictures, so it can neither lead elsewhere nor be a program.
fn file_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    if name.to_ascii_lowercase().ends_with(".png") { name.to_owned() } else { format!("{name}.png") }
}
