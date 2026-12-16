use std::path::PathBuf;

fn main() {
    let cli_paths = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let state = ebla::state::load_state();
    ebla::app::run(cli_paths, state);
}
