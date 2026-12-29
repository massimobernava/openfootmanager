//! The prototype's tools: `view` writes a page to watch scenes in, `attributes` measures what each
//! attribute changes. Developer output, in English.

mod examples;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use match_scene::duel::{goals_at_level, Duel};
use match_scene::lab::{rate, run, with_attribute, Totals, Whose};
use match_scene::model::{Attribute, Opening, Setup, Tactics};
use match_scene::squads::{
    counter, even_side, from_the_back, high_press, in_midfield, set_piece, setup, won_at,
};
use match_scene::{Outcome, Vec2};

#[derive(Parser)]
#[command(
    name = "ofm-scene-lab",
    about = "Prototype of the spatial attack scene"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a self-contained page with recorded scenes
    View {
        #[arg(long)]
        out: PathBuf,
        /// Scenes for each example
        #[arg(long, default_value_t = 8)]
        scenes: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Compare settled attacks with counter-attacks
    Openings {
        #[arg(short = 'n', long, default_value_t = 10_000)]
        scenes: u32,
    },
    /// One moment of play on its own, his ratings against his opponent's
    Duels,
    /// Turn one tactical dial at a time and report what it buys and what it costs
    Dials {
        #[arg(short = 'n', long, default_value_t = 14_000)]
        scenes: u32,
    },
    /// Raise one attribute at a time from 70 to 88 and report what changes
    Attributes {
        #[arg(short = 'n', long, default_value_t = 10_000)]
        scenes: u32,
        /// Only this attribute, by name
        #[arg(long)]
        only: Option<String>,
    },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Command::View { out, scenes, seed } => {
            let page = match_scene::page::html(&examples::all(scenes, seed))?;
            std::fs::write(&out, page)?;
            eprintln!("viewer: {}", out.display());
        }
        Command::Openings { scenes } => report_openings(scenes),
        Command::Duels => report_duels(),
        Command::Dials { scenes } => report_dials(scenes),
        Command::Attributes { scenes, only } => report_attributes(scenes, only.as_deref()),
    }
    Ok(())
}

/// What each attribute is there to change, read off the scenes.
fn signature(attribute: Attribute, whose: Whose) -> (&'static str, fn(&Totals) -> f64) {
    match (attribute, whose) {
        (Attribute::Vision, _) => ("mates noticed", |t| rate(t.sum.mates_seen, t.sum.mates)),
        (Attribute::Passing, _) => ("ground passes in", |t| {
            let along_the_ground = t.sum.passes - t.sum.lofted;
            let received = t.sum.passes_received - t.sum.lofted_received;
            rate(received, along_the_ground)
        }),
        (Attribute::Shooting, _) => ("shots on target", |t| rate(t.sum.on_target, t.sum.shots)),
        (Attribute::Decisions, _) => ("worth missed a choice", |t| {
            t.sum.worth_missed / f64::from(t.sum.decisions.max(1))
        }),
        (Attribute::Teamwork, Whose::Attack) => {
            ("runs in behind", |t| t.each(f64::from(t.sum.runs)))
        }
        (Attribute::Aerial, Whose::Attack) => ("headers won", |t| {
            rate(t.sum.headers_won, t.sum.aerial_duels)
        }),
        (Attribute::Stamina, _) => ("energy used", |t| t.each(t.sum.energy_used)),
        (Attribute::Dribbling | Attribute::Agility | Attribute::Strength, Whose::Attack) => {
            ("tackles ridden", |t| {
                rate(t.sum.men_beaten, t.sum.tackles_tried)
            })
        }
        (Attribute::Composure, _) => ("miscontrols", |t| t.each(f64::from(t.sum.miscontrols))),
        (Attribute::Tackling | Attribute::Strength, _) => ("tackles won", |t| {
            t.share(Outcome::Tackled) * f64::from(t.scenes) / f64::from(t.sum.tackles_tried.max(1))
        }),
        (Attribute::Aggression, _) => ("tackles tried", |t| t.each(f64::from(t.sum.tackles_tried))),
        (Attribute::Handling, _) => ("spilled", |t| t.each(f64::from(t.sum.spilled))),
        (Attribute::Reflexes, _) => ("goals from on target", |t| {
            t.share(Outcome::Goal) * f64::from(t.scenes) / f64::from(t.sum.on_target.max(1))
        }),
        _ => ("chance quality", |t| t.each(t.sum.chance_quality)),
    }
}

fn report_attributes(scenes: u32, only: Option<&str>) {
    let (attack, defence) = (even_side(70.0), even_side(70.0));
    let base = run(scenes, 1, |scene| setup(&attack, &defence, scene as usize));
    describe(&base);
    println!(
        "\n{:<11} {:<12} {:>8} {:>8}   {:<22} {:>7} {:>7}",
        "group", "70 -> 88", "goals %", "change", "its own measure", "before", "after"
    );
    use Attribute::*;
    let outfield = [
        Pace,
        Stamina,
        Strength,
        Agility,
        Passing,
        Shooting,
        Dribbling,
        Positioning,
        Vision,
        Decisions,
        Composure,
        Teamwork,
        Leadership,
        Aerial,
    ];
    let defending = [
        Pace,
        Stamina,
        Strength,
        Agility,
        Tackling,
        Defending,
        Positioning,
        Aggression,
        Teamwork,
        Leadership,
        Aerial,
    ];
    let goalkeeping = [Handling, Reflexes, Positioning, Agility, Aerial];
    let groups: [(&str, Whose, &[Attribute]); 3] = [
        ("attack", Whose::Attack, &outfield),
        ("defence", Whose::Defence, &defending),
        ("goalkeeper", Whose::Goalkeeper, &goalkeeping),
    ];
    for (name, whose, attributes) in groups {
        let asked = |attribute: &&Attribute| only.is_none_or(|name| name == attribute.name());
        for attribute in attributes.iter().filter(asked) {
            let raised = with_attribute(scenes, whose, *attribute, 88.0);
            let (label, measure) = signature(*attribute, whose);
            let (before, after) = (base.share(Outcome::Goal), raised.share(Outcome::Goal));
            println!(
                "{name:<11} {:<12} {:>8.2} {:>+7.0}%   {label:<22} {:>7.3} {:>7.3}",
                attribute.name(),
                after * 100.0,
                (after / before - 1.0) * 100.0,
                measure(&base),
                measure(&raised),
            );
        }
    }
}

fn report_duels() {
    const RATINGS: [f64; 6] = [1.0, 30.0, 50.0, 70.0, 85.0, 99.0];
    for duel in Duel::ALL {
        println!("\n{duel:?}: % won, his ratings down, his opponent's across");
        println!("{:>6}{}", "", RATINGS.map(|r| format!("{r:>7}")).concat());
        for his in RATINGS {
            let row = RATINGS.map(|theirs| format!("{:>7.1}", 100.0 * duel.won(his, theirs)));
            println!("{his:>6}{}", row.concat());
        }
    }
    println!("\nGoals % of settled attacks with everybody on both sides alike");
    for rating in [40.0, 50.0, 60.0, 70.0, 80.0, 90.0] {
        println!("{rating:>6}{:>7.2}", 100.0 * goals_at_level(rating, 12_000));
    }
}

/// Turns one dial of a side's tactics.
type Turn = fn(&mut Tactics, f64);

/// Each tactical dial turned either way.
const TURNED: [(&str, Turn, f64); 15] = [
    ("wide", |t, to| t.width = to, 1.12),
    ("narrow", |t, to| t.width = to, 0.85),
    ("commits men", |t, to| t.commits = to, 6.0),
    ("keeps men back", |t, to| t.commits = to, -5.0),
    ("careful", |t, to| t.careful = to, 1.3),
    ("takes risks", |t, to| t.careful = to, 0.8),
    ("long balls", |t, to| t.long_balls = to, 1.3),
    ("short passes", |t, to| t.long_balls = to, 0.75),
    ("high line", |t, to| t.line_height = to, 2.5),
    ("low line", |t, to| t.line_height = to, -2.0),
    ("compact", |t, to| t.spread = to, 0.88),
    ("stretched", |t, to| t.spread = to, 1.12),
    ("man to man", |t, to| t.follows_his_man = to, 0.8),
    ("closes down", |t, to| t.closes_down = to, 1.0),
    ("stands off", |t, to| t.closes_down = to, -1.0),
];

fn turned(turn: Turn, to: f64) -> Tactics {
    let mut plays = Tactics::default();
    turn(&mut plays, to);
    plays
}

/// Each dial turned either way, in the four things a side does: attacking a settled defence and on the
/// break, and defending both. Its own goals up and the other's down is a dial that costs nothing.
fn report_dials(scenes: u32) {
    let side = even_side(70.0);
    let plain = Tactics::default();
    println!("Goals % of attacks between two sides of 70s, {scenes} scenes each");
    println!(
        "  {:<16}{:>16}{:>16}{:>18}{:>18}",
        "", "scores settled", "on the break", "concedes settled", "on the break"
    );
    let goals = |on_the_break: bool, attack: Tactics, defence: Tactics| {
        let totals = run(scenes, 1, |scene| {
            let scene = scene as usize;
            let opens = if on_the_break {
                counter(&side, &side, won_at(scene) + Vec2::new(12.0, 0.0))
            } else {
                setup(&side, &side, scene)
            };
            Setup {
                attack,
                defence,
                ..opens
            }
        });
        100.0 * totals.share(Outcome::Goal)
    };
    let plain_and_turned = [("as it comes", plain)]
        .into_iter()
        .chain(TURNED.map(|(name, turn, to)| (name, turned(turn, to))));
    for (name, plays) in plain_and_turned {
        println!(
            "  {name:<16}{:>16.2}{:>16.2}{:>18.2}{:>18.2}",
            goals(false, plays, plain),
            goals(true, plays, plain),
            goals(false, plain, plays),
            goals(true, plain, plays),
        );
    }
    let [wide, narrow] = [1.12, 0.85].map(|to| turned(|t, to| t.width = to, to));
    let [compact, stretched] = [0.88, 1.12].map(|to| turned(|t, to| t.spread = to, to));
    println!(
        "  against a compact side: wide {:.2}, narrow {:.2}; a stretched one: wide {:.2}, narrow {:.2}",
        goals(false, wide, compact),
        goals(false, narrow, compact),
        goals(false, wide, stretched),
        goals(false, narrow, stretched),
    );
}

const SET_PIECES: [(&str, Opening); 4] = [
    (
        "CORNERS",
        Opening::Corner {
            from_the_left: true,
        },
    ),
    (
        "FREE KICKS, 22 metres out",
        Opening::FreeKick {
            at: Vec2::new(83.0, 34.0),
        },
    ),
    (
        "FREE KICKS, out wide",
        Opening::FreeKick {
            at: Vec2::new(86.0, 9.0),
        },
    ),
    ("PENALTIES", Opening::Penalty),
];

fn report_openings(scenes: u32) {
    let side = even_side(70.0);
    println!("SETTLED");
    describe(&run(scenes, 1, |scene| setup(&side, &side, scene as usize)));
    println!("\nCOUNTER-ATTACKS from a side's own half");
    describe(&run(scenes, 1, |scene| {
        counter(&side, &side, won_at(scene as usize))
    }));
    println!("\nFROM MIDFIELD, both sides in place");
    let totals = run(scenes, 1, |scene| {
        in_midfield(&side, &side, won_at(scene as usize) + Vec2::new(8.0, 0.0))
    });
    describe(&totals);
    println!(
        "  final third {:.1}%, box {:.1}%",
        totals.each(f64::from(totals.sum.reached_final_third)) * 100.0,
        totals.each(f64::from(totals.sum.reached_the_box)) * 100.0
    );
    for (name, opening) in SET_PIECES {
        println!("\n{name}");
        describe(&run(scenes, 1, |_| set_piece(&side, &side, opening)));
    }
    for (name, plays) in [
        ("waiting", Tactics::default()),
        ("pressing high", high_press()),
    ] {
        println!("\nFROM THE BACK against a side {name}");
        let totals = run(scenes, 1, |_| from_the_back(&side, &side, plays));
        describe(&totals);
        let share = |count: u32| totals.each(f64::from(count)) * 100.0;
        println!(
            "  final third {:.1}%, box {:.1}%, a shot {:.1}%, lost in own third {:.1}%, long kicks {:.1}%",
            share(totals.sum.reached_final_third),
            share(totals.sum.reached_the_box),
            share(totals.sum.shots),
            share(totals.sum.lost_at_the_back),
            share(totals.sum.long_kicks),
        );
    }
}

fn describe(totals: &Totals) {
    println!("Two sides of 70s, {} scenes", totals.scenes);
    let mut outcomes: Vec<_> = totals.outcomes.keys().copied().collect();
    outcomes.sort_by(|a, b| totals.share(*b).total_cmp(&totals.share(*a)));
    for outcome in outcomes {
        println!(
            "  {:<12} {:>5.1}%",
            format!("{outcome:?}"),
            totals.share(outcome) * 100.0
        );
    }
    let sum = &totals.sum;
    println!(
        "  {:.1}s, {:.2} passes ({:.0}% received, {:.0}% expected), {:.2} through balls, {:.2} crosses, {:.2} shots \
         ({:.0}% on target, {:.0}% blocked), {:.3} chance quality, {:.2} tackles tried",
        totals.each(sum.seconds),
        totals.each(f64::from(sum.passes)),
        rate(sum.passes_received, sum.passes) * 100.0,
        sum.passes_expected / f64::from(sum.passes.max(1)) * 100.0,
        totals.each(f64::from(sum.through_balls)),
        totals.each(f64::from(sum.crosses)),
        totals.each(f64::from(sum.shots)),
        rate(sum.on_target, sum.shots) * 100.0,
        rate(sum.blocked, sum.shots) * 100.0,
        totals.each(sum.chance_quality),
        totals.each(f64::from(sum.tackles_tried)),
    );
}
