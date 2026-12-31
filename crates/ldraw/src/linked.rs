//! Files whose content stands in a part between commands that keep the reference, and the way back.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use decimal::Decimal;
use mesh::Placement;

use crate::inline::{ASIDE, COLOURED, INVERSION, LINK, LINK_END, Outside, Writer, moved_texture, names};
use crate::library::{Found, Layer};
use crate::meaning::tidy;
use crate::outline::{Drawn, Item, Outline};
use crate::solid::{Form, Solid};
use crate::texture::{BLOCK_END, beginning_block};
use crate::{Change, Colour, Document, Edit, Inlining, Kind, Library, LineId, Meaning, Reference};

/// What stands between the command that keeps a reference and the one that ends it.
struct Block {
    /// The position of the reference.
    link: usize,
    /// The position of the end, if there is one.
    end: Option<usize>,
    /// The positions of its lines. Of a block inside of it only the reference counts.
    lines: Vec<usize>,
}

/// All blocks of a part, those inside of others before them.
fn blocks(part: &Document) -> Vec<Block> {
    let (mut closed, mut open) = (Vec::new(), Vec::<Block>::new());
    for (at, line) in part.lines().enumerate() {
        if line.text().trim() == LINK_END {
            closed.extend(open.pop().map(|block| Block { end: Some(at), ..block }));
            continue;
        }
        open.iter_mut().rev().take(1).for_each(|block| block.lines.push(at));
        if line.text().trim().starts_with(LINK) {
            open.push(Block { link: at, end: None, lines: Vec::new() });
        }
    }
    closed.extend(open.into_iter().rev());
    closed
}

/// The Edit that brings back the references of linked files that some lines belong to.
pub fn restore(document: &Document, lines: &BTreeSet<LineId>) -> Edit {
    let link = |at: usize| document.line_at(at)?.text().trim().strip_prefix(LINK);
    let is_chosen = |at: usize| document.line_at(at).is_some_and(|line| lines.contains(&line.id()));
    let mut wanted = Vec::new();
    for block in blocks(document) {
        // Names of constants may stand for its numbers.
        let is_whole = |link: &&str| link.starts_with("1 ") && link.split_ascii_whitespace().count() > 14;
        let Some((end, text)) = block.end.zip(link(block.link).filter(is_whole)) else { continue };
        // A block inside of it comes back alone.
        let own = block.lines.into_iter().filter(|at| link(*at).is_none());
        if own.chain([block.link, end]).any(is_chosen) {
            // What is inside of it goes away with it.
            wanted.retain(|(other, _, _)| *other < block.link);
            wanted.push((block.link, end, text));
        }
    }
    let mut edit = Edit::default();
    for (start, end, link) in wanted {
        edit.changes.extend(asides(document, start).map(|(id, aside)| Change::Replace(id, aside)));
        edit.changes.extend(document.splice(start..end + 1, &[link]).changes);
    }
    edit
}

/// The lines before a block that were only for its reference, the nearest first, and what they said.
fn asides(part: &Document, block: usize) -> impl Iterator<Item = (LineId, String)> {
    let before = std::iter::successors(part.text_before(block), |(at, _)| part.text_before(*at));
    before.map_while(|(_, line)| {
        let aside = line.text().trim().strip_prefix(ASIDE)?;
        let is_for_next = Document::parse(aside).lines().all(|line| line.meaning().is_for_next());
        is_for_next.then(|| (line.id(), aside.to_owned()))
    })
}

/// A file of a library with the content that the block of a part gives it.
#[derive(Clone, Debug)]
pub struct Spread {
    /// Its place in a library, with `/` between folders.
    pub path: String,
    /// Its content.
    pub document: Document,
}

/// Turns every block that a linked file has in a part back into that file. Lines that nobody has changed since say what
/// they say in the file, to the letter. Blocks may be inside of others. Files that would stay the same are left out,
/// and so are blocks without an end or whose first line can't be used, together with those around them: the numbers of
/// these lines follow.
pub fn spread(part: &Document, library: &Library) -> (Vec<Spread>, Vec<usize>) {
    let opened = opened(part);
    let outline = Outline::new(&opened);
    let items = outline.items.iter().map(|item| (item.position, item)).collect();
    let (mut files, mut wrong) = (Vec::new(), BTreeSet::new());
    for Block { link, end, lines } in blocks(part) {
        let way = Way::new(&opened, &items, link);
        if way.is_none() || end.is_none() {
            wrong.insert(link + 1);
        } else if wrong.range(link + 1..).next().is_none() {
            files.extend(way.and_then(|way| way.back(&lines, library)));
        }
    }
    (files, wrong.into_iter().collect())
}

/// The part with the references of its blocks, each with what is said only about it. All lines keep their positions.
fn opened(part: &Document) -> Document {
    let mut edit = Edit::default();
    for (at, line) in part.lines().enumerate() {
        let Some(link) = line.text().trim().strip_prefix(LINK).filter(|link| link.starts_with("1 ")) else { continue };
        edit.changes.push(Change::Replace(line.id(), link.to_owned()));
        edit.changes.extend(asides(part, at).map(|(id, aside)| Change::Replace(id, aside)));
    }
    part.apply(&edit).map_or_else(|_| part.clone(), |applied| applied.document)
}

/// The line that turns a reference inside out together with the reference, or any other line alone.
struct Unit<T> {
    /// Where it comes from.
    from: T,
    texts: Vec<String>,
}

impl<T> Unit<T> {
    /// What tells which units say the same. The original program doesn't set aside what a file says about itself.
    fn key(&self) -> String {
        let plain =
            |text: &String| text.strip_prefix(ASIDE).filter(|rest| rest.starts_with("0 ")).unwrap_or(text).to_owned();
        self.texts.iter().map(plain).collect::<Vec<_>>().join("\n")
    }

    fn is_inverted(&self) -> bool {
        self.texts.len() > 1
    }
}

/// Puts lines together that only mean something together.
fn units<T>(lines: impl IntoIterator<Item = (T, String)>) -> Vec<Unit<T>> {
    let mut units: Vec<Unit<T>> = Vec::new();
    for (from, text) in lines {
        let text = text.trim().to_owned();
        match units.last_mut().filter(|last| last.texts == [INVERSION]) {
            Some(inversion) if text.starts_with("1 ") || text.starts_with("0 !: 1 ") => {
                inversion.from = from;
                inversion.texts.push(text);
            }
            _ => units.push(Unit { from, texts: vec![text] }),
        }
    }
    units
}

/// From a block back to its file.
struct Way<'a> {
    opened: &'a Document,
    items: &'a HashMap<usize, &'a Item>,
    link: LineId,
    reference: &'a Reference,
    outside: Outside,
}

impl<'a> Way<'a> {
    fn new(opened: &'a Document, items: &'a HashMap<usize, &'a Item>, link: usize) -> Option<Self> {
        let Some(Drawn::Reference(reference)) = Drawn::of(opened.line_at(link)?.meaning()) else { return None };
        let item = items.get(&link)?;
        Some(Self { opened, items, link: item.line, reference, outside: Outside::of(item, reference) })
    }

    /// The file, if it says something else than before.
    fn back(&self, lines: &[usize], library: &Library) -> Option<Spread> {
        let meanings = || lines.iter().filter_map(|at| Some(self.opened.line_at(*at)?.meaning()));
        // The original program leaves corners in the order of the file, and the lines that say so.
        let is_turned =
            !meanings().any(|meaning| matches!(meaning, Meaning::Facing(facing) if facing.certified.is_some()));
        let number = meanings().find_map(|meaning| match meaning {
            Meaning::Solid(solid) => solid.name()?.trim_end_matches(COLOURED).rsplit_once('-')?.1.parse().ok(),
            _ => None,
        });
        // What the block says if nobody has changed anything.
        let mut writer = Writer::new(library, Inlining::Linked, number.unwrap_or_default());
        let source = writer.enter(self.reference);
        if let Some(source) = &source {
            writer.content(source, &self.outside);
        }
        let written = units(writer.origins.into_iter().zip(writer.texts));
        let text = |at: usize| self.opened.line_at(at).map_or("", |line| line.text()).to_owned();
        // The picture that was only for the reference is around everything there.
        let picture = self.opened.statements_for(self.link).find(|line| matches!(line.meaning(), Meaning::Texture(_)));
        let lines = match (lines, picture.map(|line| beginning_block(line.text()))) {
            ([start, inner @ .., end], Some(picture)) if text(*start) == picture && text(*end) == BLOCK_END => inner,
            (all, _) => all,
        };
        let block = units(lines.iter().copied().map(|at| (at, text(at))));

        // A line of the file is still there if all is there that it became.
        let mut same = common(&written, &block);
        let count = |units: &mut dyn Iterator<Item = usize>| {
            let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
            units.for_each(|origin| *counts.entry(origin).or_default() += 1);
            counts
        };
        let needed = count(&mut written.iter().filter_map(|unit| unit.from));
        let there = count(&mut same.iter().filter_map(|(theirs, _)| written[*theirs].from));
        let is_whole = |origin: &usize| needed.get(origin) == there.get(origin);
        same.retain(|(theirs, _)| written[*theirs].from.is_none_or(|origin| is_whole(&origin)));

        let mut file = Restored { way: self, is_turned, lines: Vec::new(), clockwise: None };
        let source = source.as_ref().map(|source| source.document());
        let gone = self.gone(source, &needed, &is_whole);
        // New lines go where the first line is that they replace, or else right behind the last one that is still there.
        let (mut ours, mut theirs, mut from) = (0, 0, 0);
        let end = source.map_or(0, Document::len);
        for (next_theirs, next_ours) in same.iter().copied().chain([(written.len(), block.len())]) {
            let replaced =
                written[theirs..next_theirs].iter().find_map(|unit| unit.from.filter(|at| gone.contains(at)));
            let place = replaced.unwrap_or(from).max(from);
            file.keep(source, from..place, &gone);
            block[ours..next_ours].iter().for_each(|unit| file.bring(unit));
            let next = written.get(next_theirs).map_or(Some(end), |unit| unit.from);
            from = place;
            if let Some(next) = next {
                let to = (next + 1).min(end).max(place);
                file.keep(source, place..to, &gone);
                from = to;
            }
            (theirs, ours) = (next_theirs + 1, next_ours + 1);
        }
        let document = Document::parse(&file.lines.join("\r\n"));
        if source.is_some_and(|source| *source == document) {
            return None;
        }
        Some(Spread { path: self.path(library, &document), document })
    }

    /// The lines of the file that aren't in the block any more. What nobody sees there stays, but what turned a
    /// reference inside out goes with that.
    fn gone(
        &self,
        source: Option<&Document>,
        needed: &BTreeMap<usize, usize>,
        is_whole: &dyn Fn(&usize) -> bool,
    ) -> BTreeSet<usize> {
        let lost = needed.keys().copied().filter(|origin| !is_whole(origin));
        let with_statements = lost.flat_map(|at| {
            let source = source.into_iter();
            let line = source.clone().filter_map(move |source| source.line_at(at));
            let before = source.zip(line).flat_map(|(source, line)| {
                source.statements_for(line.id()).filter_map(|line| source.position(line.id()))
            });
            before.filter(|before| !needed.contains_key(before)).chain([at]).collect::<Vec<_>>()
        });
        with_statements.collect()
    }

    /// Where the file is, or where one of this name belongs.
    fn path(&self, library: &Library, document: &Document) -> String {
        if let Found::Here(file, _) = library.find(&self.reference.name)
            && file.layer != Layer::Beside
        {
            return file.path.to_string();
        }
        let name = self.reference.name.replace('\\', "/");
        let is_form = ["48/", "8/"].iter().any(|folder| name.starts_with(folder))
            || document.lines().any(|line| Kind::of_header(line.text()).is_some_and(Kind::is_primitive));
        if is_form { Kind::Primitive } else { Kind::Part }.path(&name)
    }
}

/// The units that are in both, as many as it takes no search to find in the same order.
fn common<A, B>(one: &[Unit<A>], other: &[Unit<B>]) -> Vec<(usize, usize)> {
    let mut places: HashMap<String, Vec<usize>> = HashMap::new();
    one.iter().enumerate().rev().for_each(|(at, unit)| places.entry(unit.key()).or_default().push(at));
    let pairs = other.iter().enumerate().filter_map(|(at, unit)| Some((places.get_mut(&unit.key())?.pop()?, at)));
    let pairs: Vec<(usize, usize)> = pairs.collect();
    // The longest run of them in which both go up: for each length the pair that ends it soonest, and the one before.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; pairs.len()];
    for (at, (place, _)) in pairs.iter().enumerate() {
        let length = ends.partition_point(|end| pairs[*end].0 < *place);
        before[at] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length == ends.len() { ends.push(at) } else { ends[length] = at }
    }
    let mut run: Vec<_> = std::iter::successors(ends.last().copied(), |at| before[*at]).map(|at| pairs[at]).collect();
    run.reverse();
    run
}

/// A file while its lines come back from a block.
struct Restored<'a> {
    way: &'a Way<'a>,
    /// Whether corners are in the block as they are seen there.
    is_turned: bool,
    lines: Vec<String>,
    /// Which way corners go around the front so far.
    clockwise: Option<bool>,
}

impl Restored<'_> {
    fn push(&mut self, text: String, meaning: &Meaning) {
        if let Meaning::Facing(facing) = meaning {
            self.clockwise = facing.clockwise_after(self.clockwise);
        }
        self.lines.push(text);
    }

    /// Lines of the file as they are.
    fn keep(&mut self, source: Option<&Document>, positions: std::ops::Range<usize>, gone: &BTreeSet<usize>) {
        let lines = positions.filter(|at| !gone.contains(at)).filter_map(|at| source?.line_at(at));
        lines.for_each(|line| self.push(line.text().to_owned(), line.meaning()));
    }

    /// Something of the block, as it is in the file.
    fn bring(&mut self, unit: &Unit<usize>) {
        let way = self.way;
        let Some(line) = way.opened.line_at(unit.from) else { return };
        let Some(back) = way.reference.placement.inverse() else {
            return self.push(line.text().to_owned(), line.meaning());
        };
        let colour = |colour: Colour| if colour == way.reference.colour { Colour::MAIN } else { colour };
        let is_inverted = way.outside.is_inverted && self.is_turned;
        match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) => {
                let mut shape = shape.clone().map(|point| (back * point).map(tidy));
                shape.colour = colour(shape.colour);
                let here = way.items.get(&unit.from).and_then(|item| item.clockwise).unwrap_or_default();
                let turns = self.clockwise.is_some_and(|there| here ^ way.outside.context.inverted != there);
                if turns && self.is_turned && shape.kind().is_face() {
                    shape.flip();
                }
                self.lines.push(line.with_drawn(shape));
            }
            Some(Drawn::Reference(inner)) => {
                if unit.is_inverted() != is_inverted {
                    self.lines.push(INVERSION.to_owned());
                }
                let mut placement = back * inner.placement;
                placement.offset = placement.offset.map(tidy);
                self.lines.push(line.with_drawn(Reference {
                    colour: colour(inner.colour),
                    placement,
                    name: inner.name.clone(),
                }));
            }
            _ => match line.meaning() {
                Meaning::Solid(solid) => {
                    let mut solid = (**solid).clone();
                    if let Solid::Copy { name, placement, .. } = &solid
                        && name.ends_with(COLOURED)
                        && *placement == Placement::IDENTITY
                    {
                        return;
                    }
                    solid_back(&mut solid, &back, &way.reference.placement);
                    self.lines.push(solid.to_string());
                }
                Meaning::Texture(command) => self.lines.push(moved_texture(command, line.text(), &back)),
                _ => {
                    let own = line.text().trim_start().strip_prefix(ASIDE).filter(|rest| rest.starts_with("0 "));
                    let own = Document::parse(own.unwrap_or(line.text()));
                    own.lines().for_each(|line| self.push(line.text().to_owned(), line.meaning()));
                }
            },
        }
    }
}

/// A body with the name and the place that it has in its file.
fn solid_back(solid: &mut Solid, back: &Placement<Decimal>, place: &Placement<Decimal>) {
    for name in names(solid) {
        let own =
            name.trim_end_matches(COLOURED).rsplit_once('-').filter(|(_, number)| number.parse::<usize>().is_ok());
        if let Some((own, _)) = own {
            *name = own.to_owned();
        }
    }
    match solid {
        Solid::Body { form, placement, .. } if !matches!(form, Form::Mesh | Form::Extrusion) => {
            *placement = *back * *placement;
        }
        Solid::Body { placement, .. } | Solid::Copy { placement, .. } => *placement = *back * *placement * *place,
        _ => {}
    }
}
