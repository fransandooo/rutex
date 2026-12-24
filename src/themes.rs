//! Color themes shipped with rutex, in the same `colors.toml` format Omarchy
//! uses. "rutex" (light and dark) is the default where there is no Omarchy.

pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub colors: &'static str,
}

pub const LIGHT: &str = "rutex-light";
pub const DARK: &str = "rutex-dark";

pub const ALL: &[Theme] = &[
    Theme {
        id: LIGHT,
        name: "rutex Light",
        colors: "mode=light\naccent=#1f7a6e\nbackground=#ffffff\ndark_background=#f5f5f6\ndarker_background=#e6e6e9\nlighter_background=#ffffff\nforeground=#1f2023\nmuted=#8a8b91\nselection=#cfe6e2\nred=#c93449\norange=#b25a08\nyellow=#94690a\ngreen=#2d7d3e\ncyan=#0c7489\nblue=#2160c4\nmagenta=#8a3ea6",
    },
    Theme {
        id: DARK,
        name: "rutex Dark",
        colors: "mode=dark\naccent=#58b8a9\nbackground=#1e1f22\ndark_background=#191a1c\ndarker_background=#121315\nlighter_background=#2a2b2f\nforeground=#e4e4e7\nmuted=#7f8087\nselection=#2c4845\nred=#f0717a\norange=#e9a26a\nyellow=#e6c37d\ngreen=#9ccf8a\ncyan=#6cc7d1\nblue=#7fb3f5\nmagenta=#cfa0ee",
    },
    Theme {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        colors: "mode=light\naccent=#8839ef\nbackground=#eff1f5\ndark_background=#e6e9ef\ndarker_background=#dce0e8\nlighter_background=#f7f8fa\nforeground=#4c4f69\nmuted=#8c8fa1\nselection=#ccd0da\nred=#d20f39\norange=#fe640b\nyellow=#b97400\ngreen=#40a02b\ncyan=#179299\nblue=#1e66f5\nmagenta=#8839ef",
    },
    Theme {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        colors: "mode=dark\naccent=#cba6f7\nbackground=#1e1e2e\ndark_background=#181825\ndarker_background=#11111b\nlighter_background=#2a2a3c\nforeground=#cdd6f4\nmuted=#7f849c\nselection=#45475a\nred=#f38ba8\norange=#fab387\nyellow=#f9e2af\ngreen=#a6e3a1\ncyan=#94e2d5\nblue=#89b4fa\nmagenta=#cba6f7",
    },
    Theme {
        id: "rose-pine-dawn",
        name: "Rosé Pine Dawn",
        colors: "mode=light\naccent=#b4637a\nbackground=#faf4ed\ndark_background=#f2e9e1\ndarker_background=#e7dcd2\nlighter_background=#fffaf3\nforeground=#575279\nmuted=#9893a5\nselection=#dfdad9\nred=#b4637a\norange=#d7827e\nyellow=#c07f1d\ngreen=#286983\ncyan=#56949f\nblue=#286983\nmagenta=#907aa9",
    },
    Theme {
        id: "rose-pine",
        name: "Rosé Pine",
        colors: "mode=dark\naccent=#ebbcba\nbackground=#191724\ndark_background=#14121e\ndarker_background=#0e0c16\nlighter_background=#26233a\nforeground=#e0def4\nmuted=#6e6a86\nselection=#403d52\nred=#eb6f92\norange=#ebbcba\nyellow=#f6c177\ngreen=#9ccfd8\ncyan=#9ccfd8\nblue=#5fa8c4\nmagenta=#c4a7e7",
    },
    Theme {
        id: "nord",
        name: "Nord",
        colors: "mode=dark\naccent=#88c0d0\nbackground=#2e3440\ndark_background=#292e39\ndarker_background=#222730\nlighter_background=#3b4252\nforeground=#e5e9f0\nmuted=#7b88a1\nselection=#434c5e\nred=#bf616a\norange=#d08770\nyellow=#ebcb8b\ngreen=#a3be8c\ncyan=#8fbcbb\nblue=#81a1c1\nmagenta=#b48ead",
    },
    Theme {
        id: "tokyo-night",
        name: "Tokyo Night",
        colors: "mode=dark\naccent=#7aa2f7\nbackground=#1a1b26\ndark_background=#16161e\ndarker_background=#101014\nlighter_background=#24283b\nforeground=#c0caf5\nmuted=#6b7394\nselection=#33467c\nred=#f7768e\norange=#ff9e64\nyellow=#e0af68\ngreen=#9ece6a\ncyan=#7dcfff\nblue=#7aa2f7\nmagenta=#bb9af7",
    },
    Theme {
        id: "gruvbox",
        name: "Gruvbox",
        colors: "mode=dark\naccent=#d79921\nbackground=#282828\ndark_background=#232323\ndarker_background=#1b1b1b\nlighter_background=#3a3735\nforeground=#ebdbb2\nmuted=#928374\nselection=#504945\nred=#fb4934\norange=#fe8019\nyellow=#fabd2f\ngreen=#b8bb26\ncyan=#8ec07c\nblue=#83a598\nmagenta=#d3869b",
    },
    Theme {
        id: "solarized-light",
        name: "Solarized Light",
        colors: "mode=light\naccent=#268bd2\nbackground=#fdf6e3\ndark_background=#f4edda\ndarker_background=#e6dfcb\nlighter_background=#fffaf0\nforeground=#4a5f66\nmuted=#93a1a1\nselection=#dfe3d5\nred=#dc322f\norange=#cb4b16\nyellow=#a57c00\ngreen=#718500\ncyan=#2aa198\nblue=#268bd2\nmagenta=#d33682",
    },
];

pub fn find(id: &str) -> Option<&'static Theme> {
    ALL.iter().find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_parse_and_are_readable() {
        for t in ALL {
            let p = crate::theme::parse_palette(t.colors).unwrap_or_else(|| panic!("{} does not parse", t.id));
            let ratio = crate::theme::contrast(&p.fg, &p.bg);
            assert!(ratio >= 4.5, "{}: text contrast {ratio:.1}", t.id);
            let muted = crate::theme::contrast(&p.muted, &p.bg);
            assert!(muted >= 2.4, "{}: muted contrast {muted:.1}", t.id);
        }
    }
}
