//! The prototype's tools: `view` writes a page to watch scenes in, `attributes` measures what each
//! attribute changes. Developer output, in English.

mod examples;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use match_scene::lab::{rate, run, with_attribute, Totals, Whose};
use match_scene::model::{Attribute, Tactics};
use match_scene::squads::{counter, even_side, from_the_back, high_press, setup, won_at};
use match_scene::Outcome;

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
            let examples = serde_json::to_string(&examples::all(scenes, seed))?;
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

fn report_openings(scenes: u32) {
    let side = even_side(70.0);
    println!("SETTLED");
    describe(&run(scenes, 1, |scene| setup(&side, &side, scene as usize)));
    println!("\nCOUNTER-ATTACKS from a side's own half");
    describe(&run(scenes, 1, |scene| {
        counter(&side, &side, won_at(scene as usize))
    }));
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
