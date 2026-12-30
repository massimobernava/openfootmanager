//! Where a side stands: as the scene opens, and for the players the play is not near.
//!
//! All twenty-two are on the pitch and think for themselves (`off_ball`, `defending`), unless a scene
//! asks for fewer: then those the play is not near keep their place in the shape. Either way a side
//! keeps together around the ball (`Band`).

use rand::Rng;

use crate::math::Vec2;
use crate::model::{Line, Opening, Player, Tactics, PITCH_WIDTH};
use crate::sim::{Agent, Scene, Side};
use crate::value::kept_on_the_pitch;

/// Where the ball enters a settled attack, metres from the attack's own goal line.
pub(crate) const ENTRY: f64 = 72.0;
const CENTRE: f64 = PITCH_WIDTH / 2.0;
/// How often the players the play is near are picked again.
const LOOK_AGAIN: f64 = 0.4;

/// Where a player's place in the shape puts him as the ball enters the final third.
pub(crate) fn settled(player: &Player, side: Side, tactics: &Tactics) -> Vec2 {
    match side {
        Side::Attack => {
            let ahead = match player.line {
                Line::Attack => 13.0,
                Line::Midfield => 1.0,
                Line::Defence => -9.0,
                Line::Goalkeeper => ENTRY_OF_A_KEEPER - ENTRY,
            };
            let across = player.lane * 25.0 * player.role.width * tactics.width;
            let x = if player.line == Line::Goalkeeper {
                ENTRY + ahead
            } else {
                // Nobody waits on the goal line, however far forward he is sent.
                (ENTRY + ahead + player.goes_forward(tactics)).min(93.0)
            };
            Vec2::new(x, CENTRE + across)
        }
        Side::Defence => {
            let depth = match player.line {
                Line::Goalkeeper => 101.5,
                Line::Defence => 88.0 - tactics.line_height,
                // Close together is also closer to the men behind.
                Line::Midfield => 79.0 - tactics.line_height + 10.0 * (1.0 - tactics.spread),
                Line::Attack => 62.0,
            };
            let across = player.lane * 19.0 * tactics.spread;
            Vec2::new(depth - player.stays_forward(tactics), CENTRE + across)
        }
    }
}

/// How far towards the middle one of two men on the same flank goes, as a share of his lane.
const GIVES_WAY: f64 = 0.5;

/// A full-back sent forward and the man in front of him are not both of use on the touchline. The
/// man in front comes inside and leaves it to him, unless his role is to stay out there: then it is
/// the full-back who goes past him on the inside.
pub(crate) fn share_the_flanks(attackers: &mut [Player]) {
    const SENT_FORWARD: f64 = 10.0;
    const HUGS_THE_LINE: f64 = 1.1;
    for back in 0..attackers.len() {
        let him = &attackers[back];
        let overlaps = him.line == Line::Defence
            && him.role.depth >= SENT_FORWARD
            && him.lane.abs() * him.role.width > 0.7;
        if !overlaps {
            continue;
        }
        let flank = him.lane.signum();
        let in_front = attackers.iter().position(|mate| {
            mate.line != Line::Defence && mate.lane * flank * mate.role.width > 0.6
        });
        let Some(in_front) = in_front else {
            continue;
        };
        if attackers[in_front].role.width >= HUGS_THE_LINE {
            attackers[back].role.width *= GIVES_WAY;
        } else {
            attackers[in_front].role.width *= GIVES_WAY;
        }
    }
}

/// The attack's own goalkeeper, off his line while his side has the ball far away.
const ENTRY_OF_A_KEEPER: f64 = 14.0;

/// Where a player is as the scene opens.
pub(crate) fn opening(player: &Player, side: Side, tactics: &Tactics, opening: Opening) -> Vec2 {
    match opening {
        // Whoever a set piece wants elsewhere is sent there by it.
        Opening::Settled | Opening::Corner { .. } | Opening::FreeKick { .. } | Opening::Penalty => {
            settled(player, side, tactics)
        }
        Opening::Turnover { at } => match side {
            Side::Attack => just_won_it(player, at, tactics),
            Side::Defence => just_lost_it(player, at, tactics),
        },
        Opening::FromTheBack => with_the_ball_at_the_back(player, side, tactics),
        Opening::InMidfield { at } => {
            let here = with_the_ball_at_the_back(player, side, tactics);
            let there = settled(player, side, tactics);
            here + (there - here) * share_of_the_way(at)
        }
    }
}

/// Where the ball is as a side starts from its own goal, metres from its goal line.
pub(crate) const AT_THE_BACK: f64 = 7.0;

/// A player's place while the attack's goalkeeper has the ball. The side building spreads out as
/// wide and as long as it can, to have a free man somewhere; the other stands in three lines close
/// to each other, further up the pitch the higher it presses.
pub(crate) fn with_the_ball_at_the_back(player: &Player, side: Side, tactics: &Tactics) -> Vec2 {
    let wide = player.lane.abs() > 0.7;
    match side {
        Side::Attack => {
            let (x, spread) = match player.line {
                Line::Goalkeeper => (AT_THE_BACK - 1.0, 0.0),
                Line::Defence if wide => (24.0, 31.0),
                // Either side of the box.
                Line::Defence => (13.0, 45.0),
                Line::Midfield if player.lane == 0.0 => (27.0, 0.0),
                Line::Midfield => (40.0, 30.0),
                Line::Attack => (56.0 + 0.5 * player.role.depth, 31.0),
            };
            // A full-back sent forward still starts the move behind the midfield.
            let ahead = if player.line == Line::Attack {
                0.0
            } else {
                0.6 * player.ahead + 0.25 * player.role.depth
            };
            Vec2::new(x + ahead, CENTRE + player.lane * spread * tactics.width)
        }
        Side::Defence => {
            // The whole block goes up with the men who press.
            let up = tactics.line_height + 0.3 * (32.0 - tactics.press_from);
            let x = match player.line {
                Line::Goalkeeper => 98.0,
                Line::Defence => 66.0 - up,
                Line::Midfield => 51.0 - up,
                Line::Attack => (tactics.press_from + 5.0).max(23.0),
            };
            let across = player.lane * 20.0 * tactics.spread;
            Vec2::new(x - player.stays_forward(tactics), CENTRE + across)
        }
    }
}

/// How far from its own goal to the final third a side has come, 0 to 1.
fn share_of_the_way(ball: Vec2) -> f64 {
    ((ball.x - AT_THE_BACK) / (ENTRY - AT_THE_BACK)).clamp(0.0, 1.0)
}

/// The side that has just won the ball was defending: narrow, behind it, its forwards left up.
fn just_won_it(player: &Player, ball: Vec2, tactics: &Tactics) -> Vec2 {
    let ahead = match player.line {
        Line::Goalkeeper => return Vec2::new((ball.x - 25.0).clamp(3.0, 14.0), CENTRE),
        Line::Defence => -8.0,
        Line::Midfield => 2.0 + player.stays_forward(tactics),
        Line::Attack => 20.0 + player.role.depth,
    };
    let across = CENTRE + player.lane * 19.0;
    Vec2::new(ball.x + ahead, across + 0.3 * (ball.y - CENTRE))
}

/// The side that has just lost it was attacking: wide, its full-backs up, and only the centre-backs
/// and the holding midfielder behind the ball. That is the room a counter-attack has.
fn just_lost_it(player: &Player, ball: Vec2, tactics: &Tactics) -> Vec2 {
    let wide = player.lane.abs() > 0.7;
    // Whoever had been sent forward is caught there; whoever was told to stay is not.
    let up = 0.8 * player.goes_forward(tactics);
    let behind = match player.line {
        Line::Goalkeeper => return Vec2::new((ball.x + 55.0).min(99.0), CENTRE),
        Line::Defence if wide => -4.0,
        Line::Defence => 24.0 - 0.5 * tactics.line_height,
        Line::Midfield if player.lane == 0.0 => 4.0,
        Line::Midfield => -7.0,
        Line::Attack => -14.0,
    };
    let across = CENTRE + player.lane * 25.0;
    let up = if player.line == Line::Attack { 0.0 } else { up };
    Vec2::new(ball.x + behind - up, across + 0.2 * (ball.y - CENTRE))
}

/// A player's place in the shape with the ball at `ball`, for one the play is not near.
fn place(agent: &Agent, ball: Vec2) -> Vec2 {
    let x = match (agent.side, agent.line) {
        (Side::Attack, Line::Goalkeeper) => (ball.x - 50.0).clamp(4.0, ENTRY_OF_A_KEEPER),
        (Side::Attack, Line::Defence) => (ball.x - 24.0).min(60.0) + agent.ahead,
        (Side::Attack, Line::Midfield) => (ball.x - 8.0).min(76.0) + agent.ahead,
        (Side::Attack, Line::Attack) => ball.x + 8.0,
        (Side::Defence, Line::Goalkeeper) => 101.5,
        (Side::Defence, Line::Defence) => (ball.x + 14.0).min(92.0),
        (Side::Defence, Line::Midfield) => (ball.x + 6.0).min(86.0) - agent.ahead,
        (Side::Defence, Line::Attack) => (ball.x - 12.0).clamp(35.0, 66.0),
    };
    let y = agent.anchor.y + 0.25 * (ball.y - CENTRE);
    kept_on_the_pitch(Vec2::new(x.max(3.0), y))
}

/// How a side closes up around the ball: across the pitch it keeps to a band that slides with it, so
/// that with the ball on one flank the men of the other come in.
struct Band {
    /// Metres each way from its middle.
    half: f64,
    /// How much of the ball's way across its middle goes along.
    slides: f64,
    /// How much of the way out of it a man who has reason to go still goes.
    lets_out: f64,
}

/// Real sides stand 52 metres across with the ball and 39 without it on average (Zhang, LJMU 2022).
const WITH_THE_BALL: Band = Band {
    half: 18.0,
    slides: 0.3,
    lets_out: 0.4,
};
const WITHOUT_IT: Band = Band {
    half: 25.0,
    slides: 0.5,
    lets_out: 0.5,
};

impl Band {
    fn keeps(&self, y: f64, ball: Vec2, wide: f64) -> f64 {
        let middle = CENTRE + self.slides * (ball.y - CENTRE);
        let half = self.half * wide;
        let out = y - middle;
        middle + out.clamp(-half, half) + self.lets_out * (out - out.clamp(-half, half))
    }
}

impl<R: Rng> Scene<'_, R> {
    /// `place`, no further from the ball's side of the pitch than a side that keeps together allows.
    pub(crate) fn close_to_the_others(&self, index: usize, place: Vec2) -> Vec2 {
        let agent = &self.agents[index];
        let (band, wide) = match agent.side {
            Side::Attack => (
                &WITH_THE_BALL,
                self.attack.width * agent.role.width.max(1.0),
            ),
            Side::Defence => (&WITHOUT_IT, self.defence.spread),
        };
        Vec2::new(place.x, band.keeps(place.y, self.ball.at, wide))
    }

    /// How far a move from the back has come, 0 at its own goal and 1 at the final third, where
    /// every attack has the same shape. 1 in a scene that did not start there.
    fn up_the_pitch(&self, ball: Vec2) -> f64 {
        if self.builds_up {
            share_of_the_way(ball)
        } else {
            1.0
        }
    }

    /// A player's place in the shape with the ball at `ball`.
    pub(crate) fn place_of(&self, index: usize, ball: Vec2) -> Vec2 {
        let agent = &self.agents[index];
        let up = self.up_the_pitch(ball);
        if up >= 1.0 {
            return place(agent, ball);
        }
        let there = place(agent, Vec2::new(ENTRY, ball.y));
        // The side without the ball slides across with it, the other keeps its width.
        let slides = if agent.side == Side::Defence {
            0.35
        } else {
            0.0
        };
        let here = agent.at_the_back + Vec2::new(0.0, slides * (ball.y - CENTRE));
        kept_on_the_pitch(here + (there - here) * up)
    }

    /// Around where an attacker near the play looks for space.
    pub(crate) fn home(&self, index: usize) -> Vec2 {
        let agent = &self.agents[index];
        // With the ball in the air they move up to where it comes down.
        let ball = if self.builds_up {
            self.ball_in(0.5)
        } else {
            self.ball.at
        };
        let up = self.up_the_pitch(ball);
        if up < 1.0 {
            let place = agent.at_the_back + (agent.anchor - agent.at_the_back) * up;
            return self.close_to_the_others(index, place);
        }
        // The shape moves up with the ball. On the break they go ahead of it rather than wait.
        let moved = ball.x - ENTRY;
        let further = if moved > 0.0 {
            0.8 * moved
        } else {
            moved + 14.0 * self.hurry()
        };
        self.close_to_the_others(index, agent.anchor + Vec2::new(further, 0.0))
    }

    pub(crate) fn keep_shape(&mut self, index: usize) {
        let ball = self.ball_in(0.5);
        let furthest = self.offside_line() - 1.0;
        let now = self.now;
        let hurry = self.hurry();
        let mut target = self.place_of(index, ball);
        if self.agents[index].side == Side::Defence {
            target = self.with_the_line(index, target);
        }
        if self.gets_back_onside(index) {
            return;
        }
        let agent = &mut self.agents[index];
        if agent.side == Side::Attack && !agent.goalkeeper {
            target.x = target.x.min(furthest);
        }
        let breaking = agent.side == Side::Attack && agent.joins_a_break() && hurry > 0.5;
        agent.urgency = if let Some(gets_back) = agent.gets_back(target) {
            gets_back
        } else if breaking && agent.at.x < target.x {
            // A break is joined at a run or not at all.
            0.8 + 0.2 * agent.skills.teamwork
        } else {
            (agent.at.distance(target) / 14.0).clamp(0.3, 0.75)
        };
        agent.target = target;
        agent.running_behind = false;
        agent.thinks_at = now + 0.5;
    }

    /// Picks, on each side, the players the play is near, as many as are to think. The others, if any,
    /// keep the shape.
    pub(crate) fn find_who_is_involved(&mut self) {
        if self.now < self.looks_again_at {
            return;
        }
        self.looks_again_at = self.now + LOOK_AGAIN;
        self.is_the_goalkeeper_involved();
        self.follow_the_leaders();
        self.call_the_line();
        for side in [Side::Attack, Side::Defence] {
            let mut near: Vec<(usize, f64)> = self
                .agents
                .iter()
                .enumerate()
                .filter(|(_, agent)| agent.side == side && !agent.goalkeeper)
                .map(|(index, agent)| (index, remoteness(agent, self.ball.at)))
                .collect();
            near.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (rank, (index, _)) in near.into_iter().enumerate() {
                let close = self.agents[index].at.distance(self.ball.at) < 9.0;
                let involved = rank < self.thinking || close;
                let agent = &mut self.agents[index];
                if involved && !agent.involved {
                    agent.thinks_at = self.now;
                }
                agent.involved = involved;
            }
        }
    }
}

impl<R: Rng> Scene<'_, R> {
    /// The attack's own goalkeeper is one more man to pass to while the ball is near him.
    fn is_the_goalkeeper_involved(&mut self) {
        let near = self.builds_up && self.ball.at.x < 40.0;
        for agent in &mut self.agents {
            if agent.goalkeeper && agent.side == Side::Attack {
                agent.involved = near;
            }
        }
    }
}

/// How far a player is from having a part in the play, in metres. Those between the ball and the
/// goal count as nearer, and one already in it stays unless another is clearly nearer.
fn remoteness(agent: &Agent, ball: Vec2) -> f64 {
    let behind = (ball.x - agent.at.x).max(0.0);
    let already = if agent.involved { 5.0 } else { 0.0 };
    agent.at.distance(ball) + 1.2 * behind - already
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Role;
    use crate::squads::{even_side, setup};

    /// How far from the middle the attack's left-back and left winger go, in these roles.
    fn left_flank(back: Role, winger: Role) -> (f64, f64) {
        let mut side = even_side(70.0);
        for player in &mut side {
            match player.name.as_str() {
                "LB" => player.role = back,
                "LW" => player.role = winger,
                _ => {}
            }
        }
        let scene = setup(&side, &even_side(70.0), 0);
        let from_the_middle = |name: &str| {
            let player = scene.attackers.iter().find(|p| p.name == name);
            player.map_or(0.0, |p| {
                (settled(p, Side::Attack, &scene.attack).y - CENTRE).abs()
            })
        };
        (from_the_middle("LB"), from_the_middle("LW"))
    }

    /// Given a full-back sent forward behind a winger with no role,
    /// When the side takes its shape,
    /// Then the winger comes inside and leaves him the flank.
    #[test]
    fn a_winger_leaves_the_flank_to_a_full_back_who_comes_up() {
        let (_, alone) = left_flank(Role::STANDARD, Role::STANDARD);
        let (back, winger) = left_flank(Role::ATTACKING_BACK, Role::STANDARD);
        assert!(winger < alone - 8.0, "{winger} m against {alone}");
        assert!(back > winger + 8.0, "{back} m and {winger}");
    }

    /// Given the same full-back behind a winger told to stay wide,
    /// When the side takes its shape,
    /// Then it is the full-back who goes inside.
    #[test]
    fn a_full_back_goes_inside_a_winger_who_stays_wide() {
        let (back, winger) = left_flank(Role::ATTACKING_BACK, Role::WIDE_FORWARD);
        assert!(winger > back + 8.0, "{winger} m and {back}");
    }
}
