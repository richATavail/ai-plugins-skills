//! Patterns for paths, by the rules of Python's `fnmatch`, which are those
//! people wrote their configuration for: `*` is any text, `/` too, `?` any
//! one character, and `[ab]`, `[a-z]` and `[!a]` one of some.

/// What one step of a pattern stands for.
enum Step {
	/// Any text, or none.
	Any,
	/// Any one character.
	One,
	/// This one.
	Exactly(char),
	/// One within these ranges, or, where the flag is set, one that is not.
	Among(Vec<(char, char)>, bool),
}

/// Reads what stands between brackets, from after the first: its length with
/// the closing one, and the step. `None` where none closes them.
fn among(rest: &[char]) -> Option<(usize, Step)> {
	let is_not = rest.first() == Some(&'!');
	let from = usize::from(is_not);
	// A bracket that comes first is one of the characters.
	let end =
		from + 1 + rest.get(from + 1..)?.iter().position(|c| *c == ']')?;
	let within = &rest[from..end];
	let mut ranges = Vec::new();
	let mut at = 0;
	while let Some(&low) = within.get(at) {
		match (within.get(at + 1), within.get(at + 2)) {
			(Some('-'), Some(&high)) => {
				ranges.push((low, high));
				at += 3;
			}
			_ => {
				ranges.push((low, low));
				at += 1;
			}
		}
	}
	Some((end + 1, Step::Among(ranges, is_not)))
}

/// Reads a pattern.
fn steps(pattern: &str) -> Vec<Step> {
	let given: Vec<char> = pattern.chars().collect();
	let mut steps = Vec::new();
	let mut at = 0;
	while let Some(&c) = given.get(at) {
		at += 1;
		steps.push(match c {
			'*' => Step::Any,
			'?' => Step::One,
			'[' => match among(&given[at..]) {
				Some((taken, step)) => {
					at += taken;
					step
				}
				None => Step::Exactly('['),
			},
			c => Step::Exactly(c),
		});
	}
	steps
}

/// Whether the whole of a text is what a pattern stands for.
pub(super) fn is_match(pattern: &str, text: &str) -> bool {
	let text: Vec<char> = text.chars().collect();
	// Which beginnings of the text the steps so far can stand for.
	let mut ends = vec![false; text.len() + 1];
	ends[0] = true;
	for step in steps(pattern) {
		let mut next = vec![false; text.len() + 1];
		for at in 0..=text.len() {
			next[at] = match &step {
				Step::Any => ends[at] || (at > 0 && next[at - 1]),
				_ if at == 0 => false,
				Step::One => ends[at - 1],
				Step::Exactly(c) => ends[at - 1] && text[at - 1] == *c,
				Step::Among(ranges, is_not) => {
					let c = text[at - 1];
					let is_in = ranges
						.iter()
						.any(|(low, high)| (*low..=*high).contains(&c));
					ends[at - 1] && is_in != *is_not
				}
			};
		}
		ends = next;
	}
	ends[text.len()]
}

#[cfg(test)]
mod tests {
	use super::*;

	/// As Python's `fnmatch.fnmatchcase` answers.
	#[test]
	fn a_pattern_matches_as_in_python() {
		for (pattern, text, expected) in [
			("*_pb2.py", "src/c_pb2.py", true),
			("*.log", "a.log.txt", false),
			("src/*/b", "src/x/y/b", true),
			("?", "", false),
			("s[!x]c", "src", true),
			("s[!r]c", "src", false),
			("[]a]", "]", true),
			("[a-c]x", "bx", true),
			("[a-]", "-", true),
			("[", "[", true),
			("a[b", "a[b", true),
			("[!]", "[!]", true),
			("**", "", true),
			("SRC", "src", false),
			("[c-a]", "b", false),
			("a*b*c", "aXbXbXc", true),
		] {
			assert_eq!(is_match(pattern, text), expected, "{pattern} {text}");
		}
	}
}
