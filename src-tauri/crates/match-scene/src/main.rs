//! The prototype's tools: `view` writes a page to watch scenes in, `attributes` measures what each
//! attribute changes. Developer output, in English.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use match_scene::lab::{rate, run, with_attribute, Totals, Whose};
use match_scene::model::{Attribute, Player, Role};
use match_scene::record::Recording;
use match_scene::squads::{counter, even_side, example_attack, setup, winger, won_at};
use match_scene::{play_recorded, Outcome};
use rand::rngs::StdRng;
use rand::SeedableRng;
use serde::Serialize;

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
        #[arg(long, default_value_t = 12)]
        scenes: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Compare settled attacks with counter-attacks
    Openings {
        #[arg(short = 'n', long, default_value_t = 10_000)]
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

#[derive(Serialize)]
struct Example {
    title: &'static str,
    about: &'static str,
    scenes: Vec<Recording>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Command::View { out, scenes, seed } => {
            let examples = serde_json::to_string(&examples(scenes, seed))?;
            // A name with `</script>` in it would close the page's own script.
            let page = include_str!("viewer.html")
                .replace("/*EXAMPLES*/[]", &examples.replace("</", "<\\/"));
            std::fs::write(&out, page)?;
            eprintln!("viewer: {}", out.display());
        }
        Command::Openings { scenes } => report_openings(scenes),
        Command::Attributes { scenes, only } => report_attributes(scenes, only.as_deref()),
    }
    Ok(())
}

fn examples(scenes: u32, seed: u64) -> Vec<Example> {
    let of = |title, about, winger: Player| {
        let (attack, defence) = (example_attack(winger), even_side(70.0));
        // The winger is on the ball: he is the last of the attack line.
        let recorded = (0..scenes)
            .map(|scene| {
                let mut rng = StdRng::seed_from_u64(seed.wrapping_add(u64::from(scene)));
                play_recorded(&setup(&attack, &defence, 2), &mut rng).1
            })
            .collect();
        Example {
            title,
            about,
            scenes: recorded,
        }
    };
    use Attribute::{Agility, Decisions, Dribbling, Pace, Passing, Teamwork, Vision};
    vec![
        counters(scenes, seed),
        of(
            "fast",
            "fastAbout",
            winger("RW", Role::WIDE_FORWARD, &[(Pace, 88.0), (Vision, 50.0)]),
        ),
        of(
            "reader",
            "readerAbout",
            winger(
                "RW",
                Role::INVERTED_WINGER,
                &[
                    (Pace, 62.0),
                    (Vision, 90.0),
                    (Passing, 86.0),
                    (Decisions, 84.0),
                ],
            ),
        ),
        of(
            "dribbler",
            "dribblerAbout",
            winger(
                "RW",
                Role::INSIDE_FORWARD,
                &[(Agility, 90.0), (Dribbling, 90.0), (Teamwork, 45.0)],
            ),
        ),
    ]
}

/// Counter-attacks: half of them as they come, half the next that end in a shot, because most
/// break down before one.
fn counters(scenes: u32, seed: u64) -> Example {
    let winger = winger("RW", Role::WIDE_FORWARD, &[(Attribute::Pace, 88.0)]);
    let (attack, defence) = (example_attack(winger), even_side(70.0));
    let mut played = (0u32..).map(|scene| {
        let mut rng = StdRng::seed_from_u64(seed.wrapping_add(u64::from(scene)));
        play_recorded(
            &counter(&attack, &defence, won_at(scene as usize)),
            &mut rng,
        )
    });
    let as_they_come = scenes / 2;
    let mut recorded: Vec<Recording> = played
        .by_ref()
        .take(as_they_come as usize)
        .map(|(_, recording)| recording)
        .collect();
    recorded.extend(
        played
            .filter(|(result, _)| result.stats.shots > 0)
            .take((scenes - as_they_come) as usize)
            .map(|(_, recording)| recording),
    );
    Example {
        title: "counter",
        about: "counterAbout",
        scenes: recorded,
    }
}

/// What each attribute is there to change, read off the scenes.
fn signature(attribute: Attribute, whose: Whose) -> (&'static str, fn(&Totals) -> f64) {
    match (attribute, whose) {
        (Attribute::Vision, _) => ("mates noticed", |t| rate(t.sum.mates_seen, t.sum.mates)),
        (Attribute::Passing, _) => ("passes received", |t| {
            rate(t.sum.passes_received, t.sum.passes)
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

fn report_openings(scenes: u32) {
    let side = even_side(70.0);
    println!("SETTLED");
    describe(&run(scenes, 1, |scene| setup(&side, &side, scene as usize)));
    println!("\nCOUNTER-ATTACKS from a side's own half");
    describe(&run(scenes, 1, |scene| {
        counter(&side, &side, won_at(scene as usize))
    }));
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
