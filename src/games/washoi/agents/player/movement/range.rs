//! The range a duelist keeps by the weapon out. This departs from
//! TypeScript `BotFight`, whose strafe is purely lateral, so that its bot
//! closes at about 0 u/s while firing. In the user's Duel demo the human,
//! firing, backed off a close riot gun or rocket fight (riot gun under 300
//! units at 226 u/s, rockets at 300 to 600 at 60), kept the grenade launcher
//! and electrobolt long (firing distance p50 877 and 925 against Rust's 612
//! and 683), and closed in with the voltaic (p50 304 against 468).

use crate::games::washoi::perception::sight::Sight;

/// How far behind the bot floor must be for it to back off.
const BACK_LOOKAHEAD: f64 = 64.0;
const ORIGIN_HEIGHT: f64 = 24.0;
const FLOOR_DEPTH: f64 = 40.0;

/// The pull toward the enemy, positive, or away, negative, to add to the
/// fight's walk and strafe, both of length 1, for the weapon out at this
/// horizontal distance.
pub(in crate::games::washoi) fn push(weapon: &str, distance: f64) -> f64 {
    match weapon {
        "riotgun" if distance < 300.0 => -0.8,
        "rlauncher" if distance < 300.0 => -0.8,
        "rlauncher" if distance < 600.0 => -0.3,
        "glauncher" if distance < 700.0 => -0.5,
        "electrobolt" if distance < 800.0 => -0.4,
        "voltaic" | "lasergun" if distance > 450.0 => 0.6,
        _ => 0.0,
    }
}

/// The push as a horizontal move from `origin`, for an enemy at `target`:
/// none when the bot would back off a ledge or into a wall.
pub(in crate::games::washoi) fn keep(
    sight: &Sight,
    origin: [f64; 3],
    target: [f64; 3],
    weapon: &str,
) -> (f64, f64) {
    let (dx, dz) = (target[0] - origin[0], target[2] - origin[2]);
    let distance = dx.hypot(dz);
    let push = push(weapon, distance);
    if push == 0.0 || distance < 1.0 {
        return (0.0, 0.0);
    }
    let (ux, uz) = (dx / distance, dz / distance);
    if push < 0.0 {
        let behind = [
            origin[0] - ux * BACK_LOOKAHEAD,
            origin[1],
            origin[2] - uz * BACK_LOOKAHEAD,
        ];
        let below = [
            behind[0],
            behind[1] - ORIGIN_HEIGHT - FLOOR_DEPTH,
            behind[2],
        ];
        if !sight.clear(origin, behind) || sight.clear(behind, below) {
            return (0.0, 0.0);
        }
    }
    (push * ux, push * uz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::washoi::perception::sight::tests::{cube, encode};

    #[test]
    fn backs_off_close_splash_and_shotgun_fights_and_closes_in_with_the_voltaic() {
        assert!(push("riotgun", 200.0) < 0.0);
        assert_eq!(push("riotgun", 400.0), 0.0);
        assert!(push("rlauncher", 250.0) < push("rlauncher", 450.0));
        assert!(push("rlauncher", 450.0) < 0.0);
        assert_eq!(push("rlauncher", 700.0), 0.0);
        assert!(push("electrobolt", 600.0) < 0.0);
        assert_eq!(push("electrobolt", 900.0), 0.0);
        assert!(push("voltaic", 600.0) > 0.0);
        assert_eq!(push("voltaic", 300.0), 0.0);
        assert_eq!(push("plasmagun", 300.0), 0.0);
    }

    #[test]
    fn backs_off_only_onto_floor() {
        // Floor from x = -100 to 30 under the bot at the origin.
        let sight = Sight::parse(&encode(
            "test",
            &[cube([-100.0, -10.0, -100.0], [30.0, 0.0, 100.0])],
            &[],
        ))
        .unwrap();
        let origin = [0.0, 24.0, 0.0];
        // An enemy at +x: behind is -x, on the floor.
        let (x, z) = keep(&sight, origin, [200.0, 24.0, 0.0], "riotgun");
        assert!(x < 0.0 && z.abs() < 1e-9);
        // An enemy at -x: behind runs off the edge at x = 30.
        assert_eq!(
            keep(&sight, origin, [-200.0, 24.0, 0.0], "riotgun"),
            (0.0, 0.0)
        );
        // Closing in needs no check behind.
        let (x, _) = keep(&sight, origin, [-600.0, 24.0, 0.0], "voltaic");
        assert!(x < 0.0);
    }
}
