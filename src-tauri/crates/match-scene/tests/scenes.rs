//! What a scene has to get right: the same seed replays, watching changes nothing, and each
//! attribute shows in the part of the play it is there for.

use match_scene::lab::{rate, run, with_attribute, Totals, Whose};
use match_scene::model::{Attribute, Line, Player, Role, Setup, Tactics, GOAL};
use match_scene::record::{MomentKind, OptionKind};
use match_scene::squads::{
    counter, even_side, from_the_back, high_press, in_midfield, setup, won_at,
};
use match_scene::{play, play_and_tell, play_recorded, Outcome, Vec2};
use rand::rngs::StdRng;
use rand::SeedableRng;

const SCENES: u32 = 4_000;

/// `measure` over many scenes with the attribute at 50 and at 90.
fn low_and_high(whose: Whose, attribute: Attribute, measure: fn(&Totals) -> f64) -> (f64, f64) {
    (
        measure(&with_attribute(SCENES, whose, attribute, 50.0)),
        measure(&with_attribute(SCENES, whose, attribute, 90.0)),
    )
}

/// Given the same sides and the same seed,
/// When the scene is played twice, once recorded,
/// Then it ends the same way with the same numbers: watching does not change it.
#[test]
fn recording_a_scene_does_not_change_it() {
    let side = even_side(70.0);
    for seed in 0..200 {
        let scene = setup(&side, &side, seed as usize);
        let unwatched = play(&scene, &mut StdRng::seed_from_u64(seed));
        let (watched, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        assert_eq!(unwatched, watched, "seed {seed}");
        assert_eq!(recording.outcome, Some(watched.outcome), "seed {seed}");
    }
}

/// Given many recorded scenes between good players,
/// When every player's movement is read off the frames,
/// Then nobody runs faster than a man can.
#[test]
fn nobody_outruns_a_sprinter() {
    let side = even_side(95.0);
    let mut fastest = 0.0f64;
    for seed in 0..100 {
        let scene = setup(&side, &side, seed as usize);
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        for frame in &recording.frames {
            fastest = frame.speeds.iter().copied().fold(fastest, f64::max);
        }
    }
    // 27 to 38 km/h: they do sprint, and not faster than the quickest professionals.
    assert!((7.5..10.5).contains(&fastest), "{fastest} m/s");
}

/// Given a counter-attack,
/// When it opens,
/// Then all twenty-two are on the pitch and there are more attackers than defenders ahead of the
/// ball: the other side was attacking.
#[test]
fn a_counter_attack_opens_against_a_side_out_of_shape() {
    let side = even_side(70.0);
    for seed in 0..100 {
        let setup = counter(&side, &side, won_at(seed as usize));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        let opening = &recording.frames[0];
        assert_eq!(opening.players.len(), 22);
        let ahead = |players: std::ops::Range<usize>| {
            let players = opening.players[players].iter();
            players.filter(|at| at.x > opening.ball.x + 3.0).count()
        };
        // The ten attackers come first, then their goalkeeper, then the other side.
        assert!(ahead(0..10) >= ahead(11..21), "seed {seed}");
    }
}

/// Given settled attacks,
/// When the defenders between the ball and the goal are counted,
/// Then there are twice as many as when a counter-attack opens.
#[test]
fn a_settled_defence_has_more_players_behind_the_ball_than_one_caught_out() {
    let side = even_side(70.0);
    let behind_the_ball = |setup_of: &dyn Fn(usize) -> match_scene::model::Setup| {
        let mut count = 0;
        for seed in 0..100 {
            let setup = setup_of(seed);
            let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed as u64));
            let opening = &recording.frames[0];
            let defenders = opening.players[11..21].iter();
            count += defenders.filter(|at| at.x > opening.ball.x).count();
        }
        count
    };
    let settled = behind_the_ball(&|index| setup(&side, &side, index));
    let caught_out = behind_the_ball(&|index| counter(&side, &side, won_at(index)));
    assert!(settled > 2 * caught_out, "{settled} against {caught_out}");
}

/// Given a scene on the whole pitch,
/// When it is watched to the end,
/// Then every outfield player of both sides thinks for himself all along, however far the ball is.
#[test]
fn everybody_thinks_for_himself_wherever_the_ball_is() {
    let side = even_side(70.0);
    for seed in 0..20 {
        let setup = counter(&side, &side, won_at(seed as usize));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        for frame in &recording.frames {
            let thinking = recording.players.iter().zip(&frame.involved);
            let mut idle = thinking.filter(|(player, thinks)| player.label != "GK" && !**thinks);
            assert!(idle.next().is_none(), "seed {seed} at {}", frame.time);
        }
    }
}

/// Given attacks that come up one flank,
/// When each has been going on for three seconds,
/// Then the furthest defender on the other flank has come well in from it: a side keeps together on
///     the ball's side of the pitch.
#[test]
fn the_men_of_the_other_flank_come_in_towards_the_ball() {
    let side = even_side(70.0);
    let mut far_from_the_middle = Vec::new();
    for seed in 0..200 {
        let setup = in_midfield(&side, &side, Vec2::new(50.0, 8.0));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        let later = recording.frames.iter().find(|frame| frame.time >= 3.0);
        let Some(frame) = later.filter(|frame| frame.ball.y < 17.0) else {
            continue;
        };
        let defenders = recording.players.iter().zip(&frame.players);
        let furthest = defenders
            .filter(|(player, _)| player.side == "defence")
            .map(|(_, at)| at.y - 34.0)
            .fold(0.0, f64::max);
        far_from_the_middle.push(furthest);
    }
    let count = far_from_the_middle.len();
    let mean = far_from_the_middle.iter().sum::<f64>() / count as f64;
    assert!(count > 50, "only {count} stayed on the flank");
    assert!(mean < 13.0, "{mean:.1} metres past the middle");
}

/// Given scenes with six a side to think,
/// When they are watched to the end,
/// Then the play never has the whole side thinking, and it reaches players who began outside it.
#[test]
fn players_join_the_play_as_it_reaches_them() {
    let side = even_side(70.0);
    let mut joined = 0;
    for seed in 0..100 {
        let setup = Setup {
            thinking: 6,
            ..counter(&side, &side, won_at(seed as usize))
        };
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        let (first, last) = (
            &recording.frames[0],
            &recording.frames[recording.frames.len() - 1],
        );
        let thinking = |frame: &match_scene::record::Frame| {
            frame.involved[0..10]
                .iter()
                .filter(|involved| **involved)
                .count()
        };
        assert!(thinking(first) >= 6 && thinking(first) < 10, "seed {seed}");
        joined += (0..10)
            .filter(|player| !first.involved[*player] && last.involved[*player])
            .count();
    }
    assert!(joined > 50, "only {joined} players joined in");
}

/// Given many recorded scenes,
/// When one ends in a goal,
/// Then a shot or a header came before it: a goal is never drawn on its own.
#[test]
fn a_goal_always_comes_from_a_shot() {
    let side = even_side(70.0);
    let mut goals = 0;
    for seed in 0..600 {
        let scene = setup(&side, &side, seed as usize);
        let (result, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        if result.outcome == Outcome::Goal {
            goals += 1;
            let kinds: Vec<_> = recording.moments.iter().map(|m| m.kind).collect();
            assert!(
                kinds.ends_with(&[MomentKind::Shot, MomentKind::Goal]),
                "{kinds:?}"
            );
        }
    }
    assert!(goals > 5, "only {goals} goals to look at");
}

/// Given passers with poor and with good vision,
/// When they look up,
/// Then the good ones notice far more of the team-mates they could use.
#[test]
fn vision_is_how_many_team_mates_he_notices() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Vision, |t| {
        rate(t.sum.mates_seen, t.sum.mates)
    });
    assert!(high > 1.6 * low, "{low} -> {high}");
}

/// Given passers with poor and with good vision,
/// When a mate runs in behind,
/// Then the good ones play it ahead of him, or over the top, more often: they read where he will be.
#[test]
fn vision_is_also_the_ball_ahead_of_the_run() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Vision, |t| {
        rate(t.sum.through_balls + t.sum.lofted, t.sum.passes)
    });
    assert!(high > low + 0.05, "{low} -> {high}");
}

/// Given poor and good decision makers who see the same,
/// When they choose,
/// Then the good ones leave less of what they saw unused.
#[test]
fn decisions_are_how_close_he_comes_to_the_best_he_saw() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Decisions, |t| {
        t.sum.worth_missed / f64::from(t.sum.decisions)
    });
    assert!(high < 0.75 * low, "{low} -> {high}");
}

/// Given poor and good passers,
/// When they pass,
/// Then more of the good ones' passes along the ground reach a team-mate. Their long balls are
/// another matter: the better the passer, the harder the ones he tries.
#[test]
fn passing_is_how_many_passes_arrive() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Passing, |t| {
        let along_the_ground = t.sum.passes - t.sum.lofted;
        let received = t.sum.passes_received - t.sum.lofted_received;
        rate(received, along_the_ground)
    });
    assert!(high > low + 0.02, "{low} -> {high}");
}

/// Given clumsy and agile attackers of the same speed and dribbling,
/// When a defender goes in on them,
/// Then the agile ones ride more tackles.
#[test]
fn agility_rides_tackles() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Agility, |t| {
        rate(t.sum.men_beaten, t.sum.tackles_tried)
    });
    assert!(high > low + 0.03, "{low} -> {high}");
}

/// Given selfish players and team players,
/// When a team-mate has the ball,
/// Then the team players make more runs for him.
#[test]
fn teamwork_is_work_off_the_ball() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Teamwork, |t| {
        t.each(f64::from(t.sum.runs))
    });
    assert!(high > 1.2 * low, "{low} -> {high}");
}

/// Given poor and good headers of the ball,
/// When a cross comes in,
/// Then the good ones win more of them.
#[test]
fn aerial_wins_headers() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Aerial, |t| {
        rate(t.sum.headers_won, t.sum.aerial_duels)
    });
    assert!(high > low + 0.1, "{low} -> {high}");
}

/// Given slow and quick goalkeepers,
/// When a shot is on target,
/// Then fewer of them beat the quick one.
#[test]
fn reflexes_keep_shots_out() {
    // Goals are rare: it takes more scenes than the other measures to tell this from luck.
    let beaten = |reflexes: f64| {
        let t = with_attribute(24_000, Whose::Goalkeeper, Attribute::Reflexes, reflexes);
        f64::from(t.outcomes[&Outcome::Goal]) / f64::from(t.sum.on_target)
    };
    let (low, high) = (beaten(50.0), beaten(90.0));
    assert!(high < 0.92 * low, "{low} -> {high}");
}

/// Given an outfield player's every attribute raised on its own,
/// When the scenes are counted,
/// Then none of them is worth half as many goals again: no attribute decides the scene.
#[test]
fn no_single_attribute_decides_the_scene() {
    let level = with_attribute(12_000, Whose::Attack, Attribute::Pace, 70.0);
    for attribute in [
        Attribute::Pace,
        Attribute::Agility,
        Attribute::Dribbling,
        Attribute::Shooting,
        Attribute::Decisions,
    ] {
        let raised = with_attribute(12_000, Whose::Attack, attribute, 88.0);
        let more = raised.share(Outcome::Goal) / level.share(Outcome::Goal);
        assert!(more < 1.5, "{attribute:?}: {more:.2} times the goals");
    }
}

/// Given two otherwise equal wingers, one told to stay wide and one told to come inside,
/// When they attack without the ball,
/// Then the first plays nearer the touchline: a role is where he goes, not how good he is.
#[test]
fn a_wide_forward_stays_wider_than_an_inside_forward() {
    let distance_from_the_centre = |role: Role| {
        let mut attack = even_side(70.0);
        for player in attack.iter_mut().filter(|player| player.name == "RW") {
            player.role = role;
        }
        let defence = even_side(70.0);
        let (mut metres, mut frames) = (0.0, 0.0);
        for seed in 0..300 {
            // Carrier 1 is the striker; the right winger is the third of the attack line.
            let scene = setup(&attack, &defence, 1);
            let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
            for frame in &recording.frames {
                metres += (frame.players[2].y - 34.0).abs();
                frames += 1.0;
            }
        }
        metres / frames
    };
    let wide = distance_from_the_centre(Role::WIDE_FORWARD);
    let inside = distance_from_the_centre(Role::INSIDE_FORWARD);
    assert!(
        wide > inside + 5.0,
        "wide {wide:.1} m, inside {inside:.1} m"
    );
}

/// The quality of the chances one side makes against the other over many settled attacks.
fn chances(attack: &[Player], defence: &[Player]) -> f64 {
    (0..12_000)
        .map(|seed| {
            let scene = setup(attack, defence, seed as usize);
            play(&scene, &mut StdRng::seed_from_u64(seed))
                .stats
                .chance_quality
        })
        .sum()
}

/// Given two sides of the same average, one built on running and one on reading the game,
/// When each attacks the other,
/// Then neither makes far better chances: a scene does not prefer a kind of player.
#[test]
fn runners_and_readers_of_the_same_average_are_a_match_for_each_other() {
    use Attribute::{Agility, Decisions, Pace, Passing, Stamina, Strength, Teamwork, Vision};
    let shaped = |running: f64, reading: f64| {
        let mut side = even_side(70.0);
        for player in &mut side {
            for attribute in [Pace, Agility, Strength, Stamina] {
                player.attributes = player.attributes.with(attribute, running);
            }
            for attribute in [Vision, Decisions, Teamwork, Passing] {
                player.attributes = player.attributes.with(attribute, reading);
            }
        }
        side
    };
    let (runners, readers) = (shaped(80.0, 60.0), shaped(60.0, 80.0));
    let ratio = chances(&runners, &readers) / chances(&readers, &runners);
    assert!(
        (0.75..1.33).contains(&ratio),
        "runners to readers {ratio:.2}"
    );
}

/// `side`, with each player changed by `change`.
fn changed(change: impl Fn(&mut Player)) -> Vec<Player> {
    let mut side = even_side(70.0);
    side.iter_mut().for_each(change);
    side
}

/// Given counter-attacks,
/// When the ball has been won two to four seconds ago,
/// Then the midfielders are running to join them, not watching.
#[test]
fn midfielders_run_to_join_a_counter_attack() {
    let side = even_side(70.0);
    let (mut metres_a_second, mut looks) = (0.0, 0u32);
    for seed in 0..300 {
        let setup = counter(&side, &side, won_at(seed as usize));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        for frame in recording.frames.iter().skip(20).take(20) {
            // The forwards come first among the attackers, then the three midfielders.
            for player in (3..6).filter(|player| frame.carrier != Some(*player)) {
                metres_a_second += frame.speeds[player];
                looks += 1;
            }
        }
    }
    let average = metres_a_second / f64::from(looks);
    assert!(average > 5.0, "{average:.1} m/s");
}

/// Given counter-attacks,
/// When a player has passed the ball,
/// Then he is hardly ever standing still a second later.
#[test]
fn a_player_who_has_passed_goes_on_with_the_move() {
    let side = even_side(70.0);
    let (mut passers, mut standing) = (0u32, 0u32);
    for seed in 0..300 {
        let setup = counter(&side, &side, won_at(seed as usize));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        for moment in &recording.moments {
            let passed = matches!(
                moment.kind,
                MomentKind::Pass | MomentKind::ThroughBall | MomentKind::LoftedPass
            );
            let later = (moment.time * 10.0).round() as usize + 10;
            let Some(second_later) = recording.frames[..].get(later..later + 6) else {
                continue;
            };
            if passed {
                passers += 1;
                let still = |frame: &match_scene::record::Frame| frame.speeds[moment.player] < 1.5;
                standing += u32::from(second_later.iter().all(still));
            }
        }
    }
    let share = f64::from(standing) / f64::from(passers);
    assert!(share < 0.06, "{share:.2} of {passers} stood and watched");
}

/// Given passes along the ground that reach the man they are for,
/// When their pace is measured from foot to foot,
/// Then they average more than 34 km/h: a slower ball lets the defence come across.
#[test]
fn a_pass_is_faster_than_the_men_it_goes_past() {
    let side = even_side(70.0);
    let (mut metres, mut seconds) = (0.0, 0.0);
    for seed in 0..600 {
        let setup = setup(&side, &side, seed as usize);
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        for pair in recording.moments.windows(2) {
            let reached = pair[0].kind == MomentKind::Pass && pair[1].kind == MomentKind::Received;
            let frame = |time: f64| &recording.frames[(time * 10.0).round() as usize];
            if reached {
                metres += frame(pair[0].time).ball.distance(frame(pair[1].time).ball);
                seconds += pair[1].time - pair[0].time;
            }
        }
    }
    let pace = metres / seconds;
    assert!(pace > 9.5, "{pace:.1} m/s");
}

/// Given a side of tidy passers and one that also has vision and a clean strike,
/// When they counter-attack,
/// Then the second plays the long ball over the top more: passing alone does not make a man
/// who drops it on a foot from thirty metres.
#[test]
fn a_long_ball_takes_more_than_passing() {
    let lofted = |attack: &[Player]| {
        let defence = even_side(70.0);
        let mut balls = 0;
        for seed in 0..600 {
            let setup = counter(attack, &defence, won_at(seed as usize));
            let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
            let long = recording.moments.iter();
            balls += long.filter(|m| m.kind == MomentKind::LoftedPass).count();
        }
        balls
    };
    let with = |player: &mut Player, attribute| {
        player.attributes = player.attributes.with(attribute, 90.0);
    };
    let tidy = lofted(&changed(|player| with(player, Attribute::Passing)));
    let complete = lofted(&changed(|player| {
        with(player, Attribute::Passing);
        with(player, Attribute::Vision);
        with(player, Attribute::Shooting);
    }));
    // Over many more scenes than these it is 1.5 times as many.
    assert!(10 * complete > 13 * tidy, "{tidy} -> {complete}");
}

/// Given an attack short of breath and a fresh one,
/// When each plays the same attacks,
/// Then the tired one makes less of them.
#[test]
fn a_side_out_of_breath_makes_worse_chances() {
    let defence = even_side(70.0);
    let fresh = chances(&even_side(70.0), &defence);
    let blown = chances(&changed(|player| player.breath = 40.0), &defence);
    assert!(blown < 0.9 * fresh, "{fresh:.0} -> {blown:.0}");
}

/// Given a defence whose captain leads and one whose captain does not,
/// When both face the same attacks,
/// Then the well led one concedes less: he reaches the whole side.
#[test]
fn a_captain_who_leads_steadies_the_whole_defence() {
    let attack = even_side(70.0);
    let led_by = |leadership: f64| {
        changed(|player| {
            if player.captain {
                player.attributes = player.attributes.with(Attribute::Leadership, leadership);
            }
        })
    };
    let (poor, good) = (
        chances(&attack, &led_by(30.0)),
        chances(&attack, &led_by(95.0)),
    );
    assert!(good < 0.98 * poor, "{poor:.0} -> {good:.0}");
}

/// Given a back line of men who lead and one of men who do not, none of them captain,
/// When both face the same attacks,
/// Then the first gives less away: a leader lifts those around him without the armband.
#[test]
fn leaders_at_the_back_help_those_around_them() {
    let attack = even_side(70.0);
    let led_by = |leadership: f64| {
        changed(|player| {
            if player.line == Line::Defence {
                player.attributes = player.attributes.with(Attribute::Leadership, leadership);
            }
        })
    };
    // The effect is near 4%: over fewer scenes than these, chance hides it.
    let shots = |defence: &[Player]| -> u32 {
        (0..20_000)
            .map(|seed| {
                let setup = setup(&attack, defence, seed as usize);
                play(&setup, &mut StdRng::seed_from_u64(seed)).stats.shots
            })
            .sum()
    };
    let (poor, good) = (shots(&led_by(30.0)), shots(&led_by(95.0)));
    assert!(f64::from(good) < 0.98 * f64::from(poor), "{poor} -> {good}");
}

/// Given counter-attacks in which somebody is through but still far out, with no defender nearer the
/// goal than he is and none on him,
/// When he chooses,
/// Then he nearly always goes for goal himself instead of giving the ball to somebody else.
#[test]
fn a_man_through_on_goal_goes_for_it() {
    let side = even_side(70.0);
    let (mut through, mut goes) = (0u32, 0u32);
    for seed in 0..3_000 {
        let setup = counter(&side, &side, won_at(seed as usize));
        let (_, recording) = play_recorded(&setup, &mut StdRng::seed_from_u64(seed));
        for choice in &recording.choices {
            let frame = &recording.frames[(choice.time * 10.0).round() as usize];
            let me = frame.players[choice.player];
            let away = me.distance(GOAL);
            let defenders = &frame.players[11..21];
            let beaten = |at: &Vec2| at.distance(GOAL) > away + 1.0 && at.distance(me) > 4.0;
            let central = (me.y - GOAL.y).abs() < 14.0 && me.x > 60.0 && away > 25.0;
            if central && defenders.iter().all(beaten) {
                through += 1;
                let kind = choice.options[choice.chosen].kind;
                goes += u32::from(matches!(kind, OptionKind::Dribble | OptionKind::Shoot));
            }
        }
    }
    assert!(through > 100, "only {through} to look at");
    let share = f64::from(goes) / f64::from(through);
    // Without the worth of a clear run it is 0.70; with it, 0.86.
    assert!(share > 0.78, "{share:.2} of {through}");
}

/// Many moves from the goalkeeper's feet.
fn moves_from_the_back(attack: &[Player], defence: &[Player], defence_plays: Tactics) -> Totals {
    run(6_000, 1, |_| from_the_back(attack, defence, defence_plays))
}

/// A side told to press nobody until the ball is near the halfway line.
fn waits_deep() -> Tactics {
    Tactics {
        press_from: 42.0,
        line_height: -1.0,
        ..Tactics::default()
    }
}

/// Given a side that starts from its goalkeeper against one that waits for it,
/// When it builds up,
/// Then it gets to the final third about as often as real sides do from a short goal kick, near one
/// time in five, and seldom loses the ball in front of its own goal.
#[test]
fn a_side_brings_the_ball_up_from_its_goalkeeper() {
    let side = even_side(70.0);
    let moves = moves_from_the_back(&side, &side, Tactics::default());
    let gets_there = moves.each(f64::from(moves.sum.reached_final_third));
    let lost_early = moves.each(f64::from(moves.sum.lost_at_the_back));
    assert!((0.15..0.35).contains(&gets_there), "{gets_there:.2}");
    assert!(lost_early < 0.12, "{lost_early:.2}");
}

/// Given the same side against one that waits deep and one that presses as far as the goalkeeper,
/// When it starts from the back,
/// Then the press makes it kick long far more often, and get up the pitch less often.
#[test]
fn a_high_press_makes_a_side_kick_long() {
    let side = even_side(70.0);
    let waited_for = moves_from_the_back(&side, &side, waits_deep());
    let pressed = moves_from_the_back(&side, &side, high_press());
    let (free, hurried) = (waited_for.sum.long_kicks, pressed.sum.long_kicks);
    assert!(hurried > 2 * free, "{free} -> {hurried}");
    let (far, near) = (
        waited_for.sum.reached_final_third,
        pressed.sum.reached_final_third,
    );
    assert!(near < far, "{far} -> {near}");
}

/// Given a side that starts from its goalkeeper against one told to wait for it deep,
/// When the ball is still where that side lets it be,
/// Then it seldom has a crowd around one forward: two go with him and the others hold their place.
#[test]
fn a_side_that_waits_does_not_crowd_the_forwards() {
    const NEAR_HIM: f64 = 10.0;
    let side = even_side(70.0);
    let scene = from_the_back(&side, &side, waits_deep());
    let (mut crowded, mut frames) = (0, 0);
    for seed in 0..300 {
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        // The first seconds are the shape they open in.
        let waiting = recording.frames.iter();
        for frame in
            waiting.filter(|frame| frame.time > 2.0 && frame.ball.x < scene.defence.press_from)
        {
            let mut around = [0; 10];
            for defender in &frame.players[11..21] {
                let away = |man: &usize| frame.players[*man].distance(*defender);
                let nearest = (0..10).min_by(|a, b| away(a).total_cmp(&away(b)));
                if let Some(man) = nearest.filter(|man| away(man) < NEAR_HIM) {
                    around[man] += 1;
                }
            }
            frames += 1;
            crowded += usize::from(around.iter().any(|men| *men >= 4));
        }
    }
    let share = crowded as f64 / frames as f64;
    assert!(
        share < 0.1,
        "a crowd in {:.0}% of the moments",
        100.0 * share
    );
}

/// Given a goalkeeper and a back line who can play and ones who cannot,
/// When each side builds up against the same opponents,
/// Then the first gives the ball away in front of its goal much less, and gets further.
#[test]
fn defenders_who_can_play_bring_the_ball_out() {
    let defence = even_side(70.0);
    let playing_at = |rating: f64| {
        let attack = changed(|player| {
            if matches!(player.line, Line::Goalkeeper | Line::Defence) {
                for skill in [Attribute::Passing, Attribute::Vision, Attribute::Composure] {
                    player.attributes = player.attributes.with(skill, rating);
                }
            }
        });
        moves_from_the_back(&attack, &defence, Tactics::default()).sum
    };
    let (poor, good) = (playing_at(50.0), playing_at(90.0));
    let (lost, kept) = (poor.lost_at_the_back, good.lost_at_the_back);
    assert!(2 * kept < lost, "{lost} -> {kept}");
    let (short, far) = (poor.reached_final_third, good.reached_final_third);
    assert!(far > short, "{short} -> {far}");
}

/// Given forwards who win their headers and forwards who do not,
/// When their side starts from the back,
/// Then it kicks long to the first more often: the way out depends on who is up front.
#[test]
fn a_side_kicks_long_to_forwards_who_win_headers() {
    let defence = even_side(70.0);
    let kicks_to = |rating: f64| {
        let attack = changed(|player| {
            if player.line == Line::Attack {
                player.attributes = player.attributes.with(Attribute::Aerial, rating);
            }
        });
        let moves = moves_from_the_back(&attack, &defence, Tactics::default());
        moves.sum.long_kicks
    };
    let (short, tall) = (kicks_to(50.0), kicks_to(90.0));
    assert!(
        f64::from(tall) > 1.5 * f64::from(short),
        "{short} -> {tall}"
    );
}

/// How fast, in metres a second, the four at the back move up while the ball goes back.
fn stepping_up(back_four: f64) -> f64 {
    let defence = changed(|player| {
        if player.line == Line::Defence {
            for attribute in [
                Attribute::Positioning,
                Attribute::Teamwork,
                Attribute::Leadership,
            ] {
                player.attributes = player.attributes.with(attribute, back_four);
            }
        }
    });
    let side = even_side(70.0);
    let (mut metres, mut seconds) = (0.0, 0.0);
    for seed in 0..1_500 {
        let scene = setup(&side, &defence, seed as usize);
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        for pair in recording.frames.windows(2) {
            let going_back = pair[0].carrier.is_none() && pair[1].ball.x < pair[0].ball.x - 0.5;
            if going_back && pair[0].ball.x < 85.0 {
                // The deepest defenders come first after the attack's eleven.
                metres += (11..15)
                    .map(|player| pair[0].players[player].x - pair[1].players[player].x)
                    .sum::<f64>()
                    / 4.0;
                seconds += pair[1].time - pair[0].time;
            }
        }
    }
    metres / seconds
}

/// Given back lines who play together and who do not,
/// When the ball is played back,
/// Then the first move up together and the others hardly do.
#[test]
fn a_back_line_steps_up_together_when_the_ball_goes_back() {
    let (strangers, together) = (stepping_up(45.0), stepping_up(90.0));
    assert!(
        together > 1.0 && together > 1.3 * strangers,
        "{strangers:.2} -> {together:.2} m/s"
    );
}

/// Given the ball won in midfield with everybody in place,
/// When the attack is played out against one that opens in the final third,
/// Then it is more passes and few of them end in a shot: they keep it until there is a way through.
#[test]
fn from_midfield_they_keep_the_ball_before_they_try_for_goal() {
    let side = even_side(70.0);
    let (mut passes, mut shots) = ([0, 0], [0, 0]);
    for seed in 0..1_500 {
        let index = seed as usize;
        let scenes = [
            in_midfield(&side, &side, won_at(index)),
            setup(&side, &side, index),
        ];
        for (which, scene) in scenes.iter().enumerate() {
            let stats = play(scene, &mut StdRng::seed_from_u64(seed)).stats;
            passes[which] += stats.passes;
            shots[which] += stats.shots;
        }
    }
    assert!(
        passes[0] > passes[1] && 2 * shots[0] < shots[1],
        "{passes:?} {shots:?}"
    );
}

/// Given the ball in midfield, with somebody always there to give it back to,
/// When many attacks are played out,
/// Then they pass it about five times before it ends: they do not risk it for little.
#[test]
fn in_midfield_they_do_not_risk_the_ball_for_little() {
    let side = even_side(70.0);
    let attacks = 1_500;
    let passes: u32 = (0..attacks)
        .map(|seed| {
            let scene = in_midfield(&side, &side, won_at(seed as usize));
            play(&scene, &mut StdRng::seed_from_u64(seed)).stats.passes
        })
        .sum();
    let each = f64::from(passes) / attacks as f64;
    assert!(each > 4.7, "{each:.2} passes");
}

/// Given shots the goalkeeper pushes back into play,
/// When the scene is watched,
/// Then its clock only ever goes forward: the rebound comes after the shot has reached him.
#[test]
fn a_recording_never_goes_back_in_time() {
    let side = even_side(70.0);
    let mut rebounds = 0;
    for seed in 0..1_500 {
        let scene = setup(&side, &side, seed as usize);
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        let spilled = |m: &match_scene::record::Moment| m.kind == MomentKind::Spilled;
        rebounds += u32::from(recording.moments.iter().any(spilled));
        assert!(
            recording
                .frames
                .windows(2)
                .all(|two| two[0].time <= two[1].time)
                && recording
                    .moments
                    .windows(2)
                    .all(|two| two[0].time <= two[1].time),
            "seed {seed}"
        );
    }
    assert!(rebounds > 10, "only {rebounds} rebounds");
}

/// Given many recorded attacks and counter-attacks,
/// When the whistle goes for offside,
/// Then the player was beyond the line when the ball was last played, wherever he is by now.
#[test]
fn offside_is_where_he_was_when_the_ball_was_played() {
    let side = even_side(70.0);
    let (mut whistles, mut onside_by_now) = (0, 0);
    for seed in 0..3_000 {
        let scene = if seed % 2 == 0 {
            setup(&side, &side, seed as usize)
        } else {
            counter(&side, &side, won_at(seed as usize))
        };
        let (result, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        if result.outcome != Outcome::Offside {
            continue;
        }
        whistles += 1;
        let player = recording.moments[recording.moments.len() - 1].player;
        // The frame before he was first noted: the ball was played within a tenth of a second of it.
        let noted = recording
            .frames
            .iter()
            .rev()
            .take_while(|f| f.offside.contains(&player))
            .count();
        let played = &recording.frames[recording.frames.len() - 1 - noted];
        assert!(
            played.players[player].x > played.offside_line - 1.2,
            "seed {seed}"
        );
        let whistle = &recording.frames[recording.frames.len() - 1];
        assert!(whistle.offside.contains(&player), "seed {seed}");
        onside_by_now += u32::from(whistle.players[player].x < whistle.offside_line);
    }
    assert!(whistles > 40, "only {whistles} whistles");
    assert!(onside_by_now > 0, "nobody was back onside by the whistle");
}

/// Given a defence that holds a very high line,
/// When an attack opens against it,
/// Then no attacker is beyond it already.
#[test]
fn nobody_begins_an_attack_offside() {
    let side = even_side(70.0);
    for seed in 0..200 {
        let mut scene = setup(&side, &side, seed as usize);
        scene.defence.line_height = 12.0;
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        let opening = &recording.frames[0];
        assert!(
            opening.players[..10]
                .iter()
                .all(|at| at.x <= opening.offside_line),
            "seed {seed}"
        );
    }
}

/// The share of attacks that end in offside when a side brings the ball up from the back.
fn caught_offside(defence: &[Player], line_height: f64) -> f64 {
    let plays = Tactics {
        line_height,
        ..Tactics::default()
    };
    moves_from_the_back(&even_side(70.0), defence, plays).share(Outcome::Offside)
}

/// Given a side whose back four read the game, play together and lead, told to hold a high line,
/// When an ordinary attack comes up the pitch against it and against an ordinary defence,
/// Then it catches far more men offside: it is the defence that makes the difference.
#[test]
fn a_high_line_that_plays_together_catches_men_offside() {
    let together = changed(|player| {
        if player.line == Line::Defence {
            for attribute in [
                Attribute::Positioning,
                Attribute::Teamwork,
                Attribute::Leadership,
            ] {
                player.attributes = player.attributes.with(attribute, 90.0);
            }
        }
    });
    let ordinary = caught_offside(&even_side(70.0), 0.0);
    let high = caught_offside(&together, 9.0);
    assert!(high > 2.0 * ordinary, "{ordinary:.4} -> {high:.4}");
}

/// Given forwards who read the game poorly and well,
/// When one of them has been beyond the line for a second with a team-mate on the ball,
/// Then more of the good ones are on their way back.
#[test]
fn positioning_brings_a_forward_back_onside() {
    let on_his_way_back = |positioning: f64| {
        let attack = changed(|player| {
            player.attributes = player.attributes.with(Attribute::Positioning, positioning);
        });
        let defence = even_side(70.0);
        let (mut back, mut beyond) = (0u32, 0u32);
        for seed in 0..2_500 {
            let scene = setup(&attack, &defence, seed as usize);
            let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
            for forward in 0..3 {
                let is_beyond = |f: &match_scene::record::Frame| {
                    f.carrier.is_some_and(|carrier| carrier != forward)
                        && f.players[forward].x > f.offside_line + 0.2
                };
                for frames in recording.frames.windows(12) {
                    if frames[..11].iter().all(is_beyond) {
                        beyond += 1;
                        let (now, next) =
                            (frames[10].players[forward], frames[11].players[forward]);
                        back += u32::from(next.x < now.x - 0.05);
                    }
                }
            }
        }
        f64::from(back) / f64::from(beyond)
    };
    let (poor, good) = (on_his_way_back(50.0), on_his_way_back(90.0));
    assert!(good > poor + 0.08 && good > 0.6, "{poor:.2} -> {good:.2}");
}

/// The even side with the men named in this role.
fn in_role(names: &[&str], role: Role) -> Vec<Player> {
    changed(|player| {
        if names.contains(&player.name.as_str()) {
            player.role = role;
        }
    })
}

/// What `measure` finds, frame by frame, on average over many scenes: `of` is the name of a player of
/// the side that has the ball if `attacking`, of the other if not.
fn average_metres(scenes: &[match_scene::model::Setup], of: &str, attacking: bool) -> f64 {
    let (mut sum, mut frames) = (0.0, 0.0);
    for (seed, scene) in (0u64..).zip(scenes) {
        let (_, recording) = play_recorded(scene, &mut StdRng::seed_from_u64(seed));
        let him = recording
            .players
            .iter()
            .position(|p| p.name == of && (p.side == "attack") == attacking)
            .unwrap();
        for frame in &recording.frames {
            sum += frame.players[him].x;
            frames += 1.0;
        }
    }
    sum / frames
}

/// Given a full-back sent forward and one told to stay,
/// When their side attacks,
/// Then the first is much further up, and is found with the ball more often.
#[test]
fn an_attacking_full_back_comes_up_and_is_found() {
    let other = even_side(70.0);
    let of = |role: Role| {
        let side = in_role(&["LB"], role);
        let scenes: Vec<_> = (0..600).map(|index| setup(&side, &other, index)).collect();
        let mut received = 0;
        for (seed, scene) in (0u64..).zip(&scenes) {
            let (_, recording) = play_recorded(scene, &mut StdRng::seed_from_u64(seed));
            received += recording
                .moments
                .iter()
                .filter(|m| m.kind == MomentKind::Received)
                .filter(|m| recording.players[m.player].name == "LB")
                .count();
        }
        (average_metres(&scenes, "LB", true), received)
    };
    let (up, found) = of(Role::ATTACKING_BACK);
    let (back, seldom) = of(Role::DEFENSIVE_BACK);
    assert!(up > back + 12.0, "{up} m against {back}");
    assert!(
        2 * found > 3 * seldom,
        "{found} balls received against {seldom}"
    );
}

/// Given a side that has just lost the ball,
/// When its full-back had been sent forward rather than told to stay,
/// Then the counter-attack begins with him further from his own goal.
#[test]
fn an_attacking_full_back_is_caught_up_the_pitch_by_a_counter_attack() {
    let other = even_side(70.0);
    let metres_from_goal = |role: Role| {
        let side = in_role(&["LB"], role);
        let scenes: Vec<_> = (0..300)
            .map(|index| counter(&other, &side, won_at(index)))
            .collect();
        GOAL.x - average_metres(&scenes, "LB", false)
    };
    let (sent, kept) = (
        metres_from_goal(Role::ATTACKING_BACK),
        metres_from_goal(Role::DEFENSIVE_BACK),
    );
    assert!(sent > kept + 4.0, "{sent} m against {kept}");
}

/// The share of the frames of many scenes in which `him` is nearer his own goal than both
/// centre-backs of his side.
fn behind_the_centre_backs(
    scenes: &[match_scene::model::Setup],
    him: &str,
    attacking: bool,
) -> f64 {
    let (mut behind, mut frames) = (0.0, 0.0);
    for (seed, scene) in (0u64..).zip(scenes) {
        let (_, recording) = play_recorded(scene, &mut StdRng::seed_from_u64(seed));
        let place = |name: &str| {
            let is_he = |p: &match_scene::record::RecordedPlayer| {
                p.name == name && (p.side == "attack") == attacking
            };
            recording.players.iter().position(is_he).unwrap()
        };
        let (him, left, right) = (place(him), place("LCB"), place("RCB"));
        for frame in &recording.frames {
            let up = |index: usize| {
                let x = frame.players[index].x;
                if attacking {
                    x
                } else {
                    -x
                }
            };
            behind += f64::from(u8::from(up(him) < up(left).min(up(right))));
            frames += 1.0;
        }
    }
    behind / frames
}

/// Given a midfielder who plays in front of the defence and is told to hold,
/// When his side has the ball, in midfield and in the final third, and when it has not,
/// Then he is hardly ever behind both his centre-backs: he shields them, he is not a third one.
#[test]
fn a_holding_midfielder_stays_in_front_of_his_centre_backs() {
    let other = even_side(70.0);
    let mut side = in_role(&["DM"], Role::HOLDER);
    for player in side.iter_mut().filter(|player| player.name == "DM") {
        player.ahead = -6.0;
    }
    let attacks: Vec<_> = (0..300)
        .flat_map(|index| {
            [
                setup(&side, &other, index),
                in_midfield(&side, &other, won_at(index)),
            ]
        })
        .collect();
    let defends: Vec<_> = (0..300).map(|index| setup(&other, &side, index)).collect();
    let (with, without) = (
        behind_the_centre_backs(&attacks, "DM", true),
        behind_the_centre_backs(&defends, "DM", false),
    );
    assert!(
        with < 0.08 && without < 0.2,
        "{with:.2} with the ball, {without:.2} without"
    );
}

/// Given a holding midfielder,
/// When his side attacks,
/// Then he stays behind the play where the same man with no role joins it.
#[test]
fn a_holding_midfielder_stays_behind_the_play() {
    let other = even_side(70.0);
    let metres = |role: Role| {
        let side = in_role(&["DM"], role);
        let scenes: Vec<_> = (0..300).map(|index| setup(&side, &other, index)).collect();
        average_metres(&scenes, "DM", true)
    };
    let (holds, joins) = (metres(Role::HOLDER), metres(Role::STANDARD));
    assert!(holds < joins - 4.0, "{holds} m against {joins}");
}

/// Given a midfielder told to win the ball and one told to hold his place,
/// When the other side attacks,
/// Then the first is nearer to the ball.
#[test]
fn a_ball_winner_goes_after_the_ball() {
    let other = even_side(70.0);
    let from_the_ball = |role: Role| {
        let side = in_role(&["DM"], role);
        let (mut sum, mut frames) = (0.0, 0.0);
        for seed in 0..600 {
            let scene = setup(&other, &side, seed as usize);
            let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
            let him = (11..21)
                .find(|index| recording.players[*index].name == "DM")
                .unwrap();
            for frame in &recording.frames {
                sum += frame.players[him].distance(frame.ball);
                frames += 1.0;
            }
        }
        sum / frames
    };
    let (hunts, holds) = (
        from_the_ball(Role::BALL_WINNER),
        from_the_ball(Role::HOLDER),
    );
    assert!(hunts < holds - 1.0, "{hunts} m against {holds}");
}

/// Given a side with ten men,
/// When it attacks and when it defends,
/// Then the scene is played with twenty-one.
#[test]
fn a_side_with_a_man_sent_off_can_be_played() {
    let eleven = even_side(70.0);
    let mut ten = even_side(70.0);
    ten.retain(|player| player.name != "ST");
    for seed in 0..100 {
        for scene in [
            setup(&ten, &eleven, seed as usize),
            counter(&eleven, &ten, won_at(seed as usize)),
        ] {
            let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
            assert_eq!(recording.frames[0].players.len(), 21);
        }
    }
}

/// Many settled attacks, each side playing its own way.
fn attacks_played(attack: Tactics, defence: Tactics) -> Vec<match_scene::model::Setup> {
    let side = even_side(70.0);
    (0..600)
        .map(|index| match_scene::model::Setup {
            attack,
            defence,
            ..setup(&side, &side, index)
        })
        .collect()
}

/// What `measure` finds in a frame, on average over the frames of many scenes. The attackers come
/// first in a frame, ten of them, then their goalkeeper, then the ten defenders.
fn average_in_frames(
    scenes: &[match_scene::model::Setup],
    measure: impl Fn(&match_scene::record::Frame) -> Option<f64>,
) -> f64 {
    let (mut sum, mut frames) = (0.0, 0.0);
    for (seed, scene) in (0u64..).zip(scenes) {
        let (_, recording) = play_recorded(scene, &mut StdRng::seed_from_u64(seed));
        for value in recording.frames.iter().filter_map(&measure) {
            sum += value;
            frames += 1.0;
        }
    }
    sum / frames
}

/// Given a side that sends its men forward and one that keeps them back,
/// When each attacks, and when each loses the ball,
/// Then the midfield of the first is further up both times: what it gains there it risks here.
#[test]
fn a_side_that_commits_men_is_caught_with_them_up_the_pitch() {
    let side = even_side(70.0);
    let midfielder = |commits: f64| {
        let plays = Tactics {
            commits,
            ..Tactics::default()
        };
        let attacks = attacks_played(plays, Tactics::default());
        let lost: Vec<_> = (0..300)
            .map(|index| match_scene::model::Setup {
                defence: plays,
                ..counter(&side, &side, won_at(index))
            })
            .collect();
        (
            average_metres(&attacks, "DM", true),
            GOAL.x - average_metres(&lost, "DM", false),
        )
    };
    let (sent, kept) = (midfielder(6.0), midfielder(-5.0));
    assert!(sent.0 > kept.0 + 5.0, "attacking {sent:?}, {kept:?}");
    assert!(sent.1 > kept.1 + 2.0, "caught {sent:?}, {kept:?}");
}

/// Given a compact block and a stretched one,
/// When they defend a settled attack,
/// Then the first takes up less of the pitch's width.
#[test]
fn a_compact_side_defends_narrower() {
    let width = |spread: f64| {
        let block = Tactics {
            spread,
            ..Tactics::default()
        };
        average_in_frames(&attacks_played(Tactics::default(), block), |frame| {
            let across = frame.players[11..21].iter().map(|at| at.y);
            let (least, most) = (
                across.clone().fold(f64::INFINITY, f64::min),
                across.fold(0.0, f64::max),
            );
            Some(most - least)
        })
    };
    let (compact, stretched) = (width(0.88), width(1.12));
    assert!(
        compact + 2.0 < stretched,
        "{compact:.1} m, {stretched:.1} m"
    );
}

/// Given a side that marks man to man and one that guards its areas,
/// When they defend a settled attack,
/// Then the first leaves the attackers without the ball less room.
#[test]
fn marking_man_to_man_leaves_the_attackers_less_room() {
    let room = |follows_his_man: f64| {
        let marks = Tactics {
            follows_his_man,
            ..Tactics::default()
        };
        average_in_frames(&attacks_played(Tactics::default(), marks), |frame| {
            let forwards = &frame.players[0..6];
            let nearest = |at: &Vec2| {
                let away = frame.players[11..21]
                    .iter()
                    .map(|other| other.distance(*at));
                away.fold(f64::INFINITY, f64::min)
            };
            Some(forwards.iter().map(nearest).sum::<f64>() / 6.0)
        })
    };
    let (man, zone) = (room(0.8), room(0.0));
    assert!(man + 0.15 < zone, "{man:.2} m, {zone:.2} m");
}

/// Given a side that closes the ball down and one that stands off,
/// When the ball is still far from goal,
/// Then the man who has it feels the first closer.
#[test]
fn a_side_that_closes_down_is_nearer_the_ball() {
    let distance = |closes_down: f64| {
        let presses = Tactics {
            closes_down,
            ..Tactics::default()
        };
        average_in_frames(&attacks_played(Tactics::default(), presses), |frame| {
            let him = frame.players[frame.carrier?];
            let mut away: Vec<f64> = frame.players[11..21]
                .iter()
                .map(|other| other.distance(him))
                .collect();
            away.sort_by(f64::total_cmp);
            (him.distance(GOAL) > 40.0).then_some(away[0] + away[1])
        })
    };
    let (on_him, off_him) = (distance(1.0), distance(-1.0));
    assert!(on_him + 0.5 < off_him, "{on_him:.2} m, {off_him:.2} m");
}

/// Given a side told to play it long and one told to keep it short,
/// When they attack,
/// Then the first plays more balls over the top.
#[test]
fn a_side_told_to_play_long_does() {
    let side = even_side(70.0);
    let lofted = |long_balls: f64| {
        let attack = Tactics {
            long_balls,
            ..Tactics::default()
        };
        let played = run(SCENES, 1, |scene| match_scene::model::Setup {
            attack,
            ..setup(&side, &side, scene as usize)
        });
        rate(played.sum.lofted, played.sum.passes)
    };
    let (long, short) = (lofted(1.3), lofted(0.75));
    assert!(long > 1.3 * short, "{short:.3} -> {long:.3}");
}

/// Given a patient side and one that takes risks,
/// When they attack,
/// Then the first plays the surer pass.
#[test]
fn a_careful_side_plays_the_surer_pass() {
    let side = even_side(70.0);
    let surely = |careful: f64| {
        let attack = Tactics {
            careful,
            ..Tactics::default()
        };
        let played = run(SCENES, 1, |scene| match_scene::model::Setup {
            attack,
            ..setup(&side, &side, scene as usize)
        });
        played.sum.passes_expected / f64::from(played.sum.passes)
    };
    let (patient, bold) = (surely(1.3), surely(0.8));
    assert!(patient > bold + 0.02, "{bold:.3} -> {patient:.3}");
}

/// Given many attacks,
/// When their passes and shots are marked with how likely each was to come off,
/// Then about as many come off as that makes: a player's mark is weighed on it.
#[test]
fn what_is_said_to_be_likely_happens_about_as_often() {
    let side = even_side(70.0);
    let (mut said, mut done) = ([0.0; 2], [0.0; 2]);
    for seed in 0..12_000 {
        let scene = setup(&side, &side, seed as usize);
        let (result, moments) = play_and_tell(&scene, &mut StdRng::seed_from_u64(seed));
        for moment in &moments {
            let shot = usize::from(moment.kind == MomentKind::Shot);
            said[shot] += moment.likely.unwrap_or(0.0);
        }
        // Long kicks and crosses are not in `passes`, and none starts from here.
        done[0] += f64::from(result.stats.passes_received);
        done[1] += f64::from(u8::from(result.outcome == Outcome::Goal));
    }
    let [passes, shots] = [0, 1].map(|which| said[which] / done[which]);
    assert!((0.9..1.2).contains(&passes), "passes {passes:.2}");
    assert!((0.8..1.25).contains(&shots), "shots {shots:.2}");
}
