//! Clean through: what the man with the ball, his team-mates and the goalkeeper do, and what is shown.

use match_scene::duel::Duel;
use match_scene::model::Player;
use match_scene::play_recorded;
use match_scene::record::{MomentKind, Recording};
use match_scene::squads::{counter, even_side, setup, won_at};
use rand::rngs::StdRng;
use rand::SeedableRng;

/// Attacks and breaks by turns, recorded.
fn watched(attack: &[Player], defence: &[Player], scenes: u64) -> Vec<Recording> {
    let play = |seed: u64| {
        let index = seed as usize;
        let scene = if seed.is_multiple_of(2) {
            setup(attack, defence, index)
        } else {
            counter(attack, defence, won_at(index))
        };
        play_recorded(&scene, &mut StdRng::seed_from_u64(seed)).1
    };
    (0..scenes).map(play).collect()
}

/// Given a man of 70 away with the ball and only a goalkeeper of 70 to beat,
/// When it happens many times,
/// Then he scores about two in five: he goes at the goal instead of wandering off.
#[test]
fn a_man_alone_goes_at_the_goal() {
    let scores = Duel::ThroughOnGoal.won(70.0, 70.0);
    assert!((0.30..0.50).contains(&scores), "{scores:.2}");
}

/// Given shots that are saved,
/// When they are shown,
/// Then the ball stops in the goalkeeper's hands, short of the goal line.
#[test]
fn a_save_is_seen_to_be_one() {
    let side = even_side(70.0);
    let mut saves = 0;
    for recording in watched(&side, &side, 1_500) {
        let keeper = recording
            .players
            .iter()
            .position(|p| p.side == "goalkeeper");
        let saved = recording
            .moments
            .iter()
            .find(|m| m.kind == MomentKind::Saved);
        let (Some(keeper), Some(saved)) = (keeper, saved) else {
            continue;
        };
        // The first of that moment: in the next he may have let it go.
        let shown = |f: &&match_scene::record::Frame| f.time >= saved.time - 0.01;
        let frame = recording.frames.iter().find(shown).unwrap();
        let apart = frame.ball.distance(frame.players[keeper]);
        assert!(apart < 0.6, "{apart:.1} m at {:.1}", saved.time);
        assert!(frame.ball.x < 105.0);
        saves += 1;
    }
    assert!(saves > 50, "{saves}");
}

/// Given a forward beyond the line when a ball is played past him,
/// When a team-mate has it and a second has gone by,
/// Then he is going with it: he did not run back to where he would have been onside anyway.
#[test]
fn a_forward_does_not_run_back_from_a_ball_that_goes_past_him() {
    let side = even_side(70.0);
    let (mut behind, mut men) = (0.0, 0);
    for recording in watched(&side, &side, 6_000) {
        for (index, player) in recording.players.iter().enumerate() {
            if player.side != "attack" || !["ST", "LW", "RW"].contains(&&*player.label) {
                continue;
            }
            for frames in recording.frames.windows(12) {
                let (before, now, later) = (&frames[0], &frames[1], &frames[11]);
                let was_offside = before.offside.contains(&index) && now.offside.is_empty();
                let through = now.ball.x > 52.0 && now.ball.x + 0.5 >= now.offside_line;
                let somebody_elses = now.carrier.is_some_and(|carrier| carrier != index);
                if was_offside && through && somebody_elses {
                    behind += later.ball.x - later.players[index].x;
                    men += 1;
                }
            }
        }
    }
    let behind = behind / f64::from(men);
    assert!(men > 60, "{men}");
    assert!(behind < 5.3, "{behind:.1} m behind the ball, {men} men");
}
