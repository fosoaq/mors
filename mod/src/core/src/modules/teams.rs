//! Teams: players of your own team are never targeted (Kill Aura, Trigger Bot, Aim Assist and the
//! like): scoreboard team, name colour.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "teams";

pub fn info() -> Info {
    Info::new(ID, "Teams", Category::Combat, "Leaves players of your own team alone.")
        .setting(Setting::bool("scoreboard", "Scoreboard team", true))
        .setting(Setting::bool("color", "Team color", true).help("Another team of the same colour counts too."))
}

/// Whether two players' teams (name and colour, if any) make them allies.
pub fn allied(
    own: Option<(&str, Option<&str>)>,
    other: Option<(&str, Option<&str>)>,
    scoreboard: bool,
    color: bool,
) -> bool {
    let (Some((a, ac)), Some((b, bc))) = (own, other) else { return false };
    (scoreboard && a == b) || (color && ac.is_some() && ac == bc && ac != Some("reset") && ac != Some("white"))
}

#[cfg(test)]
mod tests {
    use super::allied;

    #[test]
    fn same_team_or_colour() {
        assert!(allied(Some(("red", None)), Some(("red", None)), true, false));
        assert!(!allied(Some(("red", None)), Some(("red", None)), false, false));
        assert!(allied(Some(("a", Some("red"))), Some(("b", Some("red"))), false, true));
        assert!(!allied(Some(("a", Some("white"))), Some(("b", Some("white"))), false, true));
        assert!(!allied(None, Some(("b", Some("red"))), true, true));
    }
}
