//! Saves the view's screens as pictures for the tour in the documentation.
//!
//! `demo.sh --pictures <folder>` starts it on made-up work. It types to the view
//! as a person does, and writes what the terminal then shows as SVG: that stays
//! sharp at any size, and needs no other program.

use std::{
	env,
	error::Error,
	fmt::Write as _,
	fs,
	io::{Read, Write as _},
	path::Path,
	sync::mpsc::{Receiver, channel},
	thread,
	time::{Duration, Instant},
};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use vt100::{Cell, Color, Parser, Screen};

/// What goes wrong is told as it is: this is run by hand.
type Outcome<T> = Result<T, Box<dyn Error>>;

/// How wide the terminal is.
const COLS: u16 = 118;
/// How wide a character is drawn, in pixels.
const WIDE: f32 = 8.4;
/// How high a line is drawn.
const HIGH: f32 = 18.0;
/// The room around the screen.
const EDGE: f32 = 12.0;
/// The longest that a screen may take to come.
const PATIENCE: Duration = Duration::from_secs(20);
/// The terminal's colors, the bright ones last.
const COLORS: [&str; 16] = [
	"#14161a", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd",
	"#56b6c2", "#c8ccd4", "#7f848e", "#ff7b86", "#a9dc83", "#ffd585",
	"#7cc4ff", "#de8cf5", "#6fd3df", "#ffffff",
];
/// What is written in no color of its own.
const TEXT: &str = "#d4d7dd";
/// What it stands on.
const GROUND: &str = "#1e2127";

/// One picture: its name, how many lines the terminal has, and what is done to
/// get there: keys to press, or after an `@` words to put the mouse on, and words
/// to wait for after them.
type Picture = (&'static str, u16, &'static [(&'static str, &'static str)]);

/// All pictures of the tour. That of the history comes last: it acknowledges
/// what is finished, which then leaves the board. Those of [`OF_TWO`] are taken
/// only where they are named.
const PICTURES: [Picture; 21] = [
	("board", 30, &[("", "In development")]),
	(
		"piece",
		34,
		&[("", "Refund window"), ("\r", "Notes of its agents")],
	),
	(
		"log",
		14,
		&[
			("", "Refund window"),
			("\r", "Steps"),
			("\r", "test result"),
		],
	),
	("plan", 15, &[("", "In development"), ("p", "Old orders")]),
	(
		"release",
		14,
		&[
			("", "In development"),
			("p", "Reports"),
			("\x1b[A\x1b[A\r", "Needed, and not in it"),
			("c", "The list of 1.0 is closed"),
		],
	),
	(
		"plan-row",
		16,
		&[
			("", "In development"),
			("p", "Old orders"),
			("\x1b[B\r", "Its work"),
		],
	),
	(
		"question",
		22,
		&[
			("", "Refund window"),
			("\r", "Waiting on you"),
			("\t\t\r", "Up to a year"),
			("@brief", "copies it"),
		],
	),
	(
		"reviews",
		26,
		&[("", "In development"), ("]", "Unsorted"), ("]", "Found")],
	),
	(
		"happened",
		24,
		&[("", "In development"), ("e", "What happened")],
	),
	(
		"worktrees",
		20,
		&[("", "In development"), ("w", "free"), ("", "MB")],
	),
	("settings", 26, &[("", "In development"), (",", "for all")]),
	(
		"settings-change",
		28,
		&[
			("", "In development"),
			(",", "for all"),
			("\r", "Tab"),
			("\x7f5\r", "wait_minutes = 5"),
		],
	),
	(
		"colors",
		40,
		&[
			("", "In development"),
			(",", "c colors"),
			("c", "The box of what landed"),
			("\x1b[F", "Enter changes"),
			("\x1b[A\r", "as it comes]"),
			("\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C", "[■ magenta]"),
		],
	),
	("sessions", 12, &[("", "In development"), ("s", "Sessions")]),
	("keys", 40, &[("", "In development"), ("?", "Keys here")]),
	(
		"help",
		48,
		&[
			("", "In development"),
			("?", "Keys here"),
			("?", "Where to look"),
		],
	),
	("chats", 33, &[("", "Setup guide")]),
	("spending", 44, &[("", "Cost, estimated"), ("$", "By chat")]),
	(
		"itself",
		20,
		&[("", "Receipt emails"), ("\x1b[B\x1b[B\r", "by itself")],
	),
	("pick", 16, &[("", "Guides"), ("T", "All chats")]),
	(
		"history",
		14,
		&[
			("", "In development"),
			("A", "y yes"),
			("y", "In development"),
			("h", "Login limits"),
		],
	),
];

/// The pictures that need a second chat, what chats cost, or a piece that goes by
/// itself, which `demo.sh` adds after the others are taken.
const OF_TWO: [&str; 4] = ["chats", "pick", "spending", "itself"];

/// Takes in what the program writes until nothing came for this long.
fn settle(output: &Receiver<Vec<u8>>, screen: &mut Parser, quiet: u64) {
	while let Ok(bytes) = output.recv_timeout(Duration::from_millis(quiet)) {
		screen.process(&bytes);
	}
}

/// Starts the view, does what the picture asks for, and gives its screen.
fn taken(
	program: &str,
	folder: &str,
	(name, rows, steps): Picture,
) -> Outcome<Parser> {
	let size = PtySize {
		rows,
		cols: COLS,
		..PtySize::default()
	};
	let pair = native_pty_system().openpty(size)?;
	let mut command = CommandBuilder::new(program);
	command.arg("view");
	command.cwd(folder);
	command.env("TERM", "xterm-256color");
	command.env_remove("NO_COLOR");
	let mut child = pair.slave.spawn_command(command)?;
	drop(pair.slave);
	let mut reader = pair.master.try_clone_reader()?;
	let (sender, output) = channel();
	thread::spawn(move || {
		let mut buffer = [0; 8192];
		while let Ok(count @ 1..) = reader.read(&mut buffer) {
			if sender.send(buffer[..count].to_vec()).is_err() {
				break;
			}
		}
	});
	let mut keys = pair.master.take_writer()?;
	let mut screen = Parser::new(rows, COLS, 0);
	for (typed, wanted) in steps {
		let on = typed.strip_prefix('@');
		if let Some(words) = on {
			// The last one: the list has the same words above the details.
			let sought = format!("{words}⧉");
			let rows: Vec<String> = screen.screen().rows(0, COLS).collect();
			let mut found =
				rows.iter().enumerate().filter_map(|(row, text)| {
					let at = text.rfind(&sought)?;
					Some((text[..at].chars().count() + 2, row + 1))
				});
			let (col, row) = found.next_back().ok_or("no such link")?;
			keys.write_all(format!("\x1b[<35;{col};{row}M").as_bytes())?;
			keys.flush()?;
			settle(&output, &mut screen, 400);
		}
		let typed = if on.is_some() { "" } else { typed };
		for key in typed.split_inclusive(['\t', '\r', 'B']) {
			keys.write_all(key.as_bytes())?;
			keys.flush()?;
			settle(&output, &mut screen, 400);
		}
		let begun = Instant::now();
		while !screen.screen().contents().contains(wanted) {
			if begun.elapsed() > PATIENCE {
				let shown = screen.screen().contents();
				child.kill()?;
				return Err(format!("{name}: no {wanted}:\n{shown}").into());
			}
			settle(&output, &mut screen, 100);
		}
		// What is read in the background comes a little later.
		thread::sleep(Duration::from_millis(1500));
		settle(&output, &mut screen, 300);
	}
	child.kill()?;
	child.wait()?;
	Ok(screen)
}

/// A color as SVG has it; `None` for the terminal's own.
fn color(color: Color) -> Option<String> {
	match color {
		Color::Default => None,
		Color::Rgb(red, green, blue) => {
			Some(format!("#{red:02x}{green:02x}{blue:02x}"))
		}
		Color::Idx(at @ 0..=15) => Some(COLORS[usize::from(at)].to_owned()),
		Color::Idx(at @ 16..=231) => {
			let at = at - 16;
			let part = |it: u8| if it == 0 { 0 } else { 55 + it * 40 };
			let (red, green, blue) =
				(part(at / 36), part(at / 6 % 6), part(at % 6));
			Some(format!("#{red:02x}{green:02x}{blue:02x}"))
		}
		Color::Idx(at) => {
			let gray = 8 + (at - 232) * 10;
			Some(format!("#{gray:02x}{gray:02x}{gray:02x}"))
		}
	}
}

/// What a cell is written in and what it stands on, `None` for the ground.
fn colors(cell: &Cell) -> (String, Option<String>) {
	let text = color(cell.fgcolor()).unwrap_or_else(|| TEXT.into());
	let ground = color(cell.bgcolor());
	if cell.inverse() {
		(ground.unwrap_or_else(|| GROUND.into()), Some(text))
	} else {
		(text, ground)
	}
}

/// The line that a character of a box is, within its cell; `None` for any
/// other. Fonts leave gaps between those, so they are drawn.
fn line_of(sign: &str) -> Option<String> {
	let (w, h) = (WIDE, HIGH);
	let (x, y) = (w / 2.0, h / 2.0);
	Some(match sign {
		"─" => format!("M0 {y}H{w}"),
		"│" => format!("M{x} 0V{h}"),
		"╭" | "┌" => format!("M{x} {h}Q{x} {y} {w} {y}"),
		"╮" | "┐" => format!("M{x} {h}Q{x} {y} 0 {y}"),
		"╰" | "└" => format!("M{x} 0Q{x} {y} {w} {y}"),
		"╯" | "┘" => format!("M{x} 0Q{x} {y} 0 {y}"),
		"├" => format!("M{x} 0V{h}M{x} {y}H{w}"),
		"┤" => format!("M{x} 0V{h}M{x} {y}H0"),
		_ => return None,
	})
}

/// A screen as SVG.
fn svg(screen: &Screen) -> Outcome<String> {
	let (rows, cols) = screen.size();
	let width = f32::from(cols).mul_add(WIDE, 2.0 * EDGE);
	let height = f32::from(rows).mul_add(HIGH, 2.0 * EDGE);
	let mut svg = format!(
		"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} \
		 {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\" \
		 font-family=\"ui-monospace,SFMono-Regular,Menlo,Consolas,'DejaVu Sans \
		 Mono',monospace\" font-size=\"14\">\n<rect width=\"100%\" \
		 height=\"100%\" rx=\"8\" fill=\"{GROUND}\"/>\n"
	);
	for row in 0..rows {
		let top = f32::from(row).mul_add(HIGH, EDGE);
		let mut col = 0;
		while col < cols {
			let left = f32::from(col).mul_add(WIDE, EDGE);
			let Some(cell) = screen.cell(row, col) else {
				break;
			};
			let (text, ground) = colors(cell);
			let look =
				|it: &Cell| (colors(it), it.bold(), it.dim(), it.underline());
			// All that follows in the same colors goes with it.
			let mut words = String::new();
			let begun = col;
			let line = line_of(cell.contents());
			while let Some(next) = screen.cell(row, col) {
				let is_next = look(next) == look(cell)
					&& line_of(next.contents()) == line;
				if !is_next {
					break;
				}
				words.push_str(match next.contents() {
					"" if next.is_wide_continuation() => "",
					"" => " ",
					it => it,
				});
				col += 1;
			}
			let wide = f32::from(col - begun) * WIDE;
			if let Some(ground) = ground {
				writeln!(
					svg,
					"<rect x=\"{left:.1}\" y=\"{top:.1}\" width=\"{wide:.1}\" \
					 height=\"{HIGH}\" fill=\"{ground}\"/>"
				)?;
			}
			let faint = if cell.dim() { " opacity=\".6\"" } else { "" };
			if let Some(line) = line {
				for at in 0..col - begun {
					let left = f32::from(at).mul_add(WIDE, left);
					writeln!(
						svg,
						"<path transform=\"translate({left:.1} {top:.1})\" \
						 d=\"{line}\" fill=\"none\" stroke=\"{text}\"{faint}/>"
					)?;
				}
				continue;
			}
			let under = if cell.underline() {
				" text-decoration=\"underline\""
			} else {
				""
			};
			let bold = if cell.bold() {
				" font-weight=\"bold\""
			} else {
				""
			};
			put_words(
				&mut svg,
				&words,
				(left, top),
				&format!("fill=\"{text}\"{bold}{under}{faint}"),
			)?;
		}
	}
	svg.push_str("</svg>\n");
	Ok(svg)
}

/// Puts made-up numbers where the page with the worktrees says how much of the
/// disk is free: all else in a picture is of the made-up project, and that is of
/// the computer it was taken on.
fn without_own_disk(svg: &str) -> String {
	let lines: Vec<&str> = svg.lines().collect();
	let has = |at: usize, word: &str| {
		lines
			.get(at)
			.is_some_and(|it| it.contains(&format!(">{word}<")))
	};
	let mut made_up = String::new();
	for (at, line) in lines.iter().enumerate() {
		let is_disk = (has(at + 1, "GB") || has(at + 1, "TB"))
			&& (has(at + 2, "free,") || has(at + 2, "with"));
		let number = line
			.split_once("</text>")
			.and_then(|(rest, _)| rest.rsplit_once('>'));
		match number.filter(|_| is_disk) {
			Some((before, number)) => {
				// With what the system could clear away there is more.
				let digits = if has(at + 2, "with") { "468" } else { "246" };
				let mut digits = digits.chars().cycle();
				let number: String = number
					.chars()
					.map(|it| {
						if it.is_ascii_digit() {
							digits.next().unwrap_or(it)
						} else {
							it
						}
					})
					.collect();
				made_up.push_str(before);
				made_up.push('>');
				made_up.push_str(&number);
				made_up.push_str("</text>");
			}
			None => made_up.push_str(line),
		}
		made_up.push('\n');
	}
	made_up
}

/// Writes words where they stand. Each is placed by itself: a font of another
/// width then moves none of them out of its column.
fn put_words(
	svg: &mut String,
	words: &str,
	(left, top): (f32, f32),
	look: &str,
) -> Outcome<()> {
	let base = top + HIGH * 0.72;
	let mut at = 0_u16;
	for word in words.split_inclusive(' ') {
		let count = u16::try_from(word.chars().count())?;
		let shown = word.trim_end();
		let long = u16::try_from(shown.chars().count())?;
		if long > 0 {
			let x = f32::from(at).mul_add(WIDE, left);
			let safe = shown
				.replace('&', "&amp;")
				.replace('<', "&lt;")
				.replace('>', "&gt;");
			writeln!(
				svg,
				"<text x=\"{x:.1}\" y=\"{base:.1}\" textLength=\"{:.1}\" \
				 {look}>{safe}</text>",
				f32::from(long) * WIDE
			)?;
		}
		at += count;
	}
	Ok(())
}

/// Takes all pictures: `pictures <foreman> <project's folder> <where to>`, or
/// those alone that are named after it.
fn main() -> Outcome<()> {
	let given: Vec<String> = env::args().skip(1).collect();
	let [program, folder, to, only @ ..] = given.as_slice() else {
		return Err("pictures <foreman> <project> <folder> [name…]".into());
	};
	fs::create_dir_all(to)?;
	let take = |picture: Picture| -> bool {
		let name = picture.0;
		let kept = taken(program, folder, picture).and_then(|screen| {
			let file = Path::new(to).join(format!("{name}.svg"));
			fs::write(file, without_own_disk(&svg(screen.screen())?))?;
			Ok(screen.screen().contents())
		});
		match kept {
			Ok(ref text) => println!("{name}\n{text}"),
			Err(ref error) => eprintln!("{error}"),
		}
		kept.is_ok()
	};
	let wanted: Vec<Picture> = PICTURES
		.into_iter()
		.filter(|it| {
			only.iter().any(|name| name == it.0)
				|| only.is_empty() && !OF_TWO.contains(&it.0)
		})
		.collect();
	// Some at a time; that of the history changes the board, so it is alone.
	let (last, others): (Vec<Picture>, Vec<Picture>) =
		wanted.into_iter().partition(|it| it.0 == "history");
	let mut missing = 0;
	for some in others.chunks(4).chain(last.chunks(1)) {
		missing += thread::scope(|scope| {
			let begun: Vec<_> =
				some.iter().map(|it| scope.spawn(|| take(*it))).collect();
			let has_failed = |it: thread::ScopedJoinHandle<'_, bool>| {
				!it.join().unwrap_or(false)
			};
			begun.into_iter().map(has_failed).filter(|it| *it).count()
		});
	}
	if missing > 0 {
		return Err(format!("{missing} could not be taken").into());
	}
	Ok(())
}
