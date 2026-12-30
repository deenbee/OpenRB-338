//! The macro `orb_module!` of orb-module-sdk, which documents it.
//!
//! It reads `module.toml` while the module's crate compiles, with the reader the app itself uses
//! (orb-modules), so the two cannot disagree about what a good manifest is. The code it makes is
//! written as text and parsed at the end: there is little of it, and that needs no other crate.

use proc_macro::{TokenStream, TokenTree};

mod expand;

/// Makes the types `Controls`, `Changed`, `Meters` and `Io` of a module, and the functions orb
/// calls, from its `module.toml`. See the crate `orb-module-sdk`.
#[proc_macro]
pub fn orb_module(input: TokenStream) -> TokenStream {
    let made = arguments(input).and_then(|(module, file)| {
        let dir = std::env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| vec!["orb_module! needs cargo: CARGO_MANIFEST_DIR is not set".into()])?;
        expand::expand(&module, dir.as_ref(), &file)
    });
    let text = made.unwrap_or_else(|errors: Vec<String>| {
        let errors = errors
            .iter()
            .map(|e| format!("::core::compile_error!({e:?});\n"));
        errors.collect()
    });
    text.parse().expect("the macro makes Rust")
}

/// The module's type, as text, and the path of the manifest.
fn arguments(input: TokenStream) -> Result<(String, String), Vec<String>> {
    let wrong = || vec!["expected orb_module!(MyModule, \"module.toml\")".to_string()];
    let is_comma = |t: &TokenTree| matches!(t, TokenTree::Punct(p) if p.as_char() == ',');
    let mut tokens: Vec<TokenTree> = input.into_iter().collect();
    if tokens.last().is_some_and(is_comma) {
        tokens.pop();
    }
    let Some(TokenTree::Literal(file)) = tokens.pop() else {
        return Err(wrong());
    };
    let file = file.to_string();
    let file = file
        .strip_prefix('"')
        .and_then(|f| f.strip_suffix('"'))
        .filter(|f| !f.is_empty() && !f.contains('\\'))
        .ok_or_else(wrong)?;
    if !tokens.pop().as_ref().is_some_and(is_comma) || tokens.is_empty() {
        return Err(wrong());
    }
    let module = tokens.into_iter().collect::<TokenStream>().to_string();
    Ok((module, file.to_string()))
}
