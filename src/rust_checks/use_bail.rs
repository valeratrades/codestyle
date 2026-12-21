//! Lint to replace `return Err(eyre!(...))` with `bail!(...)`, importing `bail` where `eyre` is imported.

use std::{collections::HashSet, path::Path};

use syn::{Block, Expr, ExprCall, ExprMacro, ExprReturn, Item, ItemMod, Macro, Stmt, UseTree, spanned::Spanned, visit::Visit};

use super::{Fix, Violation, path_rewrite::span_to_byte, skip::SkipVisitor};

const RULE: &str = "use-bail";
pub fn check(path: &Path, content: &str, file: &syn::File) -> Vec<Violation> {
	let visitor = UseBailVisitor {
		path_str: path.display().to_string(),
		content,
		violations: Vec::new(),
		seen_spans: HashSet::new(),
		scopes: vec![Scope::of(content, true, file.items.iter())],
	};
	let mut skip_visitor = SkipVisitor::for_rule(visitor, content, RULE);
	skip_visitor.visit_file(file);
	skip_visitor.inner.violations
}

/// What a module or block brings into scope by its own `use` items. Blocks see their enclosing scopes up to the nearest module; a module sees none.
struct Scope {
	is_module: bool,
	bail_imported: bool,
	/// `(byte after the \`use\` that brings in \`eyre!\`, its indentation, its path prefix)`
	eyre_import: Option<(usize, String, String)>,
}

impl Scope {
	fn of<'i>(content: &str, is_module: bool, items: impl Iterator<Item = &'i Item>) -> Self {
		let mut scope = Self {
			is_module,
			bail_imported: false,
			eyre_import: None,
		};
		for item in items {
			if let Item::Use(use_item) = item {
				let start = span_to_byte(content, use_item.span().start()).expect("span from the parsed content");
				let end = span_to_byte(content, use_item.span().end()).expect("span from the parsed content");
				let line_start = content[..start].rfind('\n').map_or(0, |i| i + 1);
				let indent: String = content[line_start..start].chars().take_while(|c| c.is_whitespace()).collect();
				scope.scan_use((end, &indent), &use_item.tree, "");
			}
		}
		scope
	}

	/// `after`: byte after the `use` item and its indentation
	fn scan_use(&mut self, after: (usize, &str), tree: &UseTree, prefix: &str) {
		let is_eyre_path = matches!(prefix, "eyre" | "color_eyre::eyre");
		match tree {
			UseTree::Path(path) => {
				let prefix = if prefix.is_empty() { path.ident.to_string() } else { format!("{prefix}::{}", path.ident) };
				self.scan_use(after, &path.tree, &prefix);
			}
			UseTree::Name(name) if name.ident == "bail" => self.bail_imported = true,
			UseTree::Rename(rename) if rename.rename == "bail" => self.bail_imported = true,
			UseTree::Glob(_) if is_eyre_path => self.bail_imported = true,
			UseTree::Name(name) if name.ident == "eyre" && is_eyre_path && self.eyre_import.is_none() => self.eyre_import = Some((after.0, after.1.to_string(), prefix.to_string())),
			UseTree::Group(group) =>
				for item in &group.items {
					self.scan_use(after, item, prefix);
				},
			UseTree::Name(_) | UseTree::Rename(_) | UseTree::Glob(_) => {}
		}
	}
}

struct UseBailVisitor<'a> {
	path_str: String,
	content: &'a str,
	violations: Vec<Violation>,
	seen_spans: HashSet<(usize, usize)>,
	scopes: Vec<Scope>,
}

impl UseBailVisitor<'_> {
	fn check_return_err(&mut self, return_expr: &ExprReturn) {
		let Some(ref expr) = return_expr.expr else {
			return;
		};
		let Expr::Call(call) = expr.as_ref() else {
			return;
		};
		if !is_err_call(call) {
			return;
		}
		let Some(Expr::Macro(macro_expr)) = call.args.first() else {
			return;
		};
		let macro_name = get_macro_name(&macro_expr.mac);
		if macro_name != "eyre" {
			return;
		}

		let key = (return_expr.span().start().line, return_expr.span().start().column);
		if !self.seen_spans.insert(key) {
			return;
		}

		self.violations.push(Violation {
			rule: RULE,
			hint: "use `bail!(...)` instead",
			file: self.path_str.clone(),
			line: return_expr.span().start().line,
			column: return_expr.span().start().column,
			detail: Some(format!("`return Err({macro_name}!(...))`")),
			fix: self.create_fix(return_expr, macro_expr),
		});
	}

	fn create_fix(&self, return_expr: &ExprReturn, macro_expr: &ExprMacro) -> Option<Fix> {
		let byte = |pos| span_to_byte(self.content, pos).expect("span from the parsed content");
		let delim = macro_expr.mac.delimiter.span();
		let args = &self.content[byte(delim.open().end())..byte(delim.close().start())];
		let return_start = byte(return_expr.span().start());
		let return_end = byte(return_expr.span().end());

		if macro_expr.mac.path.segments.len() > 1 {
			let path = &self.content[byte(macro_expr.mac.path.span().start())..byte(macro_expr.mac.path.span().end())];
			let path = path.strip_suffix("eyre").expect("last segment is `eyre`");
			return Some(Fix {
				start_byte: return_start,
				end_byte: return_end,
				replacement: format!("{path}bail!({args})"),
			});
		}

		let bail_call = format!("bail!({args})");
		let mut visible = Vec::new();
		for scope in self.scopes.iter().rev() {
			visible.push(scope);
			if scope.is_module {
				break;
			}
		}
		if visible.iter().any(|scope| scope.bail_imported) {
			return Some(Fix {
				start_byte: return_start,
				end_byte: return_end,
				replacement: bail_call,
			});
		}
		// `eyre!` reaching here through a glob or `#[macro_use]` leaves no place known to import `bail` into
		let (import_at, indent, prefix) = visible.iter().find_map(|scope| scope.eyre_import.as_ref())?;
		let import = format!("\n{indent}use {prefix}::bail;");
		Some(if *import_at < return_start {
			Fix {
				start_byte: *import_at,
				end_byte: return_end,
				replacement: format!("{import}{}{bail_call}", &self.content[*import_at..return_start]),
			}
		} else {
			Fix {
				start_byte: return_start,
				end_byte: *import_at,
				replacement: format!("{bail_call}{}{import}", &self.content[return_end..*import_at]),
			}
		})
	}
}

impl<'a> Visit<'a> for UseBailVisitor<'a> {
	fn visit_expr_return(&mut self, node: &'a ExprReturn) {
		self.check_return_err(node);
		syn::visit::visit_expr_return(self, node);
	}

	fn visit_item_mod(&mut self, node: &'a ItemMod) {
		let Some((_, items)) = &node.content else {
			return;
		};
		self.scopes.push(Scope::of(self.content, true, items.iter()));
		syn::visit::visit_item_mod(self, node);
		self.scopes.pop();
	}

	fn visit_block(&mut self, node: &'a Block) {
		let items = node.stmts.iter().filter_map(|stmt| match stmt {
			Stmt::Item(item) => Some(item),
			_ => None,
		});
		self.scopes.push(Scope::of(self.content, false, items));
		syn::visit::visit_block(self, node);
		self.scopes.pop();
	}
}

fn is_err_call(call: &ExprCall) -> bool {
	if let Expr::Path(path) = call.func.as_ref()
		&& let Some(segment) = path.path.segments.last()
	{
		return segment.ident == "Err";
	}
	false
}

fn get_macro_name(mac: &Macro) -> String {
	mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default()
}
