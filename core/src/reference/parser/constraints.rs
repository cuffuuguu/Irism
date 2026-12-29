use super::*;

// Collect complete negative phrases first. Replacing ranges in reverse order
// preserves UTF-8 boundaries and never erases an affirmative sibling phrase.
pub(super) fn exclude(t: &mut String, aliases: &str, out: &mut Vec<String>) -> bool {
    let mut hits = vec![];
    for alias in aliases.split('|') {
        for (i, _) in t.match_indices(alias) {
            let end = i + alias.len();
            if !boundary(t, i, alias) {
                continue;
            }
            let before = t[..i].trim_end();
            // 要不要 asks whether to act. The shorter 不要 forbids it.
            if before.ends_with("要不要") {
                continue;
            }
            let after = t[end..].trim_start();
            if let Some(prefix) = [
                "不需要",
                "不要有",
                "沒有",
                "不要",
                "不需",
                "不用",
                "別",
                "排除",
                "無",
                "不",
                "without an",
                "without a",
                "without",
                "do not",
                "don't",
                "not a",
                "not an",
                "no",
                "not",
                "avoid",
                "exclude",
            ]
            .into_iter()
            .find(|p| before.ends_with(p) && boundary(t, before.len() - p.len(), p))
            {
                hits.push((before.len() - prefix.len(), end));
            } else if let Some(suffix) = [
                "は不要",
                "はいらない",
                "を除く",
                "は無し",
                "なし",
                "無し",
                "不要",
                "しない",
                "は避けて",
            ]
            .into_iter()
            .find(|s| after.starts_with(s))
            {
                hits.push((i, t.len() - after.len() + suffix.len()));
            }
        }
    }
    hits.sort_by_key(|&(i, end)| (i, std::cmp::Reverse(end)));
    let mut prev = 0;
    hits.retain(|&(i, end)| {
        if i < prev {
            return false;
        }
        prev = end;
        out.push(t[i..end].to_owned());
        true
    });
    for &(i, end) in hits.iter().rev() {
        t.replace_range(i..end, " ")
    }
    !hits.is_empty()
}
pub(super) fn bans<T: Copy>(t: &mut String, pairs: &[(T, &str)], out: &mut Vec<String>) -> Vec<T> {
    pairs
        .iter()
        .filter_map(|&(v, aliases)| exclude(t, aliases, out).then_some(v))
        .collect()
}

pub(super) fn allowed<T: Copy + PartialEq>(
    explicit: Option<T>,
    denied: &[T],
    options: &[T],
    issue: CompositionIssue,
) -> Result<Option<T>, CompositionIssue> {
    if let Some(v) = explicit {
        if denied.contains(&v) {
            return Err(issue);
        }
        return Ok(explicit);
    }
    let mut free = options.iter().filter(|v| !denied.contains(v));
    let first = *free.next().ok_or(issue)?;
    Ok(free.next().is_none().then_some(first))
}

pub(super) fn choose<T: Copy + PartialEq>(
    explicit: Option<T>,
    denied: &[T],
    options: &[T],
    index: usize,
) -> T {
    explicit.unwrap_or_else(|| {
        let available: Vec<_> = options
            .iter()
            .copied()
            .filter(|v| !denied.contains(v))
            .collect();
        available[index % available.len()]
    })
}
