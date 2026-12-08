//! The text editor: kibi (https://github.com/ilai-deutel/kibi, MIT or Apache-2.0), a Rust
//! version of antirez's kilo in less than 1024 lines. This starts it the way its own `main`
//! does; VenusOS gives it the raw keyboard and cursor movement it needs.
//!
//! ```text
//! kibi notes.txt      Ctrl+S save, Ctrl+Q quit, Ctrl+F find, Ctrl+G go to a line
//! ```
//!
//! Its syntax colours come from `.ini` files in `share/kibi/syntax.d` on the boot CD
//! (`cd_files/share/kibi/syntax.d`), which it finds through `XDG_DATA_DIRS`, as on Linux.
use std::env;

use kibi::{run, stdin, Error};

/// Where shared data such as kibi's syntax files is: on the boot CD.
const DATA_DIRS: &str = "/media/cdrom/share:/usr/share";

fn main() -> Result<(), Error> {
    if env::var_os("XDG_DATA_DIRS").is_none() {
        env::set_var("XDG_DATA_DIRS", DATA_DIRS);
    }
    let mut args = env::args().skip(1);
    match (args.next(), args.next()) {
        (Some(option), _) if option.starts_with('-') => Err(Error::BadOption(option)),
        (path, None) => run(path.as_deref(), &mut stdin()?),
        _ => Err(Error::TooManyArguments(env::args().collect())),
    }
}
