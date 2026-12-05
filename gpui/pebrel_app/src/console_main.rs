//! Windows 包中的 ceteris.com（各渠道名见 `pebrel_settings::channel::Channel::cli_name`）：
//! 保留管道、等待和退出码，不把 GUI 子系统当控制台。
mod native_result_model;
mod native_view_cli;

use clap::Parser as _;

#[derive(clap::Parser)]
#[command(bin_name = "pebrel view")]
struct View {
    #[command(flatten)]
    options: native_view_cli::Options,
}

fn main() {
    let mut arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.first().is_some_and(|argument| argument == "view") {
        arguments[0] = "pebrel view".into();
        std::process::exit(native_view_cli::run(View::parse_from(arguments).options));
    }
    // The app exe beside this launcher has the channel's name
    // (`ceteris.exe`, `ceteris-beta.exe` or `ceteris-dev.exe`; packaging
    // renames both), so each channel's launcher starts its own app.
    let name = pebrel_settings::channel::CHANNEL.exe_name();
    let name = if cfg!(windows) { name } else { name.trim_end_matches(".exe") };
    let result = std::env::current_exe().and_then(|path| {
        let executable = path.with_file_name(name);
        std::process::Command::new(&executable).args(arguments).status().map_err(|error| {
            std::io::Error::new(
                error.kind(),
                format!(
                    "start {}: {error}; reinstall, or check that the app exe sits next to this                      launcher",
                    executable.display()
                ),
            )
        })
    });
    match result {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("ceteris: {error}");
            std::process::exit(1);
        },
    }
}
