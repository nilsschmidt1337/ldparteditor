//! Reads the file `settings.gz` of the original program: objects as Java writes them, compressed with GZIP.

use std::borrow::Cow;
use std::rc::Rc;

use ldraw::Colour;
use ldraw::primitive::Quality;
use tools::SettingValue;

use super::{Appearance, OwnColours, Preference, Settings};
use crate::commands;
use store::inflate;

/// No settings are larger than this.
const LARGEST: usize = 8 << 20;
/// How deep values may be inside of others, and how many classes one may extend.
const DEEPEST: usize = 64;

/// The settings that both programs have. Nothing if the file isn't one of the original.
pub fn read(file: &[u8]) -> Option<Settings> {
    let stream = unzip(file)?;
    let mut from = Reader { rest: stream.strip_prefix(b"\xAC\xED\x00\x05")?, known: Vec::new(), depth: 0 };
    // The states of the windows come first. Every version of the settings had a user name.
    let state = loop {
        let state = from.value()?;
        if from.text(from.field(state, "ldrawUserName")).is_some() {
            break state;
        }
    };
    let mut settings = Settings { is_set_up: true, ..Settings::default() };
    let field = |name: &str| from.field(state, name);
    let text = |name: &str| from.text(field(name)).map(|text| text.trim().to_owned());
    let number = |name: &str, meaning: fn(f64) -> f64| Some(meaning(field(name).number()?).to_string());
    // These say what is off.
    let switch = |name: &str| Some((field(name).number()? == 0.0).to_string());
    let theme = text("theming").map(|name| name.to_lowercase()).filter(|name| name != "default");
    let values = [
        ("name", text("realUserName")),
        ("user", text("ldrawUserName")),
        ("licence", text("license").and_then(|line| Some(line.strip_prefix("0 !LICENSE")?.trim().to_owned()))),
        ("theme", theme.or_else(|| Some(Appearance::System.write()))),
        ("icons", number("iconSize", |size| if size < 0.0 { 12.0 } else { 16.0 + 4.0 * size })),
        ("sharpness", number("viewportScaleFactor", |factor| if factor < 0.001 { 1.0 } else { factor })),
        ("autosave", number("autosaveIntervalInMinutes", f64::round)),
        ("pasted-free", switch("disableMAD3D")),
        ("pasted-text-free", switch("disableMADtext")),
        (
            "live-subfiles",
            from.field(field("syncWithLpeInline"), "value").number().map(|is_on| (is_on != 0.0).to_string()),
        ),
        ("quad-warning", number("coplanarityAngleWarning", |angle| if angle < 0.001 { 1.0 } else { angle })),
        ("quad-error", number("coplanarityAngleError", |angle| if angle < 0.001 { 3.0 } else { angle })),
        ("picture-limit", number("dataFileSizeLimit", |limit| limit)),
        ("keep-reviews", switch("partReviewStoreLocalFiles")),
        ("review-views", number("partReview3dViewCount", |views| if views <= 0.0 { 4.0 } else { views })),
    ];
    for (name, value) in values {
        if let (Some(value), Ok(preference)) = (value, Preference::named(name))
            && let Err(error) = preference.write(&mut settings, &value)
        {
            tracing::debug!(%error, "a setting of the original doesn't fit");
        }
    }
    if let Some(edges) = field("primitiveSubstitutionQuality").number().filter(|edges| *edges > 0.0) {
        settings.viewing.quality = Quality::new(edges as u32);
    }
    let palette: Vec<Colour> =
        from.items(field("userPalette")).iter().filter_map(|value| from.colour(*value)).collect();
    if !palette.is_empty() {
        settings.palette = OwnColours(palette);
    }
    for (keys, tasks) in [("key3DKeys", "key3DTasks"), ("keyTextKeys", "keyTextTasks")] {
        for (key, task) in from.items(field(keys)).iter().zip(from.items(field(tasks))) {
            if let (Some(keys), Some(task)) = (from.text(*key).and_then(|key| keys_of(&key)), from.text(*task)) {
                take_keys(&mut settings, keys, &task);
            }
        }
    }
    Some(settings)
}

/// Finds the command that does the same as a task of the original, by its name.
fn take_keys(settings: &mut Settings, keys: String, task: &str) {
    let words = |text: &str| text.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let task = words(["EDITORTEXT_", "RENDERMODE_"].iter().find_map(|kind| task.strip_prefix(kind)).unwrap_or(task));
    let same = |name: &str| words(name).split_whitespace().eq(task.split_whitespace());
    let command = commands()
        .find(|command| same(command.id) || same(command.title) || command.formerly.iter().any(|name| same(name)));
    if let Some(command) = command.filter(|command| !command.keys.contains(&&*keys)) {
        settings.keys.insert(command.id.to_owned(), vec![keys]);
    }
}

/// The keys as commands name them, from the number of a key and the names of those that are held, for example
/// `127+Ctrl`. The original also has names for all of them, but in the language of its user.
fn keys_of(stored: &str) -> Option<String> {
    /// What stands before the numbers of keys without a sign, as SWT counts them.
    const NO_SIGN: u32 = 1 << 24;
    let mut stored = stored.split('+');
    let code: u32 = stored.next()?.parse().ok()?;
    let held: Vec<&str> = stored.map(|name| if name == "Cmd" { "Ctrl" } else { name }).collect();
    let key = match code.checked_sub(NO_SIGN) {
        Some(at @ 1..=9) => {
            let names =
                ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End", "Insert"];
            names[at as usize - 1].to_owned()
        }
        Some(at @ 10..=29) => format!("F{}", at - 9),
        // The number block has its signs and digits where ASCII has them.
        Some(at @ 48..=57) => format!("Num{}", at - 48),
        Some(at @ 42..=61) => char::from_u32(at)?.to_string(),
        Some(_) => return None,
        None => match code {
            8 => "Backspace".to_owned(),
            9 => "Tab".to_owned(),
            13 => "Enter".to_owned(),
            27 => "Escape".to_owned(),
            127 => "Delete".to_owned(),
            // Keys that are only held have larger numbers than any sign on a key.
            _ => char::from_u32(code).filter(|sign| code < 1 << 16 && !sign.is_control())?.to_uppercase().collect(),
        },
    };
    let held = ["Ctrl", "Alt", "Shift"].into_iter().filter(|name| held.contains(name));
    Some(held.map(str::to_owned).chain([key]).collect::<Vec<_>>().join("+"))
}

fn unzip(file: &[u8]) -> Option<Vec<u8>> {
    let head = file.get(..10).filter(|head| head.starts_with(b"\x1F\x8B\x08"))?;
    // Java writes no name and no comment.
    if head[3] != 0 {
        return None;
    }
    inflate(&file[10..], LARGEST)
}

/// Something a Java program wrote.
#[derive(Clone, Copy, Debug)]
enum Value {
    /// Nothing, or something that no setting needs.
    None,
    Number(f64),
    /// One of those the stream can refer to later, by its place among them.
    Known(usize),
}

/// What is behind a [`Value::Known`]. Names and texts are pieces of the stream.
#[derive(Debug)]
enum Thing<'a> {
    /// It isn't read yet.
    Open,
    /// Also the name of a value of an `enum`.
    Text(&'a [u8]),
    List(Vec<Value>),
    /// The fields of an object, and what its classes wrote by themselves.
    Object(Vec<(&'a [u8], Value)>, Vec<Value>),
    Class(Rc<Class<'a>>),
}

/// How the objects of a class are written.
#[derive(Debug)]
struct Class<'a> {
    name: &'a [u8],
    flags: u64,
    /// The type and the name of each field.
    fields: Vec<(u8, &'a [u8])>,
    /// Another class, or nothing.
    parent: Value,
}

impl Value {
    const fn number(self) -> Option<f64> {
        if let Self::Number(number) = self { Some(number) } else { None }
    }
}

struct Reader<'a> {
    rest: &'a [u8],
    known: Vec<Thing<'a>>,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn get(&self, value: Value) -> &Thing<'a> {
        if let Value::Known(at) = value { self.known.get(at).unwrap_or(&Thing::Open) } else { &Thing::Open }
    }

    fn field(&self, of: Value, name: &str) -> Value {
        let Thing::Object(fields, _) = self.get(of) else { return Value::None };
        fields.iter().find(|(known, _)| *known == name.as_bytes()).map_or(Value::None, |(_, value)| *value)
    }

    fn items(&self, of: Value) -> &[Value] {
        if let Thing::List(items) | Thing::Object(_, items) = self.get(of) { items } else { &[] }
    }

    fn text(&self, value: Value) -> Option<Cow<'a, str>> {
        if let Thing::Text(text) = self.get(value) { Some(String::from_utf8_lossy(text)) } else { None }
    }

    fn colour(&self, value: Value) -> Option<Colour> {
        let code = self.field(value, "colourNumber").number()?;
        let channel = |name: &str| Some((self.field(value, name).number()? * 255.0).round() as u8);
        if code >= 0.0 {
            return Some(Colour::Code(code as u32));
        }
        Some(Colour::Direct([channel("r")?, channel("g")?, channel("b")?]))
    }

    fn take(&mut self, count: u64) -> Option<&'a [u8]> {
        let (bytes, rest) = self.rest.split_at_checked(count.try_into().ok()?)?;
        self.rest = rest;
        Some(bytes)
    }

    fn number(&mut self, bytes: u64) -> Option<u64> {
        Some(self.take(bytes)?.iter().fold(0, |sum, byte| sum << 8 | u64::from(*byte)))
    }

    fn string(&mut self) -> Option<&'a [u8]> {
        let length = self.number(2)?;
        self.take(length)
    }

    /// Something that is no plain number.
    fn value(&mut self) -> Option<Value> {
        self.depth += 1;
        let value = if self.depth > DEEPEST { None } else { self.entry() };
        self.depth -= 1;
        value
    }

    fn entry(&mut self) -> Option<Value> {
        let kind = self.number(1)?;
        // A class begins with its name, and whatever has one with its class.
        let (name, class) = match kind {
            0x70 => return Some(Value::None),
            0x71 => return Some(Value::Known(self.number(4)?.checked_sub(0x7E_0000)?.try_into().ok()?)),
            0x72 => (self.string()?, Value::None),
            0x74 => (&[][..], Value::None),
            _ => (&[][..], self.value()?),
        };
        if kind == 0x72 {
            self.take(8)?;
        }
        let at = self.known.len();
        self.known.push(Thing::Open);
        self.known[at] = match kind {
            0x72 => {
                let (flags, count) = (self.number(1)?, self.number(2)?);
                let mut fields = Vec::new();
                for _ in 0..count {
                    let kind = self.number(1)? as u8;
                    fields.push((kind, self.string()?));
                    if matches!(kind, b'L' | b'[') {
                        self.value()?;
                    }
                }
                self.extra(&mut Vec::new())?;
                Thing::Class(Rc::new(Class { name, flags, fields, parent: self.value()? }))
            }
            0x73 => self.object(class)?,
            0x74 => Thing::Text(self.string()?),
            0x75 => {
                let kind = *self.class(class)?.name.get(1)?;
                let count = self.number(4)?;
                Thing::List((0..count).map(|_| self.typed(kind)).collect::<Option<_>>()?)
            }
            0x7E => {
                let name = self.value()?;
                let Thing::Text(name) = self.get(name) else { return None };
                Thing::Text(name)
            }
            _ => return None,
        };
        Some(Value::Known(at))
    }

    fn class(&self, value: Value) -> Option<Rc<Class<'a>>> {
        if let Thing::Class(class) = self.get(value) { Some(Rc::clone(class)) } else { None }
    }

    /// The fields of an object, those of the classes that its class extends first.
    fn object(&mut self, class: Value) -> Option<Thing<'a>> {
        let classes = std::iter::successors(self.class(class), |class| self.class(class.parent));
        let classes: Vec<_> = classes.take(DEEPEST).collect();
        let (mut fields, mut extra) = (Vec::new(), Vec::new());
        for class in classes.into_iter().rev() {
            // Classes that write everything by themselves can't be read without knowing them.
            if class.flags & 2 == 0 {
                return None;
            }
            for (kind, name) in &class.fields {
                fields.push((*name, self.typed(*kind)?));
            }
            if class.flags & 1 != 0 {
                self.extra(&mut extra)?;
            }
        }
        Some(Thing::Object(fields, extra))
    }

    /// Something of a type that is known by its letter.
    fn typed(&mut self, kind: u8) -> Option<Value> {
        Some(Value::Number(match kind {
            b'B' => f64::from(self.number(1)? as i8),
            b'Z' => f64::from(self.number(1)? as u8),
            b'C' => f64::from(self.number(2)? as u16),
            b'S' => f64::from(self.number(2)? as i16),
            b'I' => f64::from(self.number(4)? as i32),
            b'J' => self.number(8)? as i64 as f64,
            b'F' => f64::from(f32::from_bits(self.number(4)? as u32)),
            b'D' => f64::from_bits(self.number(8)?),
            b'L' | b'[' => return self.value(),
            _ => return None,
        }))
    }

    /// What a class wrote by itself: bytes, which only the class understands, and values.
    fn extra(&mut self, values: &mut Vec<Value>) -> Option<()> {
        loop {
            let bytes = match *self.rest.first()? {
                0x77 => 1,
                0x7A => 4,
                0x78 => return self.take(1).map(drop),
                _ => {
                    values.push(self.value()?);
                    continue;
                }
            };
            self.take(1)?;
            let length = self.number(bytes)?;
            self.take(length)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::keys_of;

    #[test]
    fn keys_of_the_original_are_named_like_browsers_do() {
        for (stored, keys) in [
            ("127", Some("Delete")),
            ("8+Cmd", Some("Ctrl+Backspace")),
            ("122+Shift+Ctrl", Some("Ctrl+Shift+Z")),
            ("99+Ctrl+Alt", Some("Ctrl+Alt+C")),
            ("43", Some("+")),
            ("228", Some("Ä")),
            ("16777217+Alt", Some("Alt+ArrowUp")),
            ("16777222", Some("PageDown")),
            ("16777226", Some("F1")),
            ("16777237", Some("F12")),
            ("16777264+Ctrl", Some("Ctrl+Num0")),
            ("16777259", Some("+")),
            ("131072+Ctrl", None),
            ("Strg", None),
        ] {
            assert_eq!(keys_of(stored).as_deref(), keys, "{stored}");
        }
    }
}
