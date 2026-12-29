//! The offside line: who is beyond it, who thinks he is not, and the back line that steps up to
//! leave a man there.

use rand::Rng;

use crate::ball::Travel;
use crate::math::{chance, normal, Vec2};
use crate::model::{Line, PITCH_LENGTH};
use crate::sim::{Scene, Side};

/// How far beyond the line a man has to be for the flag to go up, in metres.
const DAYLIGHT: f64 = 0.2;
/// Metres between the ball and a back line that has stepped up, with nothing said about its height.
const BEHIND_THE_BALL: f64 = 8.0;
/// Seconds between a passer's look at the line and the ball leaving his foot.
const SEEN_AND_KICKED: f64 = 0.5;

impl<R: Rng> Scene<'_, R> {
    /// How far up an attacker may stand: level with the second last opponent or with the ball, and
    /// anywhere in his own half.
    pub(crate) fn offside_line(&self) -> f64 {
        self.line_and_its_pace().0
    }

    /// The offside line, and how fast it is moving towards the defended goal.
    pub(crate) fn line_and_its_pace(&self) -> (f64, f64) {
        let nobody = (0.0, 0.0);
        let (mut last, mut second) = (nobody, nobody);
        for opponent in self.opponents() {
            let his = (opponent.at.x, opponent.velocity.x);
            if his.0 > last.0 {
                second = last;
                last = his;
            } else if his.0 > second.0 {
                second = his;
            }
        }
        let ball = self
            .ball
            .carrier()
            .map_or(0.0, |c| self.agents[c].velocity.x);
        [(self.ball.at.x, ball), (PITCH_LENGTH / 2.0, 0.0)]
            .into_iter()
            .fold(
                second,
                |line, other| if other.0 > line.0 { other } else { line },
            )
    }

    /// Nobody begins an attack beyond the line, however high the other side holds it.
    pub(crate) fn start_onside(&mut self) {
        let line = self.offside_line();
        for agent in self.agents.iter_mut().filter(|a| a.side == Side::Attack) {
            agent.at.x = agent.at.x.min(line - 0.5);
            agent.target.x = agent.target.x.min(line - 0.5);
        }
    }

    /// Notes who stands beyond the line as an attacker plays the ball. That moment is what counts,
    /// however onside they are by the time it reaches them.
    pub(crate) fn note_who_is_offside(&mut self, played_by: usize) {
        let line = self.offside_line();
        for (index, agent) in self.agents.iter_mut().enumerate() {
            agent.offside =
                agent.side == Side::Attack && index != played_by && agent.at.x > line + DAYLIGHT;
        }
    }

    /// A defender has played the ball: nobody is offside from it.
    pub(crate) fn all_onside(&mut self) {
        for agent in &mut self.agents {
            agent.offside = false;
        }
    }

    pub(crate) fn is_beyond_the_line(&self, index: usize) -> bool {
        self.agents[index].at.x > self.offside_line() + DAYLIGHT
    }

    /// Whether the player on the ball takes a mate for offside. He has the ball to watch as well, so
    /// what he judges by is how things stood a moment ago: a man on the run looks onside for longer
    /// than he is, and more so with the line coming the other way. Vision shortens the moment,
    /// pressure lengthens it.
    pub(crate) fn takes_him_for_offside(&mut self, passer: usize, mate: usize) -> bool {
        if self.agents[mate].knows_he_is_offside {
            return true;
        }
        let pressure = self.felt_pressure(passer);
        let (line, line_pace) = self.line_and_its_pace();
        let (me, him) = (&self.agents[passer], &self.agents[mate]);
        let looked = SEEN_AND_KICKED - 0.8 * me.skills.vision
            + pressure * (0.2 - 0.25 * me.skills.composure).max(0.0);
        let beyond = him.at.x - line - (him.velocity.x - line_pace) * looked.clamp(0.05, 0.9);
        let away = me.at.distance(him.at);
        let roughly = (0.25 + 0.012 * away) * (1.0 - 0.9 * me.skills.vision);
        beyond + normal(self.rng) * roughly > DAYLIGHT
    }

    /// How many seconds old an attacker's idea of the line is.
    pub(crate) fn looked_at_the_line_ago(&self, index: usize) -> f64 {
        (0.3 - 0.6 * self.agents[index].skills.positioning).max(0.05)
    }

    /// Whether an attacker beyond the line has seen it and is on his way back, at a run when he is
    /// well past it. Positioning is how soon he sees it; until he does he goes on with what he had
    /// in mind. Somebody on his way back does not ask for the ball. When a ball already
    /// played is about to go past him he will be level without moving, and he goes with it instead of back to meet it.
    pub(crate) fn gets_back_onside(&mut self, index: usize) -> bool {
        const WELL_PAST_IT: f64 = 1.0;
        /// Seconds.
        const A_LITTLE_LATER: f64 = 0.8;
        let on_its_way = self.ball.carrier().is_none();
        let goes_past = self.ball_in(A_LITTLE_LATER).x;
        let agent = &self.agents[index];
        if agent.side != Side::Attack || agent.goalkeeper {
            return false;
        }
        let (line, line_pace) = self.line_and_its_pace();
        let beyond = agent.at.x - (line - line_pace * self.looked_at_the_line_ago(index));
        let sees_it = agent.knows_he_is_offside
            || chance(self.rng, 0.55 + 1.2 * self.agents[index].skills.positioning);
        let agent = &mut self.agents[index];
        agent.knows_he_is_offside = beyond > DAYLIGHT && sees_it;
        if !agent.knows_he_is_offside {
            return false;
        }
        if on_its_way && agent.at.x < goes_past {
            agent.target = agent.at + Vec2::new(4.0, 0.0);
            agent.urgency = 0.6;
        } else {
            agent.target = Vec2::new(line - 1.0, agent.at.y);
            agent.urgency = if beyond > WELL_PAST_IT { 1.0 } else { 0.7 };
        }
        agent.running_behind = false;
        agent.thinks_at = self.now + 0.2;
        true
    }

    /// Whether a man who was beyond the line when the ball was played lets it go, because he has seen
    /// it and there is a team-mate who may take it instead.
    pub(crate) fn leaves_it_to_a_mate(&mut self, index: usize) -> bool {
        const AS_NEAR_AS: f64 = 9.0;
        if !self.agents[index].offside {
            return false;
        }
        let at = self.meets_the_ball(index).0;
        let somebody_else = self.agents.iter().any(|mate| {
            mate.side == Side::Attack && !mate.offside && mate.at.distance(at) < AS_NEAR_AS
        });
        let sees_it = 0.35 + 0.8 * self.agents[index].skills.positioning;
        if !somebody_else || !chance(self.rng, sees_it) {
            return false;
        }
        self.agents[index].knows_he_is_offside = true;
        if let Travel::Rolling { meant_for, .. } = &mut self.ball.travel {
            // It is anybody's now, as long as he keeps away from it.
            *meant_for = None;
        }
        true
    }

    /// Whether the back line can go up without the ball being played in behind it: it is on its way
    /// back, or with a man who has his back to goal or an opponent on him.
    fn cannot_be_played_behind(&self) -> bool {
        match self.ball.travel {
            Travel::Held(carrier) => {
                self.agents[carrier].facing.x < 0.0 || self.felt_pressure(carrier) > 0.6
            }
            Travel::Rolling { velocity, .. } => velocity.x < -2.0,
            Travel::InTheAir { .. } => false,
        }
    }

    /// One of the four calls the line, the one who leads best: up, when the ball cannot be played in
    /// behind. A side told to hold a high line also stays up when it can, and lives with what
    /// happens when somebody gets through. How often he sees the moment is his leadership and
    /// positioning.
    pub(crate) fn call_the_line(&mut self) {
        // Three left up front is a side in its shape; more behind the ball is one caught out.
        const CAUGHT_OUT: f64 = 0.55;
        const TOO_NEAR_THEIR_GOAL: f64 = 88.0;
        self.line_called = None;
        let ball = self.ball.at;
        let not_now = self.builds_up && ball.x < self.defence.press_from.max(35.0);
        if not_now || ball.x > TOO_NEAR_THEIR_GOAL || self.hurry() > CAUGHT_OUT {
            return;
        }
        let back_line = self.opponents().filter(|a| a.line == Line::Defence);
        let Some(caller) = back_line.max_by(|a, b| a.own.leadership.total_cmp(&b.own.leadership))
        else {
            return;
        };
        let sees_it = 0.7 + 0.6 * caller.own.leadership + 0.4 * caller.skills.positioning;
        let dares = if self.cannot_be_played_behind() {
            1.0
        } else {
            (self.defence.line_height / 12.0).clamp(0.0, 0.9)
        };
        if chance(self.rng, sees_it * dares) {
            let gap = (BEHIND_THE_BALL - 0.3 * self.defence.line_height).max(5.0);
            self.line_called = Some(ball.x + gap);
        }
    }

    /// `target`, or as far up as the line has been called if this defender goes with it. All four
    /// have to: one who does not see it, or does not play for the others, stays back and plays
    /// everybody onside.
    pub(crate) fn with_the_line(&mut self, index: usize, target: Vec2) -> Vec2 {
        if self.agents[index].line != Line::Defence {
            return target;
        }
        let Some(line) = self.line_called.filter(|line| *line < target.x) else {
            return target;
        };
        let skills = &self.agents[index].skills;
        let goes =
            0.8 + 0.5 * skills.positioning + 0.5 * skills.teamwork - 0.3 * self.weariness(index);
        if chance(self.rng, goes) {
            Vec2::new(line, target.y)
        } else {
            target
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::model::Attribute;
    use crate::squads::{even_side, setup};

    /// How often, over many looks at the same moment, a passer takes for onside a man who has just
    /// run past the line.
    fn fooled_by_a_runner(vision: f64) -> f64 {
        const RUNNER: usize = 1;
        const PASSER: usize = 4;
        let mut attack = even_side(70.0);
        for player in &mut attack {
            player.attributes = player.attributes.with(Attribute::Vision, vision);
        }
        let mut rng = StdRng::seed_from_u64(1);
        let scene = setup(&attack, &even_side(70.0), PASSER);
        let mut scene = Scene::new(&scene, &mut rng, None);
        let line = scene.offside_line();
        scene.agents[RUNNER].at = Vec2::new(line + 2.0, 34.0);
        scene.agents[RUNNER].velocity = Vec2::new(5.0, 0.0);
        let looks = 2_000;
        let fooled = (0..looks)
            .filter(|_| !scene.takes_him_for_offside(PASSER, RUNNER))
            .count();
        fooled as f64 / f64::from(looks)
    }

    /// Given a man who has run two metres past the line,
    /// When passers with poor and with good vision look at him,
    /// Then the good ones are fooled less often, and the poor ones are not always wrong.
    #[test]
    fn vision_sees_who_is_offside() {
        let (poor, good) = (fooled_by_a_runner(50.0), fooled_by_a_runner(90.0));
        assert!(good < 0.7 * poor && poor < 1.0, "{poor:.3} -> {good:.3}");
    }

    /// Over many looks at the same moment, how often a forward standing three metres past the line
    /// sees it. When he does he runs back, and the man on the ball does not look for him.
    fn sees_he_is_beyond(positioning: f64) -> f64 {
        const FORWARD: usize = 1;
        const PASSER: usize = 4;
        let mut attack = even_side(70.0);
        for player in &mut attack {
            player.attributes = player.attributes.with(Attribute::Positioning, positioning);
        }
        let mut rng = StdRng::seed_from_u64(1);
        let scene = setup(&attack, &even_side(70.0), PASSER);
        let mut scene = Scene::new(&scene, &mut rng, None);
        let line = scene.offside_line();
        scene.agents[FORWARD].at = Vec2::new(line + 3.0, 34.0);
        let looks = 2_000;
        let mut seen = 0;
        for _ in 0..looks {
            scene.agents[FORWARD].knows_he_is_offside = false;
            if scene.gets_back_onside(FORWARD) {
                seen += 1;
                let forward = &scene.agents[FORWARD];
                assert!(forward.target.x < line && forward.urgency > 0.99);
                assert!(scene.takes_him_for_offside(PASSER, FORWARD));
            }
        }
        f64::from(seen) / f64::from(looks)
    }

    /// Given a forward well past the line,
    /// When he reads the game well and when he does not,
    /// Then he sees it sooner in the first case; once he has, he runs back and is not passed to.
    #[test]
    fn a_forward_who_reads_the_game_sees_that_he_is_offside() {
        let (poor, good) = (sees_he_is_beyond(50.0), sees_he_is_beyond(90.0));
        assert!(good > 1.5 * poor && poor > 0.0, "{poor:.2} -> {good:.2}");
    }
}
