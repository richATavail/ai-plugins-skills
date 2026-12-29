//! Finds the files that a file imports, and reads them as the engine wants them:
//! TypeScript without its types.

use std::path::Path;

use oxc::{
	allocator::Allocator,
	codegen::Codegen,
	parser::Parser,
	semantic::SemanticBuilder,
	span::SourceType,
	transformer::{TransformOptions, Transformer},
};
use rquickjs::{
	Ctx, Error, Module, Result,
	loader::{ImportAttributes, Loader, Resolver},
};
use url::Url;

use crate::outside;

/// What tests import for what they may ask of their surroundings.
const TESTING: &str = "testing";

/// Finds what is imported: a file beside the one that does, or [`TESTING`].
pub struct Named;

impl Resolver for Named {
	fn resolve<'js>(
		&mut self,
		_ctx: &Ctx<'js>,
		base: &str,
		name: &str,
		_attributes: Option<ImportAttributes<'js>>,
	) -> Result<String> {
		if name == TESTING || Path::new(name).is_absolute() {
			return Ok(name.to_owned());
		}
		let failed =
			|why: String| Error::new_resolving_message(base, name, why);
		if !name.starts_with('.') {
			return Err(failed("neither a file nor `testing`".into()));
		}
		let folder = Path::new(base).parent().unwrap_or(Path::new(""));
		// Always the same name for one file, or it would be read twice.
		outside::real(&folder.join(name)).map_err(|why| failed(why.to_string()))
	}
}

/// Reads a file for the engine.
pub struct Read;

impl Loader for Read {
	fn load<'js>(
		&mut self,
		ctx: &Ctx<'js>,
		name: &str,
		_attributes: Option<ImportAttributes<'js>>,
	) -> Result<Module<'js>> {
		if name == TESTING {
			return Module::declare(
				ctx.clone(),
				TESTING,
				include_str!("testing.js"),
			);
		}
		let source = std::fs::read_to_string(name)?;
		let plain = without_types(Path::new(name), &source)
			.map_err(|why| Error::new_loading_message(name, why))?;
		let module = Module::declare(ctx.clone(), name, plain)?;
		if let Ok(address) = Url::from_file_path(name) {
			module.meta()?.set("url", address.as_str())?;
		}
		Ok(module)
	}
}

/// What a file says without its types.
fn without_types(
	file: &Path,
	source: &str,
) -> std::result::Result<String, String> {
	let allocator = Allocator::default();
	let kind = SourceType::from_path(file).map_err(|why| why.to_string())?;
	let read = Parser::new(&allocator, source, kind).parse();
	if let Some(why) = read.diagnostics.first() {
		return Err(why.to_string());
	}
	let mut program = read.program;
	let scoping = SemanticBuilder::new()
		.with_enum_eval(true)
		.build(&program)
		.semantic
		.into_scoping();
	let options = TransformOptions::default();
	let done = Transformer::new(&allocator, file, &options)
		.build_with_scoping(scoping, &mut program);
	if let Some(why) = done.diagnostics.first() {
		return Err(why.to_string());
	}
	Ok(Codegen::new().build(&program).code)
}
