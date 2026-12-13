[Documentation](README.md)

# System calls for user programs

These are VenusOS's own calls; C programs use [Linux's](c-programs.md). A program calls the kernel with `int 0x80`: the number in `rax`, arguments in `rbx`, `rcx`, `rdx`,
`rsi`. The result comes back in `rax`; a negative value is an error. The Rust wrappers are in
`examples/rust-no-std/src/syscall/`, and `notes.rs` uses most of them.

| Nr | Call | Arguments | Returns |
|----|------|-----------|---------|
| 1 | write | text, length | bytes written |
| 2 | write line | text, length | bytes written |
| 3 | clear screen | | |
| 4 | read line | buffer, length | bytes read; waits for Enter |
| 10 | write file | path, length, data, length | bytes written |
| 11 | read file | path, length, buffer, length | file length |
| 12 | delete file | path, length | |
| 13 | list folder | path, length, buffer, length | bytes; one name per line, folders end with `/` |
| 20 | exit | exit code | does not return |
| 21 | process id | | the id |
| 22 | start a program | name or path, length, arguments, length | its process id; it runs alongside |
| 23 | wait | process id | its exit code (0-255), once it has ended |

File paths are the same as in the shell, so a program can read from `/media/cdrom/...`; CDs and
`/proc` are read-only (error -30).

A program started with 22 is found like in the shell (`fib`, `c_hello` or a path) and gets the
default `PATH`; `launch.rs` starts three programs one after the other and waits for each.
