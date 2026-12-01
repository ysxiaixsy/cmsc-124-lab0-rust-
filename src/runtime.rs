use crate::gas::Gas;

// what a running program can ask the interpreter about, beyond its own values. one is made
// for each program run, and each REPL line is a program, so nothing here outlives a line.
// natives receive it, which is how a native can do more than turn arguments into a value
pub struct Runtime {
    // the line of the call being run, so a native's message can name where it was called from
    pub line: usize,
    // the program's one tank of steps
    pub gas: Gas,
}

impl Runtime {
    pub fn new() -> Self {
        Self {
            line: 0,
            gas: Gas::new(),
        }
    }
}
