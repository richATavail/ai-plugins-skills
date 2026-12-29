//! Whether what fails is said to fail.

use std::path::Path;

use plugin_tests::{How, run};

/// Each of the file's tests fails, but for its last two.
#[test]
fn what_is_wrong_fails() {
	let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/failing.ts");
	let tested = run(&file).expect("it runs");
	let (wrong, last) = tested.split_last_chunk::<2>().expect("it has some");
	assert!(wrong.len() > 20);
	for one in wrong {
		assert!(matches!(one.how, How::Failed(_)), "{}", one.name);
	}
	assert_eq!(last[0].how, How::Skipped("for a reason".into()));
	assert_eq!(last[1].how, How::Passed);
}
