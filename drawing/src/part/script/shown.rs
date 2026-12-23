//! What the text of a script shows about its calls and the objects that its
//! statements set properties of, by which script.rs can leave some of them
//! out:
//!
//! - a call that does no more than make a value changes nothing else when it
//!   does not run. Its function assigns to nothing that it does not declare,
//!   and calls no function but `React`'s (not its hooks), the script's own
//!   functions of the same kind and the methods of `METHODS`;
//! - a property that a statement sets is found only through its object when
//!   the script itself makes that object, as a function or as a literal.
//!
//! What the text does not show is not so.

use super::{children, field, is_data, is_function, parts};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// The methods that only make a value: none changes the object it is called
/// on, and none calls a function it is given.
const METHODS: [&str; 15] = [
    "charAt",
    "concat",
    "endsWith",
    "includes",
    "indexOf",
    "join",
    "padStart",
    "repeat",
    "slice",
    "split",
    "startsWith",
    "substring",
    "toLowerCase",
    "toUpperCase",
    "trim",
];

/// The functions of the browser that only make a value.
const FUNCTIONS: [&str; 6] = [
    "Boolean",
    "Number",
    "String",
    "isNaN",
    "parseFloat",
    "parseInt",
];

#[derive(Debug, Default)]
pub(super) struct Shown {
    /// The ids of the calls that do no more than make a value.
    pub(super) makes: HashSet<usize>,
    /// The ids of the assignments of a property of an object that the script
    /// makes, as in `Card.over = true`, each with what that object is.
    pub(super) sets: HashMap<usize, Own>,
}

/// An object that the script makes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Own {
    Function,
    /// An object or an array that the script writes, whose keys what takes it
    /// can list, as React does those of a style.
    Literal,
}

/// What a name is bound to.
#[derive(Clone, Copy)]
enum Binding<'t> {
    Function(Node<'t>),
    /// An object or an array that the script writes.
    Literal,
    /// `React`, or what it has.
    React,
    Other,
}

/// The names that a function, or the script, declares.
struct Scope<'t> {
    parent: Option<usize>,
    names: HashMap<&'t str, Vec<Binding<'t>>>,
}

/// The script's scopes, each by the id of its function or of the program, and
/// what the script has to be asked about.
struct Script<'t> {
    text: &'t str,
    scopes: HashMap<usize, Scope<'t>>,
    functions: Vec<Node<'t>>,
    /// Each call and each assignment, with the scope it is in.
    calls: Vec<(Node<'t>, usize)>,
    assignments: Vec<(Node<'t>, usize)>,
}

pub(super) fn of(program: Node, text: &str) -> Shown {
    let mut script = Script {
        text,
        scopes: HashMap::new(),
        functions: Vec::new(),
        calls: Vec::new(),
        assignments: Vec::new(),
    };
    script.open(program.id(), None);
    script.walk(program, program.id());
    script.assign();
    let pure = script.pure();
    let makes = script
        .calls
        .iter()
        .filter(|(call, scope)| {
            let arguments = field(*call, "arguments").map(parts).unwrap_or_default();
            script
                .called(*call, *scope)
                .is_some_and(|called| called.iter().all(|function| pure.contains(function)))
                && arguments.into_iter().all(is_data)
        })
        .map(|(call, _)| call.id())
        .collect();
    let sets = script
        .assignments
        .iter()
        .filter_map(|(assignment, scope)| {
            Some((assignment.id(), script.sets_own(*assignment, *scope)?))
        })
        .collect();
    Shown { makes, sets }
}

impl<'t> Script<'t> {
    fn slice(&self, node: Node) -> &'t str {
        &self.text[node.byte_range()]
    }

    fn open(&mut self, id: usize, parent: Option<usize>) {
        let names = HashMap::new();
        self.scopes.insert(id, Scope { parent, names });
    }

    fn bind(&mut self, scope: usize, name: Node<'t>, binding: Binding<'t>) {
        let name = self.slice(name);
        let scope = self.scopes.get_mut(&scope).expect("a scope is open");
        scope.names.entry(name).or_default().push(binding);
    }

    /// Binds each name of the pattern <node> to what the text does not show.
    fn bind_pattern(&mut self, scope: usize, node: Node<'t>) {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                self.bind(scope, node, Binding::Other);
            }
            _ => {
                for part in parts(node) {
                    self.bind_pattern(scope, part);
                }
            }
        }
    }

    /// The scope that declares <name> for code in <scope>, with its bindings;
    /// none for a name of the browser.
    fn resolve(&self, mut scope: usize, name: &str) -> Option<(usize, &[Binding<'t>])> {
        loop {
            let found = &self.scopes[&scope];
            if let Some(bindings) = found.names.get(name) {
                return Some((scope, bindings));
            }
            scope = found.parent?;
        }
    }

    fn walk(&mut self, node: Node<'t>, mut scope: usize) {
        let declaration = matches!(
            node.kind(),
            "function_declaration" | "generator_function_declaration"
        );
        if declaration || is_function(node) || node.kind() == "method_definition" {
            if declaration {
                let name = field(node, "name").expect("a declared function has a name");
                self.bind(scope, name, Binding::Function(node));
            }
            self.open(node.id(), Some(scope));
            scope = node.id();
            self.functions.push(node);
            if !declaration
                && node.kind() != "method_definition"
                && let Some(name) = field(node, "name")
            {
                self.bind(scope, name, Binding::Function(node));
            }
            for parameters in ["parameters", "parameter"] {
                if let Some(parameters) = field(node, parameters) {
                    self.bind_pattern(scope, parameters);
                }
            }
        }
        match node.kind() {
            "variable_declarator" => {
                let name = field(node, "name").expect("a declaration names its variable");
                if name.kind() == "identifier" {
                    let binding = self.binding(field(node, "value"));
                    self.bind(scope, name, binding);
                } else {
                    self.bind_pattern(scope, name);
                }
            }
            "class_declaration" => {
                if let Some(name) = field(node, "name") {
                    self.bind(scope, name, Binding::Other);
                }
            }
            "catch_clause" => {
                if let Some(parameter) = field(node, "parameter") {
                    self.bind_pattern(scope, parameter);
                }
            }
            "for_in_statement" => {
                if let Some(left) = field(node, "left") {
                    self.bind_pattern(scope, left);
                }
            }
            "call_expression" => self.calls.push((node, scope)),
            "assignment_expression" | "augmented_assignment_expression" | "update_expression" => {
                self.assignments.push((node, scope));
            }
            _ => {}
        }
        for child in parts(node) {
            self.walk(child, scope);
        }
    }

    /// What a variable set to <value> is bound to.
    fn binding(&self, value: Option<Node<'t>>) -> Binding<'t> {
        let Some(value) = value else {
            return Binding::Other;
        };
        match value.kind() {
            _ if is_function(value) => Binding::Function(value),
            "object" | "array" => Binding::Literal,
            "member_expression" => {
                let object = field(value, "object").map(|object| self.slice(object));
                if self.slice(value) == "window.React" || object == Some("React") {
                    Binding::React
                } else {
                    Binding::Other
                }
            }
            _ => Binding::Other,
        }
    }

    /// Binds each name that code assigns to what the text does not show.
    fn assign(&mut self) {
        let assigned: Vec<(usize, Node<'t>)> = self
            .assignments
            .iter()
            .filter_map(|&(node, scope)| {
                let target = field(node, "left").or_else(|| field(node, "argument"))?;
                if matches!(target.kind(), "member_expression" | "subscript_expression") {
                    return None;
                }
                let declared = self.resolve(scope, self.slice(target));
                Some((declared.map_or(scope, |(declared, _)| declared), target))
            })
            .collect();
        for (scope, target) in assigned {
            self.bind_pattern(scope, target);
        }
    }

    /// The functions that the script declares that <call>, in <scope>, can
    /// call, when it calls one of them.
    fn called(&self, call: Node<'t>, scope: usize) -> Option<Vec<usize>> {
        let function = field(call, "function").filter(|called| called.kind() == "identifier")?;
        let (_, bindings) = self.resolve(scope, self.slice(function))?;
        bindings
            .iter()
            .map(|binding| match binding {
                Binding::Function(function) => Some(function.id()),
                _ => None,
            })
            .collect()
    }

    /// The ids of the functions that do no more than make a value.
    fn pure(&self) -> HashSet<usize> {
        // What each function needs: that these others only make a value.
        let needs: HashMap<usize, Vec<usize>> = self
            .functions
            .iter()
            .filter_map(|function| {
                let mut needs = Vec::new();
                parts(*function)
                    .into_iter()
                    .all(|child| self.makes_only(child, function.id(), function.id(), &mut needs))
                    .then_some((function.id(), needs))
            })
            .collect();
        let mut pure: HashSet<usize> = needs.keys().copied().collect();
        loop {
            let before = pure.len();
            for (function, needs) in &needs {
                if !needs.iter().all(|needed| pure.contains(needed)) {
                    pure.remove(function);
                }
            }
            if pure.len() == before {
                return pure;
            }
        }
    }

    /// Whether <node>, code in <scope> that runs when <function> is called,
    /// only makes values, if the functions it adds to <needs> do.
    fn makes_only(
        &self,
        node: Node<'t>,
        scope: usize,
        function: usize,
        needs: &mut Vec<usize>,
    ) -> bool {
        match node.kind() {
            // A function that the code only makes does not run.
            "function_declaration" | "generator_function_declaration" | "method_definition" => true,
            _ if is_function(node) => true,
            "new_expression" | "await_expression" | "yield_expression" | "class"
            | "class_declaration" | "with_statement" | "for_in_statement" => false,
            "unary_expression"
                if field(node, "operator").is_some_and(|sign| sign.kind() == "delete") =>
            {
                false
            }
            "assignment_expression" | "augmented_assignment_expression" | "update_expression" => {
                let target = field(node, "left").or_else(|| field(node, "argument"));
                target.is_some_and(|target| {
                    target.kind() == "identifier" && self.declares(function, scope, target)
                }) && self.children_make_only(node, scope, function, needs)
            }
            "call_expression" => {
                let arguments = field(node, "arguments");
                let given = arguments.map(parts).unwrap_or_default();
                self.call_makes_only(node, &given, scope, needs)
                    && arguments
                        .is_none_or(|arguments| self.makes_only(arguments, scope, function, needs))
                    && field(node, "function")
                        .is_some_and(|called| self.makes_only(called, scope, function, needs))
            }
            _ => self.children_make_only(node, scope, function, needs),
        }
    }

    fn children_make_only(
        &self,
        node: Node<'t>,
        scope: usize,
        function: usize,
        needs: &mut Vec<usize>,
    ) -> bool {
        children(node)
            .into_iter()
            .all(|child| self.makes_only(child, scope, function, needs))
    }

    /// Whether <function> declares the name <target> of code in <scope>.
    fn declares(&self, function: usize, scope: usize, target: Node<'t>) -> bool {
        self.resolve(scope, self.slice(target))
            .is_some_and(|(declared, _)| declared == function)
    }

    fn call_makes_only(
        &self,
        call: Node<'t>,
        arguments: &[Node<'t>],
        scope: usize,
        needs: &mut Vec<usize>,
    ) -> bool {
        if let Some(called) = self.called(call, scope) {
            needs.extend(called);
            return true;
        }
        let Some(called) = field(call, "function") else {
            return false;
        };
        let react = |name: &str| match self.resolve(scope, name) {
            Some((_, bindings)) => bindings.iter().all(|b| matches!(b, Binding::React)),
            None => name == "React",
        };
        let of_browser = |name: &str| self.resolve(scope, name).is_none();
        match called.kind() {
            "identifier" => {
                let name = self.slice(called);
                let bound = self.resolve(scope, name).is_some();
                // `var h = React.createElement;`
                (bound && react(name)) || (!bound && FUNCTIONS.contains(&name))
            }
            "member_expression" => {
                let (Some(object), Some(property)) =
                    (field(called, "object"), field(called, "property"))
                else {
                    return false;
                };
                let object = (object.kind() == "identifier").then(|| self.slice(object));
                let property = self.slice(property);
                match object {
                    // A hook gives React what to run later.
                    Some(object) if react(object) => !property.starts_with("use"),
                    Some("Math") if of_browser("Math") => true,
                    _ => {
                        METHODS.contains(&property)
                            && arguments.iter().all(|argument| is_data(*argument))
                            && !arguments.iter().any(|argument| is_function(*argument))
                    }
                }
            }
            _ => false,
        }
    }

    /// What <assignment>, in <scope>, sets a property of, when that is a
    /// function or a literal that the script makes. A name that can be either
    /// is a literal.
    fn sets_own(&self, assignment: Node<'t>, scope: usize) -> Option<Own> {
        let (_, bindings) = field(assignment, "left")
            .filter(|target| target.kind() == "member_expression")
            .and_then(|target| field(target, "object"))
            .filter(|object| object.kind() == "identifier")
            .and_then(|object| self.resolve(scope, self.slice(object)))?;
        bindings
            .iter()
            .try_fold(Own::Function, |own, binding| match binding {
                Binding::Function(_) => Some(own),
                Binding::Literal => Some(Own::Literal),
                _ => None,
            })
    }
}
