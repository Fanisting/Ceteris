//! Release channel of this build. The table lives in
//! `pebrel_settings::channel` so the data directory resolver can use it.

pub(crate) use pebrel_settings::channel::Channel;

/// The channel this binary was built for (`CETERIS_CHANNEL` at build time).
pub(crate) fn current() -> Channel {
    pebrel_settings::channel::CHANNEL
}
