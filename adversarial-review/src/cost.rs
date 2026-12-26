//! What a review cost: the tokens its agents used, and their price by the list.
//!
//! The plugin hands over what Claude Code says as an agent's turn ends. Only
//! tokens are kept, so that a price that is mended later counts for every
//! review. What is not known is said to be, since a cost that is too low would
//! be worse than none.

use std::{
	collections::HashSet,
	env,
	path::{Path, PathBuf},
	time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use toml::{Table, Value as Toml};

use crate::{
	config::own_tables,
	json::Object,
	run::{self, Facts},
	time,
};

/// The file of a run that holds what its agents used.
pub(crate) const FILE: &str = "costs.jsonl";

/// What an agent of a review may be; a helper is one that such an agent started.
const ROLES: [&str; 3] = ["reviewer", "verifier", "helper"];

/// The counts of tokens, by the names they have in the file, in the settings
/// and for an agent.
const COUNTS: [&str; 4] = ["input", "cache_write", "cache_read", "output"];

/// How the counts are named for the person.
const NAMES: [&str; 4] = [
	"other input",
	"written to the cache",
	"read from it",
	"output",
];

/// What one turn of an agent used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
	/// The agent, by Claude Code's ID.
	pub agent: String,
	/// What it is there, one of `reviewer`, `verifier` and `helper`.
	pub role: String,
	/// The model, by the ID the API has for it.
	pub model: String,
	/// The tokens: other input, written to the cache, read from it, output.
	pub tokens: [u64; 4],
	/// How long it was at work, in milliseconds.
	pub ms: u64,
	/// When it ended.
	pub at: String,
	/// Whether the review was over by then.
	pub is_late: bool,
}

/// A line of what is kept of a review's agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
	/// An agent, by its ID, was started.
	Began(String),
	/// An agent's turn was cut off, and not all that it used is known.
	CutOff,
	/// An agent's turn ended.
	Used(Used),
}

/// Reads a line of what is kept, or what is to be.
///
/// # Errors
/// Which field is wrong.
pub fn kept(raw: &Object) -> Result<Kept, String> {
	let text = |key: &str| {
		let text = raw.get(key).and_then(Value::as_str);
		text.filter(|text| !text.is_empty())
			.map(str::to_owned)
			.ok_or_else(|| format!("field '{key}' must be a text"))
	};
	let count = |key: &str| {
		raw.get(key)
			.and_then(Value::as_u64)
			.ok_or_else(|| format!("field '{key}' must be a whole number"))
	};
	let role = text("role")?;
	if !ROLES.contains(&&*role) {
		return Err(format!("field 'role' must be {}", ROLES.join(" or ")));
	}
	let agent = text("agent")?;
	match raw.get("what").and_then(Value::as_str) {
		Some("began") => return Ok(Kept::Began(agent)),
		Some("cut_off") => return Ok(Kept::CutOff),
		Some(_) => {
			return Err("field 'what' must be began or cut_off".into());
		}
		None => {}
	}
	let mut tokens = [0; 4];
	for (held, key) in tokens.iter_mut().zip(COUNTS) {
		*held = count(key)?;
	}
	Ok(Kept::Used(Used {
		agent,
		role,
		model: text("model")?,
		tokens,
		ms: count("ms")?,
		at: text("at")?,
		is_late: raw.get("is_late") == Some(&true.into()),
	}))
}

/// What a model costs from a day on, in dollars for a million tokens.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Price {
	/// The model's ID.
	model: String,
	/// The day, as `2026-12-26`.
	since: String,
	/// The prices, as in [`COUNTS`].
	each: [f64; 4],
	/// Whether some requests cost more, which a sum does not tell.
	is_least: bool,
}

/// Reads the prices of one file.
///
/// # Errors
/// Which one is wrong, and how.
pub(crate) fn prices_in(table: &Table) -> Result<Vec<Price>, String> {
	let Some(all) = table.get("prices") else {
		return Ok(Vec::new());
	};
	let all = all.as_array().ok_or("prices: must be [[prices]] tables")?;
	let read = |(at, one): (usize, &Toml)| {
		let wrong = |key: &str, why: &str| {
			format!("prices, number {}: {key} {why}", at + 1)
		};
		let one = one
			.as_table()
			.ok_or_else(|| wrong("it", "must be a table"))?;
		let known = ["model", "since", "at_least"];
		let other = one.keys().find(|key| {
			!known.contains(&key.as_str()) && !COUNTS.contains(&key.as_str())
		});
		if let Some(other) = other {
			return Err(wrong(other, "is no part of a price"));
		}
		let model = one.get("model").and_then(Toml::as_str);
		let model = model.ok_or_else(|| wrong("model", "must be a text"))?;
		let since = one.get("since").and_then(Toml::as_datetime);
		let since = since
			.and_then(|since| since.date)
			.ok_or_else(|| wrong("since", "must be a day, as 2026-12-26"))?;
		let mut each = [0.0; 4];
		for (held, key) in each.iter_mut().zip(COUNTS) {
			let price = one.get(key).and_then(|price| {
				let whole = price.as_integer();
				price.as_float().or_else(|| whole.map(|whole| whole as f64))
			});
			*held = price
				.filter(|price| price.is_finite() && *price >= 0.0)
				.ok_or_else(|| {
					wrong(key, "must be dollars for a million tokens")
				})?;
		}
		let is_least = match one.get("at_least") {
			None => false,
			Some(is_least) => is_least
				.as_bool()
				.ok_or_else(|| wrong("at_least", "must be true or false"))?,
		};
		Ok(Price {
			model: model.to_owned(),
			since: since.to_string(),
			each,
			is_least,
		})
	};
	all.iter().enumerate().map(read).collect()
}

/// The prices that count: the shipped ones and the person's own. A file that is
/// wrong has none here; it is refused where a review starts.
pub(crate) fn prices(home: Option<&Path>) -> Vec<Price> {
	// No project's: that may come with a clone.
	let files = own_tables(home).into_iter();
	files
		.flat_map(|table| prices_in(&table).unwrap_or_default())
		.collect()
}

/// Whether a price is for this model: by its whole name, which may have a date
/// or a variant at its end.
fn is_for(price: &Price, model: &str) -> bool {
	let Some(rest) = model.strip_prefix(&*price.model) else {
		return false;
	};
	let is_date = rest.strip_prefix('-').is_some_and(|day| {
		day.len() == 8 && day.bytes().all(|byte| byte.is_ascii_digit())
	});
	rest.is_empty() || rest.starts_with('[') || is_date
}

/// What a model cost on a day.
fn price_on<'a>(
	prices: &'a [Price],
	model: &str,
	day: &str,
) -> Option<&'a Price> {
	let of_it = || prices.iter().filter(|price| is_for(price, model));
	// Of several from one day the last is taken, which is the person's own.
	let since = of_it().filter(|price| *price.since <= *day);
	since.max_by(|a, b| a.since.cmp(&b.since)).or_else(|| {
		of_it().reduce(|a, b| if b.since <= a.since { b } else { a })
	})
}

/// What a review's agents used of one model.
#[derive(Debug, Clone, PartialEq)]
pub struct OfModel {
	/// The model.
	pub model: String,
	/// The tokens: other input, written to the cache, read from it, output.
	pub tokens: [u64; 4],
	/// Their price in dollars; `None` where the model has none.
	pub dollars: Option<f64>,
}

/// What a review cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Cost {
	/// By model, in the order they were first used.
	pub models: Vec<OfModel>,
	/// Whether some requests may have cost more.
	pub is_least: bool,
	/// Whether it is all that was used, as far as can be told.
	pub is_whole: bool,
	/// Whether there may be more to come.
	pub is_running: bool,
	/// From its start to the end of the last agent that was not asked later.
	pub took: Option<Duration>,
	/// How long its agents were at work, one after the other.
	pub worked: Duration,
	/// How many agents there were.
	pub agents: usize,
}

/// A number with commas, such as `2,465,439`.
fn grouped(number: u64) -> String {
	let digits = number.to_string();
	let mut all = String::new();
	for (at, digit) in digits.chars().enumerate() {
		if at > 0 && (digits.len() - at).is_multiple_of(3) {
			all.push(',');
		}
		all.push(digit);
	}
	all
}

/// Dollars as they are shown.
#[must_use]
pub(crate) fn dollars(amount: f64) -> String {
	// By whole millionths, so that half a cent is not lost in the binary.
	let cents = ((amount * 1e6).round() + 5_000.0) / 10_000.0;
	let cents = cents.floor() as u64;
	if cents == 0 && amount > 0.0 {
		return "less than $0.01".into();
	}
	format!("${}.{:02}", grouped(cents / 100), cents % 100)
}

/// How long something took, as it is shown.
#[must_use]
pub(crate) fn lasting(time: Duration) -> String {
	match time.as_secs() {
		seconds @ ..60 => format!("{seconds} s"),
		seconds @ 60..3600 => format!("{} min", (seconds + 30) / 60),
		seconds => {
			let minutes = (seconds + 30) / 60;
			format!("{} h {} min", minutes / 60, minutes % 60)
		}
	}
}

impl Cost {
	/// Adds up what the agents of a review used; `None` where none is known.
	pub(crate) fn of(
		facts: &Facts,
		kept: &[Kept],
		prices: &[Price],
	) -> Option<Self> {
		let used: Vec<&Used> = kept
			.iter()
			.filter_map(|one| match one {
				Kept::Used(used) => Some(used),
				_ => None,
			})
			.collect();
		if used.is_empty() {
			return None;
		}
		// A run's name begins with when it did.
		let day = facts.run_id.get(..8).unwrap_or_default();
		let day = match (day.get(..4), day.get(4..6), day.get(6..)) {
			(Some(year), Some(month), Some(day)) => {
				format!("{year}-{month}-{day}")
			}
			_ => String::new(),
		};
		let mut models: Vec<OfModel> = Vec::new();
		for one in &used {
			let at = models.iter().position(|of| of.model == one.model);
			let at = at.unwrap_or_else(|| {
				models.push(OfModel {
					model: one.model.clone(),
					tokens: [0; 4],
					dollars: None,
				});
				models.len() - 1
			});
			for (sum, count) in models[at].tokens.iter_mut().zip(one.tokens) {
				*sum = sum.saturating_add(count);
			}
		}
		let mut is_least = false;
		for of in &mut models {
			if let Some(price) = price_on(prices, &of.model, &day) {
				is_least |= price.is_least;
				let each = of.tokens.iter().zip(price.each);
				let sum: f64 = each.map(|(&n, each)| n as f64 * each).sum();
				of.dollars = Some(sum / 1e6);
			}
		}
		let of_role = |role: Option<&str>| -> usize {
			let of_it = used
				.iter()
				.filter(|one| role.is_none_or(|role| one.role == role));
			of_it.map(|one| &one.agent).collect::<HashSet<_>>().len()
		};
		// An agent that is asked something later does not lengthen the review.
		// Where all are late, it was ended before the first of them did.
		let of_it = used.iter().filter(|one| !one.is_late);
		let last = of_it.filter_map(|one| time::read(&one.at)).max();
		let last = last.or_else(|| {
			used.iter().filter_map(|one| time::read(&one.at)).min()
		});
		let all_ended = kept.iter().all(|one| match one {
			Kept::Began(agent) => used.iter().any(|one| one.agent == *agent),
			Kept::CutOff => false,
			Kept::Used(_) => true,
		});
		let began = time::began(&facts.run_id);
		Some(Self {
			models,
			is_least,
			is_whole: all_ended
				&& facts.state != "failed"
				&& of_role(Some(ROLES[0])) >= facts.agents,
			is_running: facts.state == "running",
			took: last
				.zip(began)
				.and_then(|(last, began)| last.duration_since(began).ok()),
			worked: Duration::from_millis(used.iter().map(|one| one.ms).sum()),
			agents: of_role(None),
		})
	}

	/// The price of all that has one; `None` where nothing has.
	#[must_use]
	pub fn dollars(&self) -> Option<f64> {
		let known: Vec<f64> =
			self.models.iter().filter_map(|of| of.dollars).collect();
		(!known.is_empty()).then(|| known.iter().sum())
	}

	/// Whether nothing of it is missing.
	pub(crate) fn is_all(&self) -> bool {
		self.is_whole && self.unpriced().is_empty()
	}

	/// The models that have no price.
	fn unpriced(&self) -> Vec<&OfModel> {
		let all = self.models.iter();
		all.filter(|of| of.dollars.is_none()).collect()
	}

	/// What it cost, in words.
	#[must_use]
	pub fn words(&self) -> String {
		let mut parts = Vec::new();
		if let Some(sum) = self.dollars() {
			let least = if self.is_least { "at least " } else { "" };
			parts.push(format!("{least}{} at list prices", dollars(sum)));
		}
		for of in self.unpriced() {
			let tokens = grouped(of.tokens.iter().sum());
			parts.push(format!(
				"{tokens} tokens; there is no price for {}",
				of.model
			));
		}
		let mut words = parts.join(", and ");
		if self.is_running {
			words.push_str(" so far");
		} else if !self.is_whole {
			words.push_str(", so far as known");
		}
		words
	}

	/// How long it took, in words; empty where that is not known.
	#[must_use]
	pub fn time(&self) -> String {
		let Some(took) = self.took else {
			return String::new();
		};
		if self.agents < 2 {
			return lasting(took);
		}
		format!(
			"{}; its {} agents worked for {}",
			lasting(took),
			self.agents,
			lasting(self.worked)
		)
	}

	/// The tokens of each model, in words.
	#[must_use]
	pub fn tokens(&self) -> String {
		let of = |of: &OfModel| {
			let each = of.tokens.iter().zip(NAMES);
			let each: Vec<String> = each
				.map(|(&count, name)| format!("{} {name}", grouped(count)))
				.collect();
			format!("{}: {}", of.model, each.join(", "))
		};
		self.models.iter().map(of).collect::<Vec<_>>().join("; ")
	}

	/// All of it, as an agent is told.
	pub(crate) fn told(&self) -> Value {
		let rounded = |sum: f64| (sum * 1e3).round() / 1e3;
		let models: Value = self
			.models
			.iter()
			.map(|of| {
				let mut told = json!({
					"model": of.model,
					"dollars": of.dollars.map(rounded),
				});
				for (key, count) in COUNTS.iter().zip(of.tokens) {
					told[*key] = count.into();
				}
				told
			})
			.collect();
		json!({
			"words": self.words(),
			"dollars": self.dollars().map(rounded),
			"is_whole": self.is_all(),
			"took": self.time(),
			"models": models,
		})
	}
}

/// The person's own folder, where their prices are.
pub(crate) fn home() -> Option<PathBuf> {
	env::home_dir().filter(|home| !home.as_os_str().is_empty())
}

/// What a run cost, by the prices that count now. One whose file cannot be read
/// has no cost that is known.
#[must_use]
pub fn of_run(folder: &Path, facts: &Facts) -> Option<Cost> {
	if !folder.join(FILE).is_file() {
		return None;
	}
	let text = run::file(folder, FILE).ok()?;
	let kept = run::lines(&text, FILE, kept).ok()?;
	Cost::of(facts, &kept, &prices(home().as_deref()))
}

/// The line that is kept of an agent. It is late when the review is over.
///
/// # Errors
/// Which part of it is wrong.
pub(crate) fn line_of(
	mut given: Object,
	now: SystemTime,
	is_late: bool,
) -> Result<Object, String> {
	given.insert("at".into(), time::written(now).into());
	if is_late {
		given.insert("is_late".into(), true.into());
	}
	kept(&given)?;
	Ok(given)
}
