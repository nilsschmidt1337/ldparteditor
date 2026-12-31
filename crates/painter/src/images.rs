use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{DataLimit, FileKey, FoundPicture, Library, Method, Outline, Picture, Projection, read_data};
use mesh::Placement;
use viewport::{Decal, Image};

/// A picture and where it is in the file that puts it there.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    pub decal: Arc<Decal>,
    /// From the coordinates of the file to those of the picture.
    pub placement: Placement,
}

/// The pictures that are shown somewhere, by what they are made from. So each is made once, however often it is used,
/// and a new one takes its place as soon as its content is another one.
#[derive(Default)]
pub struct Images(Vec<Known>);

struct Known {
    source: Source,
    /// Nothing if it is broken.
    image: Option<Arc<Image>>,
    /// Whether somebody asked for it since the last [`Images::clean`].
    is_asked: bool,
}

enum Source {
    /// Text in a file, and how large it may be.
    Data(String, DataLimit),
    File(Arc<Picture>),
}

impl Images {
    /// Forgets those that nobody shows any more.
    pub fn clean(&mut self) {
        self.0.retain_mut(|known| {
            let is_held = known.image.as_ref().is_some_and(|image| Arc::strong_count(image) > 1);
            std::mem::take(&mut known.is_asked) || is_held
        });
    }

    /// The pictures on surfaces of a file, in the order of [`Outline::textures`]. Nothing for those that are missing.
    pub fn prints(
        &mut self,
        outline: &Outline,
        library: &Library,
        limit: DataLimit,
        missing: &mut BTreeSet<FileKey>,
    ) -> Vec<Option<Arc<Print>>> {
        let mut find = |name: &String| match outline.pictures.get(name.as_str()) {
            Some(text) => self.embedded(text, limit),
            None => self.find(library, name, missing),
        };
        let mut print = |projection: &Arc<Projection>| {
            let gloss = projection.gloss.as_ref().and_then(&mut find);
            let decal = Decal {
                picture: find(&projection.picture)?,
                gloss,
                projection: match projection.method {
                    Method::Planar => viewport::Projection::Planar,
                    Method::Cylindrical { angle } => viewport::Projection::Cylindrical { angle: angle.to_f32() },
                    Method::Spherical { across, along } => {
                        viewport::Projection::Spherical { across: across.to_f32(), along: along.to_f32() }
                    }
                },
                is_material: true,
            };
            Some(Arc::new(Print { decal: Arc::new(decal), placement: projection.placement()? }))
        };
        outline.textures.iter().map(&mut print).collect()
    }

    /// The picture with this name.
    pub fn find(&mut self, library: &Library, name: &str, missing: &mut BTreeSet<FileKey>) -> Option<Arc<Image>> {
        match library.pictures.find(name) {
            FoundPicture::Here(picture) => {
                let is_it = |source: &Source| matches!(source, Source::File(known) if Arc::ptr_eq(known, &picture));
                self.known(is_it, || (Source::File(Arc::clone(&picture)), Some(Picture::clone(&picture))))
            }
            FoundPicture::NotLoaded(file) => {
                missing.insert(file);
                None
            }
            FoundPicture::Broken | FoundPicture::Missing => None,
        }
    }

    fn embedded(&mut self, text: &str, limit: DataLimit) -> Option<Arc<Image>> {
        self.known(
            |source| matches!(source, Source::Data(known, within) if known == text && *within == limit),
            || {
                let picture = read_data(text, limit).and_then(|bytes| Picture::read(&bytes));
                (Source::Data(text.to_owned(), limit), picture)
            },
        )
    }

    fn known(
        &mut self,
        is_it: impl Fn(&Source) -> bool,
        read: impl FnOnce() -> (Source, Option<Picture>),
    ) -> Option<Arc<Image>> {
        let at = self.0.iter().position(|known| is_it(&known.source)).unwrap_or_else(|| {
            let (source, picture) = read();
            let image = picture.and_then(|picture| Image::new(picture.width, picture.height, picture.pixels));
            self.0.push(Known { source, image: image.map(Arc::new), is_asked: true });
            self.0.len() - 1
        });
        self.0[at].is_asked = true;
        self.0[at].image.clone()
    }
}
