use decimal::Decimal;
use ldraw::{DataLimit, LICENCES};
use tools::{Choice, Field, Kind, SettingValue, Unit, WrongSetting};

use super::{Appearance, Settings};

/// Where a preference stands on the screen with all settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// Who makes the parts.
    You,
    /// How the page looks.
    Look,
    /// What happens while working.
    Work,
}

impl Section {
    /// All of them in their order.
    pub const ALL: [Self; 3] = [Self::You, Self::Look, Self::Work];

    /// What people read.
    pub const fn title(self) -> &'static str {
        match self {
            Self::You => "In the header of new parts",
            Self::Look => "Look",
            Self::Work => "Working",
        }
    }
}

/// Something in [`Settings`] that can be shown and set by its name. The screen with all settings, the command line and
/// commands use it.
#[derive(Clone, Copy, Debug)]
pub struct Preference {
    /// Its name and which values it can have.
    pub field: Field,
    /// Where it stands.
    pub section: Section,
    /// What it was called in the original program, to find it by.
    pub formerly: &'static str,
    read: fn(&Settings) -> String,
    write: fn(&mut Settings, &str, &Kind) -> Option<()>,
}

impl Preference {
    /// The one with this name.
    pub fn named(id: &str) -> Result<&'static Self, WrongSetting> {
        PREFERENCES.iter().find(|known| known.field.id == id).ok_or_else(|| WrongSetting::unknown(id))
    }

    /// Its value as text.
    pub fn read(&self, settings: &Settings) -> String {
        (self.read)(settings)
    }

    /// Gives it another value.
    pub fn write(&self, settings: &mut Settings, value: &str) -> Result<(), WrongSetting> {
        (self.write)(settings, value, &self.field.kind).ok_or_else(|| self.field.wrong())
    }
}

pub(crate) const fn whole(least: u32, most: u32) -> Kind {
    Kind::Whole { least, most }
}

/// `section, place in the settings, "name", "label", kind, "help", "name in the original";`
macro_rules! preferences {
    ($($section:ident, $($place:ident).+, $id:literal, $label:literal, $kind:expr, $help:literal, $formerly:literal;)*) => {
        &[$(Preference {
            formerly: $formerly,
            field: Field::new($id, $label, $help, $kind),
            section: Section::$section,
            read: |settings| settings.$($place).+.write(),
            write: |settings, value, kind| {
                settings.$($place).+ = SettingValue::read(value, kind)?;
                Some(())
            },
        },)*]
    };
}

const LANGUAGES: Kind = Kind::Choice(&[Choice { id: "en", label: "English" }]);

const LICENCE: Kind = Kind::Suggested(&[
    Choice { id: LICENCES[0], label: "Free for everyone who names you (CC BY 4.0)" },
    Choice { id: LICENCES[2], label: "Free for everyone (CC0)" },
    Choice { id: LICENCES[1], label: "Free for everyone who names you (CC BY 2.0 and 4.0)" },
    Choice { id: LICENCES[3], label: "The old licence of LDraw.org (CCAL 2.0)" },
    Choice { id: LICENCES[4], label: "Not to be given away" },
]);

/// Everything in [`Settings`] that can be set by its name.
pub const PREFERENCES: &[Preference] = preferences! {
    You, author.name, "name", "Your name", Kind::Text, "", "Real name";
    You, author.user, "user", "Your name at LDraw.org", Kind::Text, "", "LDraw user name";
    You, author.licence, "licence", "Others may use your parts", LICENCE, "LDraw.org only takes parts that are free.", "License";
    Look, appearance, "theme", "Colours", Appearance::KIND, "", "Theme";
    Look, language, "language", "Language", LANGUAGES, "", "Locale";
    Look, icon_size, "icons", "Size of pictures on buttons", ICONS, "", "Set Icon Size";
    Look, sharpness, "sharpness", "Sharpness of the drawing", SHARPNESS, "More than 1 is finer and slower.", "Viewport scale factor";
    Look, palette, "palette", "Own colours", Kind::Colours, "Their numbers, or 0x2 and six digits for red, green and blue.", "Palette";
    Work, autosave, "autosave", "Save after so many minutes", whole(0, 10), "0 never saves by itself.", "Interval for auto-save";
    Work, pasted_is_free, "pasted-free", "Pasted shapes don't move their neighbours", Kind::Switch, "", "Disable Move Adjacent Data on paste (3D)";
    Work, pasted_text_is_free, "pasted-text-free", "Neither does pasted text", Kind::Switch, "", "Disable Move Adjacent Data on paste (text)";
    Work, compiles_subfiles, "live-subfiles", "Changed blocks of subfiles go to their files at once", Kind::Switch, "", "Automatic !LPE INLINE Parsing";
    Work, limits.warning, "quad-warning", "Bend of a quad that is worth a warning", BEND, "", "Coplanarity Warning Threshold";
    Work, limits.error, "quad-error", "Bend of a quad that is an error", BEND, "", "Coplanarity Error Threshold";
    Work, picture_limit, "picture-limit", "Largest picture in the text of a part, in KB", PICTURE, "", "File size limit for the !DATA meta command";
    Work, keeps_reviews, "keep-reviews", "Keep the files of a review", Kind::Switch, "", "Part Review: store locally";
    Work, review_views, "review-views", "Views for a review", whole(1, 4), "", "Part Review: number of 3D views";
};

const SHARPNESS: Kind = Kind::Number { least: Decimal::new(1, 1), most: Decimal::new(10, 0), unit: Unit::None };

const BEND: Kind = Kind::Number { least: Decimal::new(1, 2), most: Decimal::new(1_799_999, 4), unit: Unit::Angle };

const PICTURE: Kind = whole(DataLimit::RANGE[0], DataLimit::RANGE[1]);

const ICONS: Kind = Kind::Choice(&[
    Choice { id: "12", label: "12" },
    Choice { id: "16", label: "16" },
    Choice { id: "20", label: "20" },
    Choice { id: "24", label: "24" },
    Choice { id: "28", label: "28" },
    Choice { id: "32", label: "32" },
]);
