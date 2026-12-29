//! Many scenes at once: what an average attack produces, and what each attribute changes in it.

use std::collections::HashMap;
use std::thread;

use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::model::{Attribute, Attributes, Line, Player, Setup};
use crate::sim::{play, Outcome, SceneResult, SceneStats};
use crate::squads::{even_side, setup};

/// The ratings of a player by name, rounded.
pub(crate) fn ratings(attributes: &Attributes) -> Vec<(&'static str, u8)> {
    Attribute::ALL
        .iter()
        .map(|attribute| (attribute.name(), attributes.get(*attribute) as u8))
        .collect()
}

/// The sum of many scenes.
#[derive(Debug, Clone, Default)]
pub struct Totals {
    pub scenes: u32,
    pub outcomes: HashMap<Outcome, u32>,
    pub sum: SceneStats,
}

impl Totals {
    pub fn add(&mut self, result: &SceneResult) {
        self.scenes += 1;
        *self.outcomes.entry(result.outcome).or_default() += 1;
        add_stats(&mut self.sum, &result.stats);
    }

    fn merge(&mut self, other: &Totals) {
        self.scenes += other.scenes;
        for (outcome, count) in &other.outcomes {
            *self.outcomes.entry(*outcome).or_default() += count;
        }
        add_stats(&mut self.sum, &other.sum);
    }

    /// The share of the scenes that ended this way.
    pub fn share(&self, outcome: Outcome) -> f64 {
        f64::from(self.outcomes.get(&outcome).copied().unwrap_or(0)) / f64::from(self.scenes.max(1))
    }

    pub fn each(&self, total: f64) -> f64 {
        total / f64::from(self.scenes.max(1))
    }
}

/// `part` of `whole`, 0 when there was none.
pub fn rate(part: u32, whole: u32) -> f64 {
    if whole == 0 {
        0.0
    } else {
        f64::from(part) / f64::from(whole)
    }
}

fn add_stats(sum: &mut SceneStats, one: &SceneStats) {
    macro_rules! add { ($($field:ident),+ $(,)?) => { $(sum.$field += one.$field;)+ } }
    add!(
        seconds,
        decisions,
        mates,
        mates_seen,
        worth_missed,
        passes,
        passes_expected,
        passes_received,
        through_balls,
        through_balls_received,
        lofted,
        lofted_received,
        crosses,
        headers_won,
        aerial_duels,
        tackles_tried,
        men_beaten,
        miscontrols,
        runs,
        shots,
        on_target,
        blocked,
        chance_quality,
        best_chance,
        spilled,
        energy_used,
        reached_final_third,
        reached_the_box,
        lost_at_the_back,
        long_kicks,
        penalties,
    );
}

/// Plays `scenes` scenes, each on its own seed, over the machine's cores. `setup_of` is asked for
/// the setup of each, so a run can go round the carriers. The totals do not depend on the cores.
pub fn run(scenes: u32, seed: u64, setup_of: impl Fn(u32) -> Setup + Sync) -> Totals {
    let workers = thread::available_parallelism().map_or(1, |n| n.get() as u32);
    let one_worker = |worker: u32| {
        let mut totals = Totals::default();
        for scene in (worker..scenes).step_by(workers as usize) {
            let mut rng = StdRng::seed_from_u64(seed.wrapping_add(u64::from(scene)));
            totals.add(&play(&setup_of(scene), &mut rng));
        }
        totals
    };
    let mut totals = Totals::default();
    thread::scope(|scope| {
        let one_worker = &one_worker;
        let running: Vec<_> = (0..workers)
            .map(|worker| scope.spawn(move || one_worker(worker)))
            .collect();
        for worker in running {
            match worker.join() {
                Ok(part) => totals.merge(&part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    totals
}

/// Whose attribute a sweep changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Attack,
    Defence,
    Goalkeeper,
}

/// Scenes between two sides of 70s, one group of players with `attribute` at `rating`.
pub fn with_attribute(scenes: u32, whose: Whose, attribute: Attribute, rating: f64) -> Totals {
    let change = |side: &mut Vec<Player>, goalkeeper: bool| {
        for player in side
            .iter_mut()
            .filter(|player| (player.line == Line::Goalkeeper) == goalkeeper)
        {
            player.attributes = player.attributes.with(attribute, rating);
        }
    };
    let (mut attack, mut defence) = (even_side(70.0), even_side(70.0));
    match whose {
        Whose::Attack => change(&mut attack, false),
        Whose::Defence => change(&mut defence, false),
        Whose::Goalkeeper => change(&mut defence, true),
    }
    run(scenes, 1, |scene| setup(&attack, &defence, scene as usize))
}
