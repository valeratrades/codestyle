use crate::utils::{assert_check_passing, opts_for, test_case, test_case_assert_only};

fn opts() -> codestyle::rust_checks::RustCheckOptions {
	opts_for("use_bail")
}

// === Passing cases ===

#[test]
fn bail_already_used_passes() {
	assert_check_passing(
		r#"
		use eyre::bail;

		fn test() -> eyre::Result<()> {
			bail!("something went wrong");
		}
		"#,
		&opts(),
	);
}

#[test]
fn plain_return_err_not_modified() {
	assert_check_passing(
		r#"
		use std::io;

		fn test() -> io::Result<()> {
			return Err(io::Error::new(io::ErrorKind::Other, "error"));
		}
		"#,
		&opts(),
	);
}

#[test]
fn err_without_return_not_modified() {
	assert_check_passing(
		r#"
		use eyre::eyre;

		fn test() -> eyre::Result<i32> {
			let result: Result<i32, _> = Err(eyre!("error"));
			result
		}
		"#,
		&opts(),
	);
}

// === Violation cases ===

#[test]
fn return_err_eyre_simple() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::eyre;

		fn test() -> eyre::Result<()> {
			return Err(eyre!("something went wrong"));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::eyre;
	use eyre::bail;

	fn test() -> eyre::Result<()> {
		bail!("something went wrong");
	}
	"#);
}

#[test]
fn return_err_eyre_with_color_eyre_import() {
	insta::assert_snapshot!(test_case(
		r#"
		use color_eyre::eyre::{Result, eyre};

		fn test() -> Result<()> {
			return Err(eyre!("something went wrong"));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use color_eyre::eyre::{Result, eyre};
	use color_eyre::eyre::bail;

	fn test() -> Result<()> {
		bail!("something went wrong");
	}
	"#);
}

#[test]
fn multiple_return_err_eyre_in_function() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::eyre;

		fn test(x: i32) -> eyre::Result<()> {
			if x < 0 {
				return Err(eyre!("negative value"));
			}
			if x > 100 {
				return Err(eyre!("value too large"));
			}
			Ok(())
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:5: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead
	[use-bail] /main.rs:8: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::eyre;
	use eyre::bail;

	fn test(x: i32) -> eyre::Result<()> {
		if x < 0 {
			bail!("negative value");
		}
		if x > 100 {
			bail!("value too large");
		}
		Ok(())
	}
	"#);
}

#[test]
fn return_err_with_format_args() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::eyre;

		fn test(x: i32) -> eyre::Result<()> {
			return Err(eyre!("invalid value: {}", x));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::eyre;
	use eyre::bail;

	fn test(x: i32) -> eyre::Result<()> {
		bail!("invalid value: {}", x);
	}
	"#);
}

#[test]
fn return_err_with_multibyte_chars_in_message() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::eyre;

		fn test() -> eyre::Result<()> {
			return Err(eyre!("source dir not found at '{}' — run `apply translate` first", source_dir.display()));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::eyre;
	use eyre::bail;

	fn test() -> eyre::Result<()> {
		bail!("source dir not found at '{}' — run `apply translate` first", source_dir.display());
	}
	"#);
}

#[test]
fn bail_import_not_added_when_present() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::{eyre, bail};

		fn test() -> eyre::Result<()> {
			return Err(eyre!("error"));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::{eyre, bail};

	fn test() -> eyre::Result<()> {
		bail!("error");
	}
	"#);
}

// === Scoping: `bail!` must resolve where it is written ===

#[test]
fn eyre_imported_only_in_fn_body_gets_bail_there() {
	insta::assert_snapshot!(test_case(
		r#"
		fn check(x: i32) -> color_eyre::Result<()> {
			use color_eyre::eyre::eyre;
			if x < 0 {
				return Err(eyre!("negative: {}", x));
			}
			Ok(())
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	fn check(x: i32) -> color_eyre::Result<()> {
		use color_eyre::eyre::eyre;
		use color_eyre::eyre::bail;
		if x < 0 {
			bail!("negative: {}", x);
		}
		Ok(())
	}
	"#);
}

#[test]
fn bail_of_another_module_is_not_in_scope() {
	insta::assert_snapshot!(test_case(
		r#"
		use eyre::bail;

		mod inner {
			use eyre::eyre;

			fn f() -> eyre::Result<()> {
				return Err(eyre!("inner"));
			}
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:7: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use eyre::bail;

	mod inner {
		use eyre::eyre;
		use eyre::bail;

		fn f() -> eyre::Result<()> {
			bail!("inner");
		}
	}
	"#);
}

#[test]
fn multiline_use_group_gets_bail_after_it() {
	insta::assert_snapshot!(test_case(
		r#"
		use color_eyre::eyre::{
			Result,
			eyre,
		};

		fn test() -> Result<()> {
			return Err(eyre!("something went wrong"));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:7: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	use color_eyre::eyre::{
		Result,
		eyre,
	};
	use color_eyre::eyre::bail;

	fn test() -> Result<()> {
		bail!("something went wrong");
	}
	"#);
}

#[test]
fn qualified_eyre_becomes_qualified_bail() {
	insta::assert_snapshot!(test_case(
		r#"
		fn test() -> color_eyre::Result<()> {
			return Err(color_eyre::eyre::eyre!("something went wrong"));
		}
		"#,
		&opts(),
	), @r#"
	# Assert mode
	[use-bail] /main.rs:2: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead

	# Format mode
	fn test() -> color_eyre::Result<()> {
		color_eyre::eyre::bail!("something went wrong");
	}
	"#);
}

#[test]
fn eyre_from_unknown_glob_is_reported_not_fixed() {
	insta::assert_snapshot!(test_case_assert_only(
		r#"
		use crate::prelude::*;

		fn test() -> eyre::Result<()> {
			return Err(eyre!("something went wrong"));
		}
		"#,
		&opts(),
	), @"
	[use-bail] /main.rs:4: `return Err(eyre!(...))`
	HINT: use `bail!(...)` instead
	");
}
