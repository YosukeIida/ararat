// Port of the midpoint step of rocicorp's fractional-indexing (CC0). Integer positions were not
// used because a move would renumber siblings, and each renumbered sibling becomes a sync write.

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn key_between(lo: Option<&str>, hi: Option<&str>) -> String {
    match (lo, hi) {
        (None, Some(first)) => edge(first, false),
        (Some(last), None) => edge(last, true),
        (Some(a), Some(b)) => {
            assert!(a < b, "key_between needs lo < hi, got {a:?} >= {b:?}");
            midpoint(a.as_bytes(), Some(b.as_bytes()))
        }
        (None, None) => midpoint(&[], None),
    }
}

fn edge(key: &str, after: bool) -> String {
    let limit = if after { b'z' } else { b'0' };
    let prefix = key.bytes().take_while(|&b| b == limit).count();
    let mut out = key.as_bytes()[..key.len().min(prefix + 4)].to_vec();
    out.resize(prefix + 4, b'0');
    for c in out[prefix..].iter_mut().rev() {
        if *c != limit {
            *c = DIGITS[if after { digit(*c) + 1 } else { digit(*c) - 1 }];
            break;
        }
        *c = if after { b'0' } else { b'z' };
    }
    while out.last() == Some(&b'0') {
        out.pop();
    }
    String::from_utf8(out).unwrap()
}

pub(crate) fn spaced(count: usize) -> impl DoubleEndedIterator<Item = String> {
    let mut scale = 62u128;
    while scale <= count as u128 {
        scale *= 62;
    }
    (1..=count).map(move |i| {
        let mut value = scale * i as u128 / (count as u128 + 1);
        let mut place = scale;
        let mut key = String::new();
        while value != 0 {
            place /= 62;
            key.push(DIGITS[(value / place) as usize] as char);
            value %= place;
        }
        key
    })
}

pub(crate) fn between_many(lo: Option<&str>, hi: Option<&str>, count: usize) -> Vec<String> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![key_between(lo, hi)];
    }
    let mut prefix = lo.unwrap_or_default().to_owned();
    if let Some(rest) = hi.and_then(|hi| hi.strip_prefix(&prefix)) {
        prefix.extend(std::iter::repeat_n(
            '0',
            rest.bytes().take_while(|&b| b == b'0').count() + 1,
        ));
    }
    spaced(count).map(|suffix| prefix.clone() + &suffix).collect()
}

fn midpoint(mut a: &[u8], mut b: Option<&[u8]>) -> String {
    let mut out = String::new();
    loop {
        let da = a.first().map_or(0, |&c| digit(c));
        let db = b.and_then(|b| b.first()).map_or(DIGITS.len(), |&c| digit(c));
        if db - da > 1 {
            out.push(DIGITS[(da + db).div_ceil(2)] as char);
            return out;
        }
        if da != db && b.is_some_and(|b| b.len() > 1) {
            out.push(DIGITS[db] as char);
            return out;
        }
        out.push(DIGITS[da] as char);
        a = a.get(1..).unwrap_or_default();
        b = if da == db { b.map(|s| &s[1..]) } else { None };
    }
}

fn digit(c: u8) -> usize {
    DIGITS
        .iter()
        .position(|&d| d == c)
        .expect("order key outside the base-62 alphabet")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_sort_between_their_neighbours() {
        let mut keys = vec![key_between(None, None)];
        for _ in 0..50 {
            let last = keys.last().unwrap().clone();
            keys.push(key_between(Some(&last), None));
        }
        for _ in 0..50 {
            let first = keys[0].clone();
            keys.insert(0, key_between(None, Some(&first)));
        }
        for i in 0..40 {
            let k = key_between(Some(&keys[i]), Some(&keys[i + 1]));
            keys.insert(i + 1, k);
        }
        assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
        assert!(keys.iter().all(|k| !k.ends_with('0')));
    }

    #[test]
    fn repeated_inserts_at_one_spot_stay_ordered() {
        let (lo, mut hi) = (key_between(None, None), None::<String>);
        let mut inserted = Vec::new();
        for _ in 0..200 {
            let k = key_between(Some(&lo), hi.as_deref());
            if let Some(h) = &hi {
                assert!(lo < k && k < *h);
            }
            inserted.push(k.clone());
            hi = Some(k);
        }
    }
    fn frozen(lo: Option<&str>, hi: Option<&str>) -> String {
        let lo = lo.unwrap_or("");
        if let Some(hi) = hi {
            assert!(lo < hi, "key_between needs lo < hi, got {lo:?} >= {hi:?}");
        }
        frozen_midpoint(lo.as_bytes(), hi.map(str::as_bytes))
    }

    fn frozen_midpoint(a: &[u8], b: Option<&[u8]>) -> String {
        if let Some(b) = b {
            let common = (0..b.len())
                .take_while(|&i| a.get(i).copied().unwrap_or(DIGITS[0]) == b[i])
                .count();
            if common > 0 {
                let prefix = String::from_utf8(b[..common].to_vec()).unwrap();
                return prefix + &frozen_midpoint(a.get(common..).unwrap_or(&[]), Some(&b[common..]));
            }
        }
        let da = a.first().map_or(0, |&c| digit(c));
        let db = b.and_then(|b| b.first()).map_or(DIGITS.len(), |&c| digit(c));
        if db - da > 1 {
            return (DIGITS[(da + db).div_ceil(2)] as char).to_string();
        }
        match b {
            Some(b) if b.len() > 1 => (b[0] as char).to_string(),
            _ => (DIGITS[da] as char).to_string() + &frozen_midpoint(a.get(1..).unwrap_or(&[]), None),
        }
    }

    #[test]
    fn a_year_at_either_end() {
        for n in [0, 1000, 4000] {
            let mut lo = if n == 0 {
                key_between(None, None)
            } else {
                "0".repeat(n - 1) + "1"
            };
            let mut hi = if n == 0 { lo.clone() } else { "z".repeat(n) };
            let mut longest = [0; 2];
            for _ in 0..36500 {
                let first = key_between(None, Some(&lo));
                let last = key_between(Some(&hi), None);
                assert!(first < lo && hi < last);
                assert!(!first.ends_with('0') && !last.ends_with('0'));
                longest[0] = longest[0].max(first.len());
                longest[1] = longest[1].max(last.len());
                assert!(*longest.iter().max().unwrap() <= n + 20, "{longest:?}");
                (lo, hi) = (first, last);
            }
            eprintln!("start {n}, maximum {longest:?}, final {} {}", lo.len(), hi.len());
        }
    }

    #[test]
    fn old_and_new_insertions_and_moves_follow_list_indices() {
        let mut seed = 913645u64;
        let mut pick = |len: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 32) as usize % len
        };
        let mut rows = Vec::<(String, usize)>::new();
        let mut expected = Vec::new();
        for id in 0..10000 {
            let mut row = id;
            if !rows.is_empty() && pick(3) != 0 {
                let i = pick(rows.len());
                row = expected.remove(i);
                assert_eq!(rows.remove(i).1, row);
                if pick(2) == 0 {
                    continue;
                }
            }
            let i = pick(rows.len() + 1);
            let lo = i.checked_sub(1).map(|j| rows[j].0.as_str());
            let hi = rows.get(i).map(|p| p.0.as_str());
            let key = if pick(2) == 0 {
                frozen(lo, hi)
            } else {
                key_between(lo, hi)
            };
            assert!(!key.ends_with('0'));
            assert!(lo.is_none_or(|a| a < key.as_str()) && hi.is_none_or(|b| key.as_str() < b));
            expected.insert(i, row);
            let rank = rows.partition_point(|(k, _)| k < &key);
            rows.insert(rank, (key, row));
            assert!(expected.iter().eq(rows.iter().map(|r| &r.1)));
        }
    }

    #[test]
    fn mixed_versions_can_insert_on_either_side_and_between() {
        let mut keys = vec![key_between(None, None)];
        assert_eq!(keys[0], "V");
        for _ in 0..32 {
            keys.insert(0, key_between(None, Some(&keys[0])));
            keys.push(key_between(Some(keys.last().unwrap()), None));
        }
        keys.extend(spaced(20000));
        keys.sort();
        keys.dedup();
        for i in 0..=keys.len() {
            let lo = i.checked_sub(1).map(|j| keys[j].as_str());
            let hi = keys.get(i).map(String::as_str);
            let old = frozen(lo, hi);
            assert_eq!(midpoint(lo.unwrap_or("").as_bytes(), hi.map(str::as_bytes)), old);
            assert!(lo.is_none_or(|k| k < old.as_str()) && hi.is_none_or(|k| old.as_str() < k));
            assert!(key_between(lo, Some(&old)) < old && old < key_between(Some(&old), hi));
        }
        for side in [true, false] {
            let (mut lo, mut hi) = ("V".to_string(), "W".to_string());
            for i in 1..=2000 {
                let k = key_between(Some(&lo), Some(&hi));
                assert!(lo < k && k < hi);
                if [100, 1000, 2000].contains(&i) {
                    eprintln!("middle {side} {i} length {}", k.len());
                }
                if side {
                    lo = k;
                } else {
                    hi = k;
                }
            }
        }
    }
}
