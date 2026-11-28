#![allow(dead_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Auto,
    On,
    Off,
}

impl Setting {
    pub fn parse(s: &str) -> Self {
        match s {
            "on" => Self::On,
            "off" => Self::Off,
            _ => Self::Auto,
        }
    }
}

/// `force_off` wins over `force_on`. Both flags together leave the mode off.
pub fn active(setting: Setting, term: Option<&str>, force_on: bool, force_off: bool) -> bool {
    if force_off {
        return false;
    }
    if force_on {
        return true;
    }
    match setting {
        Setting::On => true,
        Setting::Off => false,
        Setting::Auto => term == Some("vt100"),
    }
}

#[cfg(test)]
mod tests {
    use super::{active, Setting};

    #[test]
    fn auto_follows_term_vt100_only() {
        assert!(active(Setting::Auto, Some("vt100"), false, false));
        assert!(!active(Setting::Auto, Some("vt100-am"), false, false));
        assert!(!active(Setting::Auto, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Auto, None, false, false));
    }

    #[test]
    fn config_and_flags_override_term() {
        assert!(active(Setting::On, Some("xterm-256color"), false, false));
        assert!(!active(Setting::Off, Some("vt100"), false, false));
        assert!(active(Setting::Off, Some("xterm-256color"), true, false));
        assert!(!active(Setting::On, Some("vt100"), false, true));
        assert!(!active(Setting::Auto, Some("vt100"), true, true));
    }

    #[test]
    fn parse_accepts_on_off_and_treats_the_rest_as_auto() {
        assert_eq!(Setting::parse("on"), Setting::On);
        assert_eq!(Setting::parse("off"), Setting::Off);
        assert_eq!(Setting::parse("auto"), Setting::Auto);
        assert_eq!(Setting::parse("yes"), Setting::Auto);
    }
}
