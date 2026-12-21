//! Rust scene registries use literal names in calls to shot and component.

use super::{App, Declared, DeclaredError, Marks, Name, read_source};
use std::path::Path;
use syn::parse::ParseStream;
use syn::parse::discouraged::AnyDelimiter;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprCall, ExprLit, Lit};

pub(crate) fn declared_in_rust(path: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
    let source = read_source(path)?;
    let file = syn::parse_file(&source).map_err(|error| DeclaredError::Rust(path.into(), error))?;
    let mut registry = Registry {
        path,
        app,
        calls: Vec::new(),
    };
    if !test_code(&file.attrs) {
        registry.visit_file(&file);
    }
    registry.calls.into_iter().collect()
}

fn test_code(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|part| part.ident == "test")
            || (attr.path().is_ident("cfg")
                && attr
                    .parse_args::<syn::Meta>()
                    .is_ok_and(|meta| meta.path().is_ident("test")))
    })
}

struct Registry<'a> {
    path: &'a Path,
    app: &'a App,
    calls: Vec<Result<Declared, DeclaredError>>,
}

impl Registry<'_> {
    // A macro can separate its inputs with arbitrary tokens. Descend into
    // groups, but parse the calls themselves as Rust, just as outside macros.
    fn macro_input(&mut self, input: ParseStream) -> syn::Result<()> {
        let mut method_or_definition = false;
        while !input.is_empty() {
            let cursor = input.cursor();
            let follows_dot_or_fn = method_or_definition;
            method_or_definition = input.peek(syn::Token![.]) || input.peek(syn::Token![fn]);
            if !follows_dot_or_fn
                && cursor.ident().is_some_and(|(id, _)| is_scene(&id))
                && input.peek2(syn::token::Paren)
            {
                self.visit_expr(&input.parse::<Expr>()?);
            } else if cursor.any_group().is_some() {
                let (_, _, contents) = input.parse_any_delimiter()?;
                self.macro_input(&contents)?;
            } else {
                input.step(|cursor| {
                    let (_, rest) = cursor
                        .token_tree()
                        .ok_or_else(|| cursor.error("expected a macro token"))?;
                    Ok(((), rest))
                })?;
            }
        }
        Ok(())
    }

    fn scene(&self, call: &ExprCall, component: bool) -> Result<Declared, DeclaredError> {
        let invalid =
            |why| DeclaredError::Rust(self.path.into(), syn::Error::new_spanned(call, why));
        let Some(Expr::Lit(ExprLit {
            lit: Lit::Str(id), ..
        })) = call.args.first()
        else {
            return Err(invalid(
                "The first argument of shot or component must give the full board name as a string literal.",
            ));
        };
        let name = Name::parse_in(&id.value(), self.app)
            .map_err(|error| DeclaredError::Name(self.path.into(), error))?;
        if component != matches!(name, Name::Component(_)) {
            return Err(invalid(
                "Use shot for a screen name and component for a component name.",
            ));
        }
        Ok(Declared {
            name,
            file: self.path.into(),
            marks: Marks::default(),
        })
    }
}

fn is_scene(id: &syn::Ident) -> bool {
    id == "shot" || id == "component"
}

impl<'ast> Visit<'ast> for Registry<'_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if !test_code(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        if !test_code(&function.attrs) {
            visit::visit_item_fn(self, function);
        }
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(path) = &*call.func
            && let Some(part) = path.path.segments.last()
            && is_scene(&part.ident)
        {
            self.calls.push(self.scene(call, part.ident == "component"));
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if let Err(error) = mac.parse_body_with(|input: ParseStream| self.macro_input(input)) {
            self.calls
                .push(Err(DeclaredError::Rust(self.path.into(), error)));
        }
    }
}
