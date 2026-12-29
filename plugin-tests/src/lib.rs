//! Runs the plugins' TypeScript against the programs that they start.
//!
//! Claude Code runs a plugin's hooks in an engine of its own, and
//! `claude plugin test` stands in for it, but lets a test neither start a program
//! nor open a file. So whether a plugin and its program understand each other, and
//! whether the plugin's SQL does what it should on a real database, is tried
//! here: the plugin's own code runs in a small JavaScript engine that is a part
//! of this program, and with it tests that may start programs.
//!
//! The tests are in `integration/` of each plugin. What they may ask of their
//! surroundings is in `testing.js`, and they import it as `testing`.

mod modules;
mod outside;

use std::{
	cell::RefCell,
	fmt::Write as _,
	path::Path,
	rc::Rc,
	sync::mpsc::{Receiver, channel},
	thread,
};

use rquickjs::{
	CatchResultExt, Context, Ctx, Function, Module, Promise, Runtime,
};
use serde_json::Value;

use crate::outside::Outside;

/// How much of the stack a test may use, in bytes.
const STACK: usize = 16 << 20;

/// How a test went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
	/// As it should.
	Passed,
	/// It was left out, for this reason.
	Skipped(String),
	/// It failed, for this reason.
	Failed(String),
}

/// A test that is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tested {
	/// What it is called.
	pub name: String,
	/// How it went.
	pub how: How,
}

/// Runs all tests of a file, one after another.
///
/// # Errors
/// That the file could not be read, or ended before its tests did; in words.
pub fn run(file: &Path) -> Result<Vec<Tested>, String> {
	let name = outside::real(file)
		.map_err(|why| format!("{}: {why}", file.display()))?;
	// The engine measures its stack from where it is made.
	let running = thread::Builder::new()
		.stack_size(STACK * 2)
		.spawn(move || in_engine(name))
		.map_err(|why| why.to_string())?;
	running
		.join()
		.map_err(|_| "the engine broke down".to_owned())?
}

/// Runs a script, and gives what it exports as its default. It gets `given` as
/// the global of that name, and imports files by their whole paths.
///
/// # Errors
/// That it failed; in words.
pub fn script(source: String, given: Value) -> Result<Value, String> {
	let running = thread::Builder::new()
		.stack_size(STACK * 2)
		.spawn(move || {
			let (runtime, ended, _) = engine()?;
			runtime.with(|ctx| {
				let given = ctx.json_parse(given.to_string()).map_err(words)?;
				ctx.globals().set("given", given).map_err(words)?;
				let (module, loaded) =
					Module::declare(ctx.clone(), "script", source)
						.and_then(Module::eval)
						.catch(&ctx)
						.map_err(words)?;
				until(&ctx, &loaded, &ended)?;
				let gave: rquickjs::Value =
					module.get("default").catch(&ctx).map_err(words)?;
				let gave = ctx.json_stringify(gave).map_err(words)?;
				let gave = gave.map(|it| it.to_string()).transpose();
				let gave = gave.map_err(words)?.unwrap_or_default();
				Ok(serde_json::from_str(&gave).unwrap_or_default())
			})
		})
		.map_err(|why| why.to_string())?;
	running
		.join()
		.map_err(|_| "the engine broke down".to_owned())?
}

/// Runs all tests of a file and says how each went, for a person. Fails if one
/// did, or if there is none.
///
/// # Panics
/// If a test failed, with all that did.
pub fn check(file: &Path) {
	let tested = run(file).unwrap_or_else(|why| panic!("{why}"));
	assert!(!tested.is_empty(), "{} has no tests", file.display());
	let mut failed = String::new();
	for Tested { name, how } in &tested {
		match how {
			How::Passed => println!("ok       {name}"),
			How::Skipped(why) => println!("skipped  {name}: {why}"),
			How::Failed(why) => {
				println!("FAILED   {name}");
				let _ = writeln!(failed, "\n{name}\n{why}");
			}
		}
	}
	assert!(failed.is_empty(), "{failed}");
}

/// What an error of the engine says.
fn words(why: impl std::fmt::Display) -> String {
	why.to_string()
}

/// The tests of a file that are over so far.
type Over = Rc<RefCell<Vec<Tested>>>;

/// Where it is told how a program that was started went.
type Ended = Receiver<(u32, String)>;

/// A new engine that has all of `testing.js`.
fn engine() -> Result<(Context, Ended, Over), String> {
	let runtime = Runtime::new().map_err(words)?;
	runtime.set_max_stack_size(STACK);
	runtime.set_loader(modules::Named, modules::Read);
	let context = Context::full(&runtime).map_err(words)?;
	let over = Over::default();
	let (tell, ended) = channel();
	context.with(|ctx| {
		offer(&ctx, Outside::new(tell), &over)
			.catch(&ctx)
			.map_err(words)?;
		// Also for a script that imports nothing of it.
		let loaded = Module::import(&ctx, "testing").map_err(words)?;
		until(&ctx, &loaded, &ended)
	})?;
	Ok((context, ended, over))
}

/// Runs a file in an engine of its own.
fn in_engine(name: String) -> Result<Vec<Tested>, String> {
	let (context, ended, over) = engine()?;
	context.with(|ctx| {
		let loaded = Module::import(&ctx, name).catch(&ctx).map_err(words)?;
		until(&ctx, &loaded, &ended)?;
		let all: Function = ctx.globals().get("runAll").map_err(words)?;
		let all: Promise = all.call(()).catch(&ctx).map_err(words)?;
		until(&ctx, &all, &ended)
	})?;
	Ok(over.take())
}

/// Gives the engine what `testing.js` is built on.
fn offer(ctx: &Ctx<'_>, outside: Outside, over: &Over) -> rquickjs::Result<()> {
	let globals = ctx.globals();
	let outside = Rc::new(outside);
	let asked = Rc::clone(&outside);
	globals.set(
		"outside",
		Function::new(ctx.clone(), move |what: String, input: String| {
			asked.answer(&what, &input)
		})?,
	)?;
	globals.set(
		"start",
		Function::new(ctx.clone(), move |id: u32, input: String| {
			outside.start(id, input);
		})?,
	)?;
	let over = Rc::clone(over);
	globals.set(
		"tell",
		Function::new(
			ctx.clone(),
			move |name: String, how: String, why: String| {
				let how = match how.as_str() {
					"passed" => How::Passed,
					"skipped" => How::Skipped(why),
					_ => How::Failed(why),
				};
				over.borrow_mut().push(Tested { name, how });
			},
		)?,
	)
}

/// Has the engine work until something is done. When it has nothing to do, a
/// program that was started is waited for.
fn until<'js>(
	ctx: &Ctx<'js>,
	work: &Promise<'js>,
	ended: &Ended,
) -> Result<(), String> {
	loop {
		match work.finish::<rquickjs::Value>() {
			Err(rquickjs::Error::WouldBlock) => {}
			done => return done.map(|_| ()).catch(ctx).map_err(words),
		}
		// Nothing else can wake it: there are no timers.
		let (id, told) = ended
			.recv_timeout(outside::PATIENCE)
			.map_err(|_| "a test waits for something that never comes")?;
		let tell: Function = ctx.globals().get("ended").map_err(words)?;
		tell.call::<_, ()>((id, told)).catch(ctx).map_err(words)?;
	}
}
