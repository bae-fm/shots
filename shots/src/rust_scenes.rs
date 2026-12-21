//! Rust scene registries use literal names in calls to shot and component.

use super::{App, Declared, DeclaredError, Marks, Name, read_source};
use std::path::Path;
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
            && (part.ident == "shot" || part.ident == "component")
        {
            self.calls.push(self.scene(call, part.ident == "component"));
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if !mac.path.is_ident("vec") {
            return;
        }
        // syn treats macro input as tokens. Read vec![a, b] as a list of
        // expressions, including nested calls, and leave vec![a; n] alone.
        let parsed = mac.parse_body_with(|input: syn::parse::ParseStream| {
            while !input.is_empty() {
                let expr = input.parse::<Expr>()?;
                if input.peek(syn::Token![;]) {
                    input.parse::<syn::Token![;]>()?;
                    input.parse::<Expr>()?;
                    break;
                }
                self.visit_expr(&expr);
                if !input.is_empty() {
                    input.parse::<syn::Token![,]>()?;
                }
            }
            Ok(())
        });
        if let Err(error) = parsed {
            self.calls
                .push(Err(DeclaredError::Rust(self.path.into(), error)));
        }
    }
}
