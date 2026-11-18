mod args;
mod config;
mod scion;

unsafe extern "C" { fn geteuid() -> u32; }
fn is_root() -> bool { unsafe { geteuid() == 0 } }



fn main() {
    let cli_config = match args::parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error parsing command line args: {}", e);
            std::process::exit(1);
        }
    };
    if !is_root() {
        eprintln!("Error: graft not running with root privileges.");
        std::process::exit(1);
    }
    let config = match config::load(cli_config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error parsing config file: {}", e);
            std::process::exit(1);
        }
    };

}
