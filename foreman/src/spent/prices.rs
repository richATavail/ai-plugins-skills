//! What an answer of Claude costs by the public prices.
//!
//! They are those of
//! <https://platform.claude.com/docs/en/about-claude/pricing>, as of 2026-12-30.
//! A company may pay others: see [`super`], which learns those from what Claude
//! Code itself says of a chat.

use serde::Deserialize;

/// What a web search costs, in billionths of a dollar.
const SEARCH: u64 = 10_000_000;

/// From how many tokens in a prompt on Haiku 5.5 costs more.
const LONG: u64 = 100_000;

/// What a model costs, in billionths of a dollar a token, which is thousandths
/// of a dollar for a million.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Price {
	/// What goes in; what is written to the cache costs a quarter more, or
	/// twice as much where it is kept for an hour.
	input: u64,
	/// What is read from the cache.
	read: u64,
	/// What comes out.
	output: u64,
}

/// A price.
const fn price(input: u64, read: u64, output: u64) -> Price {
	Price {
		input,
		read,
		output,
	}
}

/// The models by name, of each family the newest first.
const PRICES: [(&str, Price); 23] = [
	("fable-5-2", price(8_000, 200, 40_000)),
	("fable-5-1", price(10_000, 250, 50_000)),
	("fable-5", price(10_000, 1_000, 50_000)),
	("mythos-5-2", price(8_000, 200, 40_000)),
	("mythos-5-1", price(10_000, 250, 50_000)),
	("mythos-5", price(10_000, 1_000, 50_000)),
	("opus-5-6", price(4_000, 200, 20_000)),
	("opus-5-5", price(4_000, 200, 20_000)),
	("opus-5", price(5_000, 500, 25_000)),
	("opus-4-8", price(5_000, 500, 25_000)),
	("opus-4-7", price(5_000, 500, 25_000)),
	("opus-4-6", price(5_000, 500, 25_000)),
	("opus-4-5", price(5_000, 500, 25_000)),
	("opus-4-1", price(15_000, 1_500, 75_000)),
	("opus-4", price(15_000, 1_500, 75_000)),
	("sonnet-5-6", price(2_000, 100, 10_000)),
	("sonnet-5-5", price(2_000, 100, 10_000)),
	("sonnet-5", price(2_000, 200, 10_000)),
	("sonnet-4-6", price(3_000, 300, 15_000)),
	("sonnet-4-5", price(3_000, 300, 15_000)),
	("sonnet-4", price(3_000, 300, 15_000)),
	(HAIKU, price(100, 10, 500)),
	("haiku-4-5", price(1_000, 100, 5_000)),
];

/// The one whose price goes by the length of the prompt.
const HAIKU: &str = "haiku-5-5";

/// What that costs with a long one.
const HAIKU_LONG: Price = price(500, 50, 2_500);

/// The tokens written to the cache, by how long they are kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
struct Written {
	/// For an hour.
	#[serde(default)]
	ephemeral_1h_input_tokens: Option<u64>,
}

/// What Claude's own servers did for an answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
struct Served {
	/// How often it searched the web.
	#[serde(default)]
	web_search_requests: Option<u64>,
}

/// What an answer used, as the API says it. A field that is not there, or null,
/// is none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(super) struct Usage {
	/// Tokens that went in and were neither written to the cache nor read from
	/// it.
	#[serde(default)]
	pub(super) input_tokens: Option<u64>,
	/// Those written to it.
	#[serde(default)]
	pub(super) cache_creation_input_tokens: Option<u64>,
	/// Those read from it.
	#[serde(default)]
	pub(super) cache_read_input_tokens: Option<u64>,
	/// Those that came out.
	#[serde(default)]
	pub(super) output_tokens: Option<u64>,
	/// Those written, by how long they are kept.
	#[serde(default)]
	cache_creation: Option<Written>,
	/// What the servers did.
	#[serde(default)]
	server_tool_use: Option<Served>,
	/// `fast`, which costs twice as much.
	#[serde(default)]
	speed: Option<String>,
	/// `us`, which costs a tenth more.
	#[serde(default)]
	inference_geo: Option<String>,
}

impl Usage {
	/// What a chat used of a model all in all: input, written to the cache, of
	/// that for an hour, read from it, output, and web searches.
	pub(super) fn of_all(
		[input, written, hour, read, output, searches]: [u64; 6],
	) -> Self {
		Self {
			input_tokens: Some(input),
			cache_creation_input_tokens: Some(written),
			cache_read_input_tokens: Some(read),
			output_tokens: Some(output),
			cache_creation: Some(Written {
				ephemeral_1h_input_tokens: Some(hour),
			}),
			server_tool_use: Some(Served {
				web_search_requests: Some(searches),
			}),
			speed: None,
			inference_geo: None,
		}
	}

	/// All tokens of it.
	pub(super) fn tokens(&self) -> u64 {
		[
			self.input_tokens,
			self.cache_creation_input_tokens,
			self.cache_read_input_tokens,
			self.output_tokens,
		]
		.into_iter()
		.flatten()
		.fold(0, u64::saturating_add)
	}

	/// Whether it costs more than the model's own price, which a sum over a
	/// chat does not tell.
	pub(super) fn is_dearer(&self) -> bool {
		self.is_fast() || self.is_in_us()
	}

	/// Whether it was answered in fast mode.
	fn is_fast(&self) -> bool {
		self.speed.as_deref() == Some("fast")
	}

	/// Whether it was to be answered in the United States.
	fn is_in_us(&self) -> bool {
		self.inference_geo.as_deref() == Some("us")
	}
}

/// A model's own name, `opus-5-6`, from what it is called in a file: with a
/// date or a variant at its end, or as a cloud names it.
#[must_use]
pub(super) fn name_of(model: &str) -> &str {
	let name = model
		.split_once("claude-")
		.map_or(model, |(_, after)| after);
	let name = name.split(['[', '@', ':']).next().unwrap_or(name);
	let name = name.strip_suffix("-v1").unwrap_or(name);
	match name.rsplit_once('-') {
		Some((before, day))
			if day.len() == 8 && day.bytes().all(|it| it.is_ascii_digit()) =>
		{
			before
		}
		_ => name,
	}
}

/// Whether the price of a model hangs on each prompt, so that a sum over a chat
/// does not tell it.
pub(super) fn is_by_length(name: &str) -> bool {
	name == HAIKU
}

/// What an answer costs, in billionths of a dollar, and whether that is only a
/// guess: of a model that is not known it is the price of the newest one of its
/// family, and none without one.
pub(super) fn of(name: &str, used: &Usage) -> (i64, bool) {
	let known = PRICES.iter().find(|(it, _)| *it == name);
	let near = || {
		let family = name.split('-').find(|it| {
			PRICES
				.iter()
				.any(|(one, _)| one.split('-').next() == Some(it))
		})?;
		PRICES.iter().find(|(it, _)| it.starts_with(family))
	};
	let Some((of, mut price)) = known.or_else(near).copied() else {
		return (0, true);
	};
	let count = |it: Option<u64>| it.unwrap_or(0);
	let written = count(used.cache_creation_input_tokens);
	let hour = used
		.cache_creation
		.map_or(0, |it| count(it.ephemeral_1h_input_tokens))
		.min(written);
	let (input, read) = (
		count(used.input_tokens),
		count(used.cache_read_input_tokens),
	);
	let prompt = input.saturating_add(written).saturating_add(read);
	if is_by_length(of) && prompt > LONG {
		price = HAIKU_LONG;
	}
	let mut all = [
		(input, price.input),
		(written - hour, price.input / 4 * 5),
		(hour, price.input * 2),
		(read, price.read),
		(count(used.output_tokens), price.output),
	]
	.into_iter()
	.fold(0_u64, |sum, (tokens, each)| {
		sum.saturating_add(tokens.saturating_mul(each))
	});
	if used.is_fast() {
		all = all.saturating_mul(2);
	}
	if used.is_in_us() {
		all = all.saturating_add(all / 10);
	}
	let searches = used
		.server_tool_use
		.map_or(0, |it| count(it.web_search_requests));
	all = all.saturating_add(searches.saturating_mul(SEARCH));
	(i64::try_from(all).unwrap_or(i64::MAX), known.is_none())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What a usage as a file has it costs, in billionths.
	fn cost(model: &str, usage: &str) -> (i64, bool) {
		let used: Usage = serde_json::from_str(usage).expect("it is read");
		of(name_of(model), &used)
	}

	#[test]
	fn a_model_is_known_by_each_of_its_names() {
		for name in [
			"claude-opus-5-6",
			"claude-opus-5-6[1m]",
			"claude-opus-5-6-20261104",
			"us.anthropic.claude-opus-5-6-20261104-v1:0",
			"claude-opus-5-6@20261104",
		] {
			assert_eq!(name_of(name), "opus-5-6", "{name}");
		}
		assert_eq!(name_of("claude-opus-4-20250514"), "opus-4");
	}

	/// Each kind of token has its own price.
	#[test]
	fn an_answer_costs_what_the_list_says() {
		let used = r#"{"input_tokens": 1000, "output_tokens": 100,
			"cache_creation_input_tokens": 3000,
			"cache_read_input_tokens": 20000,
			"cache_creation": {"ephemeral_5m_input_tokens": 1000,
				"ephemeral_1h_input_tokens": 2000},
			"server_tool_use": null, "speed": "standard"}"#;
		// 4 + 5 + 16 + 4 + 2 thousandths of a dollar.
		assert_eq!(cost("claude-opus-5-6", used), (31_000_000, false));
		let fast = used.replace("standard", "fast");
		assert_eq!(cost("claude-opus-5-6", &fast), (62_000_000, false));
		let us = used.replace("\"speed\"", "\"inference_geo\": \"us\", \"x\"");
		assert_eq!(cost("claude-opus-5-6", &us), (34_100_000, false));
		let search = used.replace("null", r#"{"web_search_requests": 2}"#);
		assert_eq!(cost("claude-opus-5-6", &search), (51_000_000, false));
	}

	#[test]
	fn a_long_prompt_costs_more_with_the_one_model_alone() {
		let used = |read: u64| {
			format!(
				r#"{{"cache_read_input_tokens": {read}, "output_tokens": 10}}"#
			)
		};
		let haiku = "claude-haiku-5-5";
		assert_eq!(cost(haiku, &used(100_000)).0, 1_005_000);
		assert_eq!(cost(haiku, &used(100_001)).0, 5_025_050);
		assert_eq!(cost("claude-sonnet-5-6", &used(200_000)).0, 20_100_000);
	}

	#[test]
	fn a_new_model_is_guessed_by_its_family() {
		let used = r#"{"output_tokens": 1000}"#;
		assert_eq!(cost("claude-opus-7", used), (20_000_000, true));
		assert_eq!(cost("claude-poem-1", used), (0, true));
	}
}
