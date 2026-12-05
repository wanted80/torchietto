//! Canonical decomposition for output-path comparison. Published names retain their spelling.
mod data;

fn combining_class(c: char) -> u8 {
    let n = u32::from(c);
    let i = data::COMBINING.partition_point(|&(_, end, _)| end < n);
    data::COMBINING
        .get(i)
        .filter(|&&(start, _, _)| start <= n)
        .map_or(0, |&(_, _, class)| class)
}

pub(super) fn comparison_key(path: &str) -> String {
    if path.is_ascii() {
        return path.to_ascii_lowercase();
    }
    let mut decomposed = Vec::new();
    for c in path.chars() {
        let n = u32::from(c);
        if (0xac00..=0xd7a3).contains(&n) {
            // UAX #15 Hangul decomposition into leading, vowel and optional trailing Jamo.
            let index = n - 0xac00;
            let trailing = index % 28;
            let jamo = [
                Some(0x1100 + index / 588),
                Some(0x1161 + index % 588 / 28),
                (trailing != 0).then_some(0x11a7 + trailing),
            ];
            decomposed.extend(jamo.into_iter().flatten().filter_map(char::from_u32));
        } else if let Ok(i) = data::NFD.binary_search_by_key(&n, |&(cp, _)| cp) {
            decomposed.extend(data::NFD[i].1.chars());
        } else {
            decomposed.push(c);
        }
    }
    // A starter (class zero) terminates each run. Equal classes retain source order.
    let mut start = 0;
    for i in 0..decomposed.len() {
        if combining_class(decomposed[i]) == 0 {
            decomposed[start..i].sort_by_key(|&c| combining_class(c));
            start = i + 1;
        }
    }
    decomposed[start..].sort_by_key(|&c| combining_class(c));
    decomposed.into_iter().collect::<String>().to_lowercase()
}

#[cfg(test)]
#[path = "tests/unicode_path.rs"]
mod tests;
