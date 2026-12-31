/// The file that a Windows shortcut (`.lnk`) stands for, or nothing if it doesn't say so in Unicode.
pub fn shortcut_target(shortcut: &[u8]) -> Option<String> {
    let number = |bytes: &[u8]| bytes.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte));
    let mut rest = shortcut;
    // What comes next. A length that is too long ends it all.
    let mut take = |count: usize| {
        let (bytes, behind) = rest.split_at_checked(count)?;
        rest = behind;
        Some(bytes)
    };
    let head = take(0x4C).filter(|head| number(&head[..4]) == 0x4C)?;
    let flags = number(&head[20..24]);
    let has = |bit: u32| flags >> bit & 1 == 1;
    if !has(7) {
        return None;
    }
    if has(0) {
        let length = number(take(2)?);
        take(length)?;
    }
    if has(1) {
        // The length counts itself.
        let length = number(take(4)?).checked_sub(4)?;
        take(length)?;
    }
    let mut text = || {
        let count = number(take(2)?);
        let units: Vec<u16> = take(2 * count)?.chunks(2).map(|unit| number(unit) as u16).collect();
        String::from_utf16(&units).ok()
    };
    if has(2) {
        text()?;
    }
    let path = if has(3) { text()? } else { return None };
    let path = path.strip_prefix(".\\").unwrap_or(&path);
    // Without a folder to start from, the path is seen from the shortcut itself.
    Some(match has(4).then(&mut text).flatten() {
        Some(folder) => format!("{}\\{path}", folder.trim_end_matches('\\')),
        None => path.to_owned(),
    })
}
