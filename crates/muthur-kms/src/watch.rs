//! A second process that stays behind while the renderer runs.
//!
//! A program that draws straight to the screen leaves the console unusable
//! when it is killed: the console stays in graphics mode and shows nothing,
//! and the keyboard stays as the program set it. Nothing inside the program
//! can prevent that, so the renderer runs in a child process and the process
//! the user started only waits. When the child ends, however it ends, the
//! one that waited puts the console right.

use std::io;

/// How the child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// It ended by itself, with this exit code.
    Code(u8),
    /// A signal ended it: a crash, or a kill.
    Signal(i32),
}

/// A child process that does the work.
#[derive(Debug, Clone, Copy)]
pub struct Child(libc::pid_t);

impl Child {
    /// Runs `work` in a new process and returns at once, in the process that
    /// called. In the new process this does not return: the process ends with
    /// the exit code `work` gave.
    ///
    /// Call it before any thread is started. A new process has only the
    /// thread that made it, so whatever another thread held stays held there
    /// for ever.
    pub fn start(work: impl FnOnce() -> u8) -> io::Result<Child> {
        // SAFETY: fork has no arguments. The child goes on in this function
        // and never returns from it; see above for threads.
        match unsafe { libc::fork() } {
            -1 => Err(io::Error::last_os_error()),
            0 => {
                let code = work();
                std::process::exit(i32::from(code));
            }
            child => Ok(Child(child)),
        }
    }

    /// Passes a signal on to the child, so that stopping the program the
    /// user started stops the work.
    pub fn signal(self, signal: i32) {
        // SAFETY: kill takes its arguments by value. A child that has
        // already ended is still ours until `wait` returns, so the number
        // cannot have gone to another process.
        unsafe {
            libc::kill(self.0, signal);
        }
    }

    /// Waits until the child has ended.
    pub fn wait(self) -> io::Result<End> {
        loop {
            let mut status: libc::c_int = 0;
            // SAFETY: waitpid writes one int through the pointer, which
            // points to an int that lives until the call returns.
            if unsafe { libc::waitpid(self.0, &mut status, 0) } == -1 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if libc::WIFEXITED(status) {
                return Ok(End::Code(libc::WEXITSTATUS(status) as u8));
            }
            if libc::WIFSIGNALED(status) {
                return Ok(End::Signal(libc::WTERMSIG(status)));
            }
        }
    }
}

impl End {
    /// The exit code for the program the user started: the child's own, or
    /// 128 plus the signal, as shells count it.
    pub fn code(self) -> u8 {
        match self {
            End::Code(code) => code,
            End::Signal(signal) => 128u8.saturating_add(signal.clamp(0, 127) as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The test program has more than one thread, so the children here only
    // make calls that are safe in that state: they end at once.

    #[test]
    fn the_exit_code_of_the_child_comes_back() {
        // SAFETY: _exit ends the process without touching shared state.
        let child = Child::start(|| unsafe { libc::_exit(7) }).expect("a child process");
        let end = child.wait().expect("the child can be waited for");
        assert_eq!(end, End::Code(7));
        assert_eq!(end.code(), 7);
    }

    #[test]
    fn a_killed_child_is_reported_as_killed() {
        let child = Child::start(|| {
            // SAFETY: raise takes its argument by value; pause has none.
            unsafe {
                libc::raise(libc::SIGKILL);
                libc::pause();
            }
            0
        })
        .expect("a child process");
        let end = child.wait().expect("the child can be waited for");
        assert_eq!(end, End::Signal(libc::SIGKILL));
        assert_eq!(end.code(), 137);
    }

    #[test]
    fn a_signal_is_passed_on_to_the_child() {
        // Without the signal the child ends by itself, and the test fails
        // instead of waiting for ever.
        // SAFETY: sleep and _exit take their arguments by value.
        let child = Child::start(|| unsafe {
            libc::sleep(20);
            libc::_exit(0)
        })
        .expect("a child process");
        child.signal(libc::SIGTERM);
        let end = child.wait().expect("the child can be waited for");
        assert_eq!(end, End::Signal(libc::SIGTERM));
    }
}
