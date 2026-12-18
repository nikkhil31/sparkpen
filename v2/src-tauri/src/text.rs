//! Pure text helpers. No I/O, no platform calls — so they are cheap to test and the
//! rules that cost real bugs in v1 are pinned down by assertions rather than by comments.

/// Split text into (leading whitespace, trimmed core, trailing whitespace).
///
/// Selections routinely carry a trailing space: double-clicking a word grabs one in most
/// apps, and so does dragging across a sentence. Two v1 bugs came from ignoring that.
///
/// * The paste guard compared a trimmed fresh copy against an untrimmed stored value, so
///   it mismatched every time and reported "selection moved" on every successful fix.
/// * Pasting without re-attaching the whitespace joined words together
///   ("yesterday.Please"), silently damaging the sentence.
pub fn split_whitespace(s: &str) -> (&str, &str, &str) {
    let core = s.trim();
    if core.is_empty() {
        return ("", "", "");
    }
    // `trim` only removes from the ends, so the core is guaranteed to be found and this
    // offset arithmetic stays on a char boundary.
    let start = s.len() - s.trim_start().len();
    (&s[..start], core, &s[start + core.len()..])
}

/// Is this response a plausible correction rather than prose about one?
///
/// A rewrite is never three times longer than its input. This is the cheap guard against
/// the model explaining itself instead of correcting, and it is checked before anything is
/// pasted into the user's document.
pub fn valid_output(input: &str, fixed: &str) -> bool {
    !fixed.is_empty() && fixed.len() <= input.len() * 3
}

/// Strip wrapping quotes or stray tag echoes the model may add despite the prompt.
pub fn clean_response(raw: &str) -> String {
    let mut s = raw.trim();
    for tag in ["<text>", "</text>"] {
        s = s.trim_start_matches(tag).trim_end_matches(tag).trim();
    }
    // Only unwrap a quote pair that encloses the WHOLE response — an internal quotation
    // must survive untouched.
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) && !s[1..s.len() - 1].contains(q) {
            s = &s[1..s.len() - 1];
        }
    }
    s.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_splits_and_reassembles() {
        for case in ["hello world ", " hello world", "  hello world  ", "hello world"] {
            let (lead, core, trail) = split_whitespace(case);
            assert_eq!(core, "hello world", "trim failed for {case:?}");
            // The guard compares trim(fresh copy) against the stored core. Both trimmed,
            // so an unchanged selection must compare equal — this is the v1 regression.
            assert_eq!(case.trim(), core, "guard would misfire on {case:?}");
            assert_eq!(format!("{lead}{core}{trail}"), case, "reassembly lost bytes");
        }
    }

    #[test]
    fn whitespace_only_yields_empty_core() {
        for case in ["", "   ", "\n\t ", "\u{a0}"] {
            let (_, core, _) = split_whitespace(case);
            assert!(core.trim().is_empty(), "{case:?} should yield an empty core");
        }
    }

    #[test]
    fn multibyte_text_does_not_panic_or_corrupt() {
        // Byte-offset arithmetic on a char boundary would panic here if it were wrong.
        for case in [" héllo wörld ", "  日本語のテキスト  ", " emoji 🎉 here "] {
            let (lead, core, trail) = split_whitespace(case);
            assert_eq!(format!("{lead}{core}{trail}"), case);
            assert_eq!(core, case.trim());
        }
    }

    #[test]
    fn output_length_guard() {
        assert!(valid_output("hello", "Hello."));
        assert!(!valid_output("hi", ""), "empty output must be rejected");
        assert!(
            !valid_output("hi", "Here is an explanation that is far too long to be a fix"),
            "prose instead of a correction must be rejected"
        );
    }

    #[test]
    fn response_cleaning() {
        assert_eq!(clean_response("  Hello there.  "), "Hello there.");
        assert_eq!(clean_response("\"Hello there.\""), "Hello there.");
        assert_eq!(clean_response("<text>\nHello there.\n</text>"), "Hello there.");
        // An internal quotation is content, not wrapping — it must survive.
        assert_eq!(clean_response(r#"He said "hi" to me."#), r#"He said "hi" to me."#);
        // A leading-only quote is not a wrapping pair.
        assert_eq!(clean_response("\"Hello"), "\"Hello");
    }
}
