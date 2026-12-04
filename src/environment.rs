use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::error::RuntimeError;
use crate::tokens::Token;
use crate::value::{Stash, Value};

// the bindings a running program can see: one scope's map, plus the scope that textually
// encloses it. the outermost scope is global, and the same one outlives each REPL line, which
// is how a session keeps its variables. lookup follows these links, never the order of calls,
// so scope stays static.
//
// an Environment is a handle: cloning it gives a second handle to the same scope, not a copy.
// a function keeps a handle to the scope it was declared in, so that scope has to be able to
// outlive the block that created it. that is why scopes are reference-counted instead of
// being pushed and popped
#[derive(Clone)]
pub struct Environment(Rc<RefCell<Scope>>);

struct Scope {
    values: HashMap<String, Value>,
    // the names in this scope that were declared with `locked`. a set beside the map, not a
    // flag on every value: locking belongs to the binding, and most bindings never have it
    locked: HashSet<String>,
    enclosing: Option<Environment>,
}

impl Default for Environment {
    fn default() -> Self {
        Self::new()
    }
}

impl Environment {
    // the global scope: it has nothing around it
    pub fn new() -> Self {
        Self::with_enclosing(None)
    }

    // entering a block or a call: a fresh innermost scope around which this one sits. when the
    // last handle to it goes, its bindings go with it
    pub fn child(&self) -> Self {
        Self::with_enclosing(Some(self.clone()))
    }

    fn with_enclosing(enclosing: Option<Environment>) -> Self {
        Self(Rc::new(RefCell::new(Scope {
            values: HashMap::new(),
            locked: HashSet::new(),
            enclosing,
        })))
    }

    // natives and parameters: always binds in the innermost scope and never fails. both go
    // into a scope that was just made, so there is nothing there yet to collide with
    pub fn define(&self, name: &str, value: Value) {
        self.0.borrow_mut().values.insert(name.to_string(), value);
    }

    // hold, motion, and locked: binds in the innermost scope without looking outward, so a
    // block's declaration shadows an outer name instead of touching it. inserting over an
    // existing name is what makes redeclaration in one scope legal. the one name it refuses
    // to replace is a locked one: if a second declaration could take its place, locking it
    // would have promised nothing. an enclosing scope's lock doesn't count, because a new
    // binding in here is a different binding
    pub fn declare(
        &self,
        name: &Token,
        value: Value,
        locked: bool,
        journal: &mut Journal,
    ) -> Result<(), RuntimeError> {
        let mut scope = self.0.borrow_mut();
        if scope.locked.contains(&name.lexeme) {
            let message = format!("Can't redeclare locked '{}'.", name.lexeme);
            return Err(RuntimeError::new(name, message));
        }
        let previous = scope.values.insert(name.lexeme.clone(), value);
        if locked {
            scope.locked.insert(name.lexeme.clone());
        }
        journal.record(|| Undo::Binding {
            scope: self.clone(),
            name: name.lexeme.clone(),
            value: previous,
            locked,
        });
        Ok(())
    }

    // innermost scope first, then outward; the first match wins and hides any outer one
    pub fn get(&self, name: &Token) -> Result<Value, RuntimeError> {
        let environment = self.resolve(name)?;
        let scope = environment.0.borrow();
        scope
            .values
            .get(&name.lexeme)
            .cloned()
            .ok_or_else(|| undefined_variable(name))
    }

    // assignment searches the same way, and only updates. it must never fall back to creating a
    // binding, or every misspelled name in a program would quietly become a new variable. the
    // binding it finds is the one the name means here, so if that one is locked the assignment
    // is refused, rather than carrying on outward to some other binding of the same name
    pub fn assign(
        &self,
        name: &Token,
        value: Value,
        journal: &mut Journal,
    ) -> Result<(), RuntimeError> {
        let environment = self.resolve(name)?;
        let mut scope = environment.0.borrow_mut();
        if scope.locked.contains(&name.lexeme) {
            let message = format!("Can't assign to locked '{}'.", name.lexeme);
            return Err(RuntimeError::new(name, message));
        }
        let Some(slot) = scope.values.get_mut(&name.lexeme) else {
            return Err(undefined_variable(name));
        };
        let previous = std::mem::replace(slot, value);
        drop(scope);
        journal.record(|| Undo::Binding {
            scope: environment,
            name: name.lexeme.clone(),
            value: Some(previous),
            locked: false,
        });
        Ok(())
    }

    // the innermost scope that binds this name. get and assign both start here, so they agree
    // on which binding a name means. a locked name is always bound in its own scope too, so
    // the lock is found in the scope this returns
    fn resolve(&self, name: &Token) -> Result<Environment, RuntimeError> {
        let mut environment = self.clone();
        loop {
            if environment.0.borrow().values.contains_key(&name.lexeme) {
                return Ok(environment);
            }
            let enclosing = environment.0.borrow().enclosing.clone();
            match enclosing {
                Some(outer) => environment = outer,
                None => return Err(undefined_variable(name)),
            }
        }
    }
}

// reading and assigning fail the same way, so their diagnostics cannot drift apart
fn undefined_variable(name: &Token) -> RuntimeError {
    RuntimeError::new(name, format!("Undefined variable '{}'.", name.lexeme))
}

// what a deal needs to put back if it fails: every change made while it runs, oldest first,
// each with what it replaced. a failed deal undoes its changes newest first, so a binding or
// slot changed twice ends at the value it had before the deal. this costs nothing outside a
// deal and, inside one, only as much as the deal actually changes, however much it could reach.
//
// deals nest. a deal that succeeds keeps its changes in the journal while an outer deal is
// still running, so that an outer failure can undo them too; once the outermost deal ends,
// either way, the journal is empty again
#[derive(Default)]
pub struct Journal {
    changes: Vec<Undo>,
    // how many deals are running. nothing is recorded at 0
    depth: usize,
}

// one change and what it replaced. the scope or stash is held by handle, so the old value goes
// back into the same one that closures and other names still point at
pub enum Undo {
    // a binding was declared or assigned. `value` is what the name held before, or None if the
    // name was new to that scope. `locked` says the change locked it: a name declared again with
    // `locked` can only have been unlocked before, since a locked name can't be declared again
    Binding {
        scope: Environment,
        name: String,
        value: Option<Value>,
        locked: bool,
    },
    // a value was stacked onto the end of a stash
    Stacked {
        stash: Rc<Stash>,
    },
    // a slot in a stash was put over
    Put {
        stash: Rc<Stash>,
        index: usize,
        value: Value,
    },
}

// where a deal's changes begin in the journal, handed back to it when the deal ends
pub struct Mark(usize);

impl Journal {
    pub fn begin(&mut self) -> Mark {
        self.depth += 1;
        Mark(self.changes.len())
    }

    // the deal succeeded. its changes stay for an outer deal, if there is one
    pub fn keep(&mut self, _mark: Mark) {
        self.depth -= 1;
        if self.depth == 0 {
            self.changes.clear();
        }
    }

    // the deal failed: undo everything it changed, newest first
    pub fn undo(&mut self, Mark(start): Mark) {
        self.depth -= 1;
        for change in self.changes.drain(start..).rev() {
            match change {
                Undo::Binding {
                    scope,
                    name,
                    value,
                    locked,
                } => {
                    let mut inner = scope.0.borrow_mut();
                    if locked {
                        inner.locked.remove(&name);
                    }
                    match value {
                        Some(value) => inner.values.insert(name, value),
                        None => inner.values.remove(&name),
                    };
                }
                Undo::Stacked { stash } => {
                    stash.items.borrow_mut().pop();
                }
                Undo::Put {
                    stash,
                    index,
                    value,
                } => stash.items.borrow_mut()[index] = value,
            }
        }
    }

    // the change is only built while a deal is running
    pub fn record(&mut self, change: impl FnOnce() -> Undo) {
        if self.depth > 0 {
            self.changes.push(change());
        }
    }
}
