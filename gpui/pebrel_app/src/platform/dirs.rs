//! 用户目录解析（005 §5 L1）。
//!
//! Ceteris 的应用路径适配器。共享设置 crate 负责路径优先级，
//! 这里缓存应用侧解析结果，所有配置、历史、会话和字体继续使用同一目录。
//!
//! ## 各平台落点
//!
//! | 平台 | 目录 |
//! | :-- | :-- |
//! | Windows | `%APPDATA%\CeterisNext` |
//! | macOS | `~/Library/Application Support/CeterisNext` |
//! | Linux | `$XDG_CONFIG_HOME/ceterisnext`，未设则 `~/.config/ceterisnext` |
//!
//! `CETERIS_CONFIG_DIR` 覆盖数据目录（便携与测试）。没有旧名兼容入口。
//! 不迁移 Pebrel、Nebula 或 Electron Ceteris 的数据。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 覆盖数据目录。便携模式与自动化测试用——`ui_probe` 之类的工具跑起来
/// 会写设置文件，指到临时目录就不会污染真实配置。
#[cfg(test)]
fn has_override() -> bool {
    ["CETERIS_CONFIG_DIR"]
        .into_iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// 用户主目录。Windows `USERPROFILE`，Unix `HOME`。
///
/// 存在的理由是仓库里有 6 处只读 `USERPROFILE` 而没有 `HOME` 回落
/// （`ai_hook.rs` 找 `.claude` / `.codex` / `.pi` 的四处最典型），那些路径
/// 在 Linux/macOS 上恒为 `None`，对应功能静默消失。
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let raw = std::env::var_os("USERPROFILE");
    #[cfg(unix)]
    let raw = std::env::var_os("HOME");

    raw.map(PathBuf::from).filter(|path| !path.as_os_str().is_empty())
}

/// SSH discovery and probes share an owned test home without changing host HOME.
pub(crate) fn ssh_config_home() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path) = std::env::var_os("CETERIS_TEST_SSH_HOME") {
        let path = PathBuf::from(path);
        assert!(path.is_absolute() && path.is_dir(), "owned SSH test home must exist");
        return Some(path);
    }
    home_dir()
}

/// Pebrel 的配置与数据目录，必要时创建。
///
/// 结果缓存在 `OnceLock`：改造前 26 个调用点每次都要读环境变量 +
/// `create_dir_all` 一次。缓存同时保证进程内路径恒定——半途改环境变量
/// 不会让一部分文件写到旧目录、另一部分写到新目录。
pub fn data_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = resolve_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
}

fn resolve_data_dir() -> PathBuf {
    // `pebrel_settings.txt`, runtime discovery, sessions, history, and imported
    // fonts must share one directory. The zero-dependency settings crate owns
    // the environment/OS resolution so consumers outside `pebrel_app` cannot
    // accidentally revive the old Linux/macOS paths.
    pebrel_settings::settings_dir()
}

/// 数据目录下的一项（文件或目录）。不从 Pebrel 或 Nebula 的目录复制任何东西。
pub(crate) fn data_entry(name: &str) -> PathBuf {
    data_dir().join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_dir_rejects_empty_env() {
        // 空字符串环境变量在实践中出现过（某些登录管理器），当作未设置。
        // 这里只验证过滤器本身——直接改进程环境会污染其他并发测试。
        let empty = PathBuf::from("");
        assert!(Some(empty).filter(|p: &PathBuf| !p.as_os_str().is_empty()).is_none());
    }

    #[test]
    fn data_dir_is_absolute_and_named() {
        let dir = pebrel_settings::default_settings_dir();
        assert!(dir.is_absolute(), "数据目录必须是绝对路径：{dir:?}");
        {
            let leaf = dir.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            assert!(
                leaf.eq_ignore_ascii_case(pebrel_settings::channel::CHANNEL.data_dir_name()),
                "默认数据目录应以 CeterisNext 结尾，实际 {leaf:?}"
            );
        }
    }

    /// The Electron build owns `%APPDATA%\Ceteris`; this build must not share it.
    #[cfg(windows)]
    #[test]
    fn windows_path_uses_ceteris_next_layout() {
        if has_override() {
            return;
        }
        let Some(appdata) = std::env::var_os("APPDATA") else { return };
        assert_eq!(
            pebrel_settings::default_settings_dir(),
            PathBuf::from(appdata).join(pebrel_settings::channel::CHANNEL.data_dir_name())
        );
    }

    /// Linux 侧遵守 XDG：相对路径的 `XDG_CONFIG_HOME` 按规范视为未设置。
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn linux_path_follows_xdg() {
        if has_override() {
            return;
        }
        let dir = pebrel_settings::default_settings_dir();
        assert_eq!(dir.file_name().and_then(|name| name.to_str()), Some("ceterisnext"));
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
            if xdg.is_absolute() {
                assert_eq!(dir, xdg.join("ceterisnext"));
                return;
            }
        }
        if let Some(home) = home_dir() {
            assert_eq!(dir, home.join(".config").join("ceterisnext"));
        }
    }

    /// macOS 有自己的规矩：Application Support，不是 `~/.config`。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_path_uses_application_support() {
        if has_override() {
            return;
        }
        let Some(home) = home_dir() else { return };
        assert_eq!(
            pebrel_settings::default_settings_dir(),
            home.join("Library").join("Application Support").join("CeterisNext")
        );
    }
}
