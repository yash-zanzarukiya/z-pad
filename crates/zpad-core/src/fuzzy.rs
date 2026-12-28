/// Result of a fuzzy match with score (higher is better) and matched char indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: i32,
    pub indices: Vec<usize>,
}

/// Fast case-insensitive subsequence fuzzy matcher favoring word boundaries,
/// prefix matches, and consecutive character runs.
pub fn fuzzy_match(query: &str, target: &str) -> Option<FuzzyMatch> {
    let query_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if query_chars.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            indices: Vec::new(),
        });
    }

    let target_chars: Vec<char> = target.chars().collect();
    let target_lower: Vec<char> = target_chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();

    let mut indices = Vec::with_capacity(query_chars.len());
    let mut score = 0i32;
    let mut q_idx = 0usize;
    let mut prev_match: Option<usize> = None;

    for (t_idx, &tc) in target_lower.iter().enumerate() {
        if q_idx >= query_chars.len() {
            break;
        }
        if tc == query_chars[q_idx] {
            let mut bonus = 10;
            if t_idx == 0 {
                bonus += 20;
            } else {
                let prev = target_chars[t_idx - 1];
                if prev == '/' || prev == '\\' || prev == '-' || prev == '_' || prev == ' ' || prev == '.' {
                    bonus += 15;
                } else if target_chars[t_idx].is_uppercase() && prev.is_lowercase() {
                    bonus += 12;
                }
            }
            if let Some(p) = prev_match {
                if t_idx == p + 1 {
                    bonus += 18;
                } else {
                    bonus -= ((t_idx - p - 1) as i32).min(10);
                }
            }
            score += bonus;
            indices.push(t_idx);
            prev_match = Some(t_idx);
            q_idx += 1;
        }
    }

    if q_idx == query_chars.len() {
        // Favor shorter targets on tie
        score -= (target_chars.len() as i32) / 4;
        Some(FuzzyMatch { score, indices })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything() {
        let m = fuzzy_match("", "hello").unwrap();
        assert!(m.indices.is_empty());
    }

    #[test]
    fn favors_word_boundary_and_consecutive() {
        let strong = fuzzy_match("tf", "Toggle Fold").unwrap();
        let weak = fuzzy_match("tf", "xtxxxxxxxxfxx").unwrap();
        assert!(strong.score > weak.score);

        let consec = fuzzy_match("abc", "abcdef").unwrap();
        let scattered = fuzzy_match("abc", "a_b_cdef").unwrap();
        assert!(consec.score > scattered.score);
    }

    #[test]
    fn returns_none_when_subsequence_missing() {
        assert!(fuzzy_match("xyz", "alpha").is_none());
    }
}
