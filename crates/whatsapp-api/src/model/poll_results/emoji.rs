//! Android 2.26.43.72 Jue.A01 for whole, valid Unicode labels.
mod table;
use table::{EDGES, NODES};

// 1cd.A00(reader, false). A failed transition uses only the current
// node's fallback, even when an earlier prefix had a valid match.
pub(in crate::model) fn width(input: impl Iterator<Item = char>) -> u8 {
    let mut node = 0;
    for c in input {
        let (start, fallback) = NODES[node];
        let edges = &EDGES[start as usize..NODES[node + 1].0 as usize];
        let Ok(index) = edges.binary_search_by_key(&(c as u32), |edge| edge.0) else {
            return fallback;
        };
        let next = edges[index].1;
        if next < 0 {
            return (-next) as u8;
        }
        node = next as usize;
    }
    NODES[node].1
}

pub(super) fn count(label: &str) -> usize {
    let mut chars = label.chars().peekable();
    let mut total = 0;
    while chars.clone().next().is_some() {
        total += 1;
        // 1cc.A03 consumes one scalar on a miss. A04 skips internal
        // U+FE0F and absorbs one trailing selector only on a match.
        let n = width(chars.clone());
        if n == 0 {
            chars.next();
        } else {
            for _ in 0..n {
                chars.find(|&c| c != '\u{fe0f}');
            }
            chars.next_if_eq(&'\u{fe0f}');
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_label_sequences() {
        for s in ["👩‍💻", "👨‍👩‍👧‍👦", "👍🏽", "🇮🇹", "1️⃣", "❤️", "1\u{20e3}"]
        {
            assert_eq!(count(s), 1, "{s:?}");
        }
        for s in [
            "e\u{301}",
            "a\u{fe0f}",
            "❤️\u{fe0f}",
            "1\u{fe0e}\u{20e3}",
            "👩‍",
        ] {
            assert_eq!(count(s), 2, "{s:?}");
        }
        assert_eq!(count(""), 0);
        assert_eq!(count("👩‍💻\0🇮🇹A"), 4);
    }

    #[test]
    fn all_android_sequence_paths_have_valid_widths() {
        fn walk(node: usize, path: &mut String) -> usize {
            let (start, fallback) = NODES[node];
            assert_eq!(width(path.chars()), fallback);
            let mut matches = usize::from(fallback > 0);
            let edges = &EDGES[start as usize..NODES[node + 1].0 as usize];
            assert!(edges.windows(2).all(|w| w[0].0 < w[1].0));
            for &(key, next) in edges {
                path.push(char::from_u32(key).unwrap());
                let n = width(path.chars());
                assert!(usize::from(n) <= path.chars().filter(|&c| c != '\u{fe0f}').count());
                if next < 0 {
                    assert_eq!(n, (-next) as u8);
                    matches += 1;
                } else {
                    assert!(path.chars().count() <= 10);
                    matches += walk(next as usize, path);
                }
                path.pop();
            }
            matches
        }
        assert_eq!(walk(0, &mut String::new()), 6538);
    }
}
