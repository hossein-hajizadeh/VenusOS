[Documentation](README.md)

# The shell

![The shell: compiling a C program with TCC, pipes, JavaScript and WebAssembly](shell.png)

It has history, tab completion and line editing: Left/Right, Home/End or Ctrl+A/E, Ctrl+W deletes
a word, Ctrl+K to the end, Ctrl+U or Esc the whole line, Ctrl+L clears the screen. `system help`
lists the commands. How a program is found by its name: [Adding a user program](building.md#adding-a-user-program-without-rebuilding-the-kernel).

## Files and installing programs

```
fs format                                # once, on a new disk
fs mkdir docs
cd /media/cdrom                          # the prompt shows the current folder
fs copy readme.txt /docs/                # CD -> disk; a path ending in / is a folder
cd /docs
fs rename readme.txt notes.txt           # stays in /docs
fs copy /media/cdrom/apps/*.elf /tmp     # wildcards: the shell expands them
fs delete /tmp/*.elf
fs cat /proc/mounts                      # what is mounted where
app install /media/cdrom1/apps/primes.elf  # copies to /apps/primes.elf on the disk
app install fib                          # by name, if it is on a CD
primes                                   # the copy on the disk is used first
app remove primes
```

The usual short names work too: `ls`, `cp`, `mv`, `rm`, `mkdir` and `rmdir` are `fs ls`,
`fs copy`, `fs move`, `fs delete`, `fs mkdir` and `fs rmdir`, so
`ls /media/cdrom1/apps | grep c_` works as on Unix. `cat` is a program on the boot CD
(`userland/utilities/cat`), because it also reads its input: `echo hi | cat`, or
`cat > notes.txt` to type a file, ending with Ctrl+D.

`history` lists the commands typed so far, numbered; `!n` runs number n again, `!!` the last
one and `!text` the last one that starts with `text`; `history -c` forgets them.

## Redirection and pipes

```
echo hello > /tmp/a.txt                   # output to a file (emptied first); >> adds at the end
wc < /tmp/a.txt                           # input from a file
fs ls /apps | grep elf | wc -l            # one command's output is the next one's input
fs ls /media/cdrom1/apps | sort -r | more # a screen at a time: space, Enter, q
echo "a | b > c"                          # in quotes, | < > and spaces are plain text
```

The programs of a line start together, joined by kernel pipes (`kernel/src/ipc/pipe.rs`): each
program's fd 1 is the next one's fd 0, a 64 KiB buffer in between. The programs do not know; they
read and write fd 0 and 1 as always, and a program they start (`posix_spawn`) gets the same.
When `head` has its lines and ends, the program writing to it ends too, as with Linux's SIGPIPE.
The shell's own commands (`fs`, `echo`, ...) and scripts run inside the shell: their output is
caught (`kernel/src/services/console/capture.rs`) and goes to the file or the next program, so they can
come first in a line but not after a `|`. `cat`, `grep`, `wc`, `sort`, `head` and `more` are
small Rust programs in `userland/utilities/`.

## Programs in the background

```
js -e "while (1);" &         # & at the end: the shell does not wait; it shows the program's id
top                          # the running programs, their CPU time and memory; q stops
kill 2                       # end program 2
```

A program in the background gets no input (its fd 0 is `/dev/null`), so the keyboard stays the
shell's; its output still goes to the screen unless the line sends it somewhere else. Commands of
the shell itself and scripts cannot run in the background. At most eight tasks exist at once, the
shell among them.

`top` reads `/proc/stat` and `/proc/<pid>/stat`, which have Linux's format. The kernel reads the
processor's cycle counter at every task switch, so short turns count too
(`kernel/src/scheduler/accounting.rs`).

## Variables and scripts

```
set                          # every variable: HOME, PATH, PWD (the current folder) ...
set GREETING=hello there     # also: export; set GREETING= or unset GREETING removes it
echo $GREETING from $PWD     # $NAME and ${NAME} are put in before the command runs; \$ is a $
greet Venus                  # runs the script /media/cdrom/apps/greet.sh
```

Every program gets the variables as its environment (`getenv("PATH")` in C). A file found by name
that is not an ELF program is a script: one command per line, `#` for comments, `$1` to `$9` for
its arguments, `$0` for its name and `$*` for all of them. When the shell starts it runs
`/etc/profile` from the disk, or else the one on the CD (`examples/cd-files/etc/profile`). There
is no `if`, `goto` or loop; for anything more than a list of commands, write the script in
JavaScript (see [JavaScript](runtimes.md#javascript)).

## The text editor

![kibi editing a JavaScript file](editor.png)

`kibi` is [kibi](https://github.com/ilai-deutel/kibi), a small editor in Rust in the style of
nano, run unchanged: `kibi notes.txt`, then Ctrl+S saves, Ctrl+Q quits, Ctrl+F finds and Ctrl+G
goes to a line. It colours Rust, C, JavaScript and shell scripts with the `.ini` files in
`userland/utilities/kibi/syntax.d`. It needed what any full-screen terminal program needs: raw
keys, the escape sequences for the cursor and colours, the window size (`TIOCGWINSZ`), `poll`
and `fsync`.
