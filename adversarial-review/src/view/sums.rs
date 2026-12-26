//! What the reviews of a project cost beside what they found, by model and by
//! profile.

use std::{rc::Rc, time::Duration};

use super::reviews::{Review, Standing};
use crate::{
	cost::{dollars, lasting},
	run::SEVERITIES,
};

/// What some reviews come to.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Sum {
	/// What they have in common.
	pub(crate) name: String,
	/// How many there are.
	pub(crate) reviews: usize,
	/// The findings that were fixed or put off, by severity.
	pub(crate) real: [usize; 3],
	/// Those that are invalid.
	pub(crate) wrong: usize,
	/// Those nobody decided on.
	pub(crate) open: usize,
	/// The price of those reviews that have one.
	dollars: f64,
	/// How many those are.
	priced: usize,
	/// How many are known but for their price.
	unpriced: usize,
	/// Whether it may be more.
	is_least: bool,
	/// How long the reviews took of which that is known, and how many they are.
	took: (Duration, usize),
}

impl Sum {
	/// Adds a review.
	fn add(&mut self, review: &Review) {
		self.reviews += 1;
		for finding in review.findings() {
			match &*finding.status {
				"invalid" => self.wrong += 1,
				"open" => self.open += 1,
				_ => {
					// Whoever acted on it knows best how bad it was.
					let severity = if finding.own_severity.is_empty() {
						&finding.severity
					} else {
						&finding.own_severity
					};
					let at = SEVERITIES.iter().position(|one| one == severity);
					self.real[at.unwrap_or(SEVERITIES.len() - 1)] += 1;
				}
			}
		}
		let cost = review.written.as_ref().ok();
		let Some(cost) = cost.and_then(|written| written.cost.as_ref()) else {
			return;
		};
		if let Some(sum) = cost.dollars() {
			self.dollars += sum;
			self.priced += 1;
			// Of one that is known in part the rest is missing here.
			self.is_least |= cost.is_least || !cost.is_all();
		} else {
			self.unpriced += 1;
		}
		if let Some(took) = cost.took {
			self.took = (self.took.0 + took, self.took.1 + 1);
		}
	}

	/// What stands before a price that may be more.
	fn least(&self) -> &'static str {
		if self.is_least { "≥ " } else { "" }
	}

	/// The price of all, or why there is none.
	pub(crate) fn cost(&self) -> String {
		if self.priced == 0 {
			let has_any = self.unpriced > 0;
			let why = if has_any { "no price" } else { "not recorded" };
			return why.into();
		}
		let least = self.least();
		let sum = dollars(self.dollars);
		if self.priced == self.reviews {
			return format!("{least}{sum}");
		}
		format!("{least}{sum} of {}", self.priced)
	}

	/// The price of one of those that have one.
	pub(crate) fn cost_each(&self) -> String {
		if self.priced == 0 {
			return String::new();
		}
		let each = dollars(self.dollars / self.priced as f64);
		format!("{}{each}", self.least())
	}

	/// How long one of them took.
	pub(crate) fn time_each(&self) -> String {
		let (took, count) = self.took;
		u32::try_from(count)
			.ok()
			.and_then(|count| took.checked_div(count))
			.map_or_else(String::new, lasting)
	}
}

/// All that the table shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Sums {
	/// By model and effort, the most used first.
	pub(crate) models: Vec<Sum>,
	/// By profile, likewise; empty where none was ever used.
	pub(crate) profiles: Vec<Sum>,
	/// How many reviews are in it.
	pub(crate) reviews: usize,
	/// How many are not, since they are at work or cannot be read.
	pub(crate) others: usize,
}

/// Adds a review to the sum of its name.
fn add(sums: &mut Vec<Sum>, name: &str, review: &Review) {
	let at = sums.iter().position(|sum| sum.name == name);
	let at = at.unwrap_or_else(|| {
		sums.push(Sum {
			name: name.to_owned(),
			..Sum::default()
		});
		sums.len() - 1
	});
	sums[at].add(review);
}

impl Sums {
	/// Adds up the reviews of a project. One that failed counts, since it cost
	/// something too.
	pub(crate) fn of(reviews: &[Rc<Review>]) -> Self {
		let mut sums = Self::default();
		for review in reviews {
			let facts = review.written.as_ref().ok().map(|one| &one.facts);
			let Some(facts) =
				facts.filter(|_| review.standing() != Standing::Running)
			else {
				sums.others += 1;
				continue;
			};
			sums.reviews += 1;
			add(&mut sums.models, &facts.reviewed_with(), review);
			let mut profile = facts.profile_words();
			if profile.is_empty() {
				"none".clone_into(&mut profile);
			}
			add(&mut sums.profiles, &profile, review);
		}
		if sums.profiles.iter().all(|sum| sum.name == "none") {
			sums.profiles.clear();
		}
		for all in [&mut sums.models, &mut sums.profiles] {
			all.sort_by(|a, b| {
				b.reviews.cmp(&a.reviews).then_with(|| a.name.cmp(&b.name))
			});
		}
		sums
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		cost::{Cost, OfModel},
		view::reviews::made::{dealt, finding, review},
	};

	/// A review with what it was done with, and its price and time.
	fn done(
		id: &str,
		with: (&str, &str, &str),
		cost: Option<(f64, u64)>,
		findings: Vec<crate::run::Finding>,
	) -> Rc<Review> {
		let mut review = review(id, findings);
		let written = review.written.as_mut().expect("it is read");
		(with.0.clone_into(&mut written.facts.reviewer_model));
		(with.1.clone_into(&mut written.facts.reviewer_effort));
		(with.2.clone_into(&mut written.facts.profile));
		written.cost = cost.map(|(dollars, seconds)| Cost {
			models: vec![OfModel {
				model: "m".into(),
				tokens: [1; 4],
				dollars: Some(dollars),
			}],
			is_least: false,
			is_whole: true,
			is_running: false,
			took: Some(Duration::from_secs(seconds)),
			worked: Duration::from_secs(seconds),
			agents: 1,
		});
		Rc::new(review)
	}

	/// The figures are worked out by hand.
	#[test]
	fn costs_stand_beside_what_was_found() {
		let opus = ("opus", "high", "");
		let mut milder = dealt(finding("F3", "high", "c"), "fixed", "x");
		milder.own_severity = "low".into();
		let all = [
			done(
				"20260101T000000Z-a",
				opus,
				Some((2.0, 360)),
				vec![
					dealt(finding("F1", "high", "a"), "fixed", "x"),
					dealt(finding("F2", "medium", "b"), "deferred", "x"),
					milder,
					dealt(finding("F4", "low", "d"), "invalid", "x"),
				],
			),
			done(
				"20260102T000000Z-b",
				opus,
				Some((1.0, 120)),
				vec![finding("F1", "high", "e")],
			),
			// From before costs were kept.
			done("20260103T000000Z-c", opus, None, Vec::new()),
			done(
				"20260104T000000Z-d",
				("sonnet", "medium", "plan"),
				Some((0.125, 30)),
				Vec::new(),
			),
			done("20260105T000000Z-e", ("opus", "", ""), None, Vec::new()),
		];
		let sums = Sums::of(&all);
		assert_eq!((sums.reviews, sums.others), (5, 0));
		let names: Vec<&str> =
			sums.models.iter().map(|sum| &*sum.name).collect();
		assert_eq!(
			names,
			["opus at high effort", "opus", "sonnet at medium effort"]
		);
		let opus = &sums.models[0];
		assert_eq!((opus.reviews, opus.real), (3, [1, 1, 1]));
		assert_eq!((opus.wrong, opus.open), (1, 1));
		assert_eq!(opus.cost(), "$3.00 of 2");
		assert_eq!(opus.cost_each(), "$1.50");
		assert_eq!(opus.time_each(), "4 min");
		assert_eq!(sums.models[1].cost(), "not recorded");
		assert_eq!(sums.models[1].time_each(), "");
		assert_eq!(sums.models[2].cost(), "$0.13");
		let profiles: Vec<_> = sums
			.profiles
			.iter()
			.map(|sum| (&*sum.name, sum.reviews))
			.collect();
		assert_eq!(profiles, [("none", 4), ("plan", 1)]);
	}

	/// What another profile's checklist found is not put down to its own.
	#[test]
	fn who_was_asked_as_another_stands_apart() {
		let with = ("sonnet", "medium", "quick");
		let own = done("20260101T000000Z-a", with, None, Vec::new());
		let mut other = (*own).clone();
		let written = other.written.as_mut().expect("it is read");
		written.facts.asked_as = Some("data".into());
		let sums = Sums::of(&[own, Rc::new(other)]);
		let names: Vec<&str> =
			sums.profiles.iter().map(|sum| &*sum.name).collect();
		assert_eq!(names, ["quick", "quick, asked as data"]);
	}

	/// What is not over has no sum, and where nobody has a profile there is
	/// nothing to say of them.
	#[test]
	fn what_is_not_over_does_not_count() {
		let mut running = review("20260101T000000Z-a", Vec::new());
		let written = running.written.as_mut().expect("it is read");
		"running".clone_into(&mut written.facts.state);
		let mut lost = review("20260102T000000Z-b", Vec::new());
		lost.written = Err("run.json: not valid JSON".into());
		let sums = Sums::of(&[Rc::new(running), Rc::new(lost)]);
		assert_eq!((sums.reviews, sums.others), (0, 2));
		assert!(sums.models.is_empty() && sums.profiles.is_empty());
	}

	/// A sum that lacks something is no less than what is known.
	#[test]
	fn a_cost_known_in_part_says_so() {
		let mut one = review("20260101T000000Z-a", Vec::new());
		let written = one.written.as_mut().expect("it is read");
		written.cost = Some(Cost {
			models: vec![OfModel {
				model: "m".into(),
				tokens: [1; 4],
				dollars: Some(1.0),
			}],
			is_least: false,
			is_whole: false,
			is_running: false,
			took: None,
			worked: Duration::ZERO,
			agents: 1,
		});
		let sums = Sums::of(&[Rc::new(one)]);
		assert_eq!(sums.models[0].cost(), "≥ $1.00");
		assert_eq!(sums.models[0].cost_each(), "≥ $1.00");
	}

	/// That is not as if nothing had been kept: a price can be added.
	#[test]
	fn a_model_without_a_price_says_so() {
		let mut one = review("20260101T000000Z-a", Vec::new());
		let written = one.written.as_mut().expect("it is read");
		written.cost = Some(Cost {
			models: vec![OfModel {
				model: "m".into(),
				tokens: [1; 4],
				dollars: None,
			}],
			is_least: false,
			is_whole: true,
			is_running: false,
			took: None,
			worked: Duration::ZERO,
			agents: 1,
		});
		let sums = Sums::of(&[Rc::new(one)]);
		assert_eq!(sums.models[0].cost(), "no price");
	}
}
