# Match Simulation

This document describes how OpenFoot Manager simulates football matches. There are two engines. The **live** engine (`live_match/`) plays a match a minute at a time and accepts commands between minutes — substitutions, formation changes, tactical instructions, half-time talks — and depletes condition per minute. The **instant** engine (`engine.rs`) resolves a whole match in one call and takes no commands.

**Every club fixture in the world is played by the live engine**, whether or not anybody is watching. The difference between the player's own match and the other nine on the same date is who is in the dugout, not which engine plays it: an unwatched match simply has an AI manager on both touchlines. Following a competition decides whether the player sees its fixtures, tables and news, not how it is played. A fixture missed before the career began, or stranded in the past, is still settled by a scoreline model (`catchup.rs`), and national teams have a model of their own.

The instant engine is now used only by the tools: `sim-bench` (including its `--phase-sweep` dial table and the control arm of its A/B) and the `sim_lab` developer command. Numbers measured through it describe the same resolution logic but not the same match — no bench, no manager, no per-minute condition.

## Historical Context

The original OFM simulation (documented in `docs/legacy/simulation.rst`) used a detailed event model with 15 pitch zones, transition matrices, and event chains (pass → intercept → foul → free kick). That system tracked possession through a fine-grained state machine.

The current implementation simplifies this to a **5-zone, action-based** model. Rather than modelling individual ball movements across 15 regions with transition matrices, the engine resolves 1–3 **actions per minute** in the current zone, with zone progression driven by action outcomes. This keeps the simulation fast enough for instant mode (a full match in ~2ms) while still producing realistic statistics and event feeds.

---

## Architecture

The simulation lives in the `engine` crate (`src-tauri/crates/engine/`), which is deliberately **decoupled from the domain crate**. It defines its own mirror types (`Position`, `PlayStyle`, `PlayerData`, `TeamData`) so that the engine can be tested and evolved independently.

```
engine/
├── types.rs      — PlayerData, TeamData, MatchConfig, Zone, Side, PlayStyle
├── event.rs      — MatchEvent struct + EventType enum (22 event variants)
├── engine.rs     — Core instant simulation (simulate / simulate_with_rng)
├── report.rs     — MatchReport, TeamStats, PlayerMatchStats, GoalDetail
├── live_match.rs — LiveMatchState for step-by-step simulation
├── ai.rs         — AI manager decision engine
└── lib.rs        — Re-exports
```

The `ofm_core` crate bridges domain ↔ engine:
- `turn.rs` — converts domain types to engine types, runs simulations, applies results back
- `live_match_manager.rs` — wraps `LiveMatchState` with session management, RNG, AI profiles

---

## The Zone Model

The pitch is divided into 5 logical zones, viewed from a neutral perspective:

```
┌──────────┬──────────────┬───────────┬──────────────┬──────────┐
│ HomeBox  │ HomeDefense  │ Midfield  │ AwayDefense  │ AwayBox  │
└──────────┴──────────────┴───────────┴──────────────┴──────────┘
  ← Away attacks this way          Home attacks this way →
```

- **HomeBox / AwayBox** — the penalty areas. When the attacking team reaches the opposing box, a **shot** is resolved.
- **HomeDefense / AwayDefense** — the defensive thirds. Attacking here involves dribbles and tackles against defenders.
- **Midfield** — the contested middle. Possession battles, passes, interceptions happen here.

Zone progression is directional: the ball advances toward the attacking team's target box one zone at a time on successful actions, and retreats on failures.

---

## Minute-by-Minute Flow

Each simulated minute follows this sequence:

1. **Possession tick** — the possessing side's counter increments (used for possession % stats).
2. **1–3 actions** — a random number of actions are resolved in the current zone.
3. **Midfield contest** — after actions, a possession contest occurs. The possessing side's midfield rating is compared against the defending side's. If the defender wins, possession flips and the ball resets to midfield.

### Action Resolution by Zone

| Current Zone | Resolution Function | Key Players | Outcome on Success | Outcome on Failure |
|---|---|---|---|---|
| Own defense (buildup) | `resolve_buildup` | Defenders pass | Ball → Midfield | Interception, possession flips |
| Midfield | `resolve_midfield` | Midfielder vs Midfielder | Ball → Attacking third | Tackle/Interception, may trigger foul |
| Attacking third | `resolve_attacking_third` | Forward vs Defender | Ball → Attacking box | Tackle/Clearance, possible corner (25%), may trigger foul |
| Attacking box | `resolve_shot` | Shooter (any outfield line) vs GK | Goal or save | Shot off/blocked/saved, ball resets to midfield |

### Duels

A duel in midfield or in the attacking third is won with a chance of `own / (own + other)`, where the
attacker's rating is first multiplied by `(own_ovr / other_ovr)^3`, the overall ratings as the two
players are now (`how_much_the_better_man_tells`): between equals it changes nothing, and a man ten
points better wins about 63 of a hundred. Styles, home
advantage and a side short of men multiply the result as they are.

### Shot Resolution

When the ball reaches the attacking box, a shot is taken. This is every shot but a penalty: the finish of a corner or of a free kick near the box goes through here too, so defenders and midfielders can score from those.

The shooter is any outfield player on the pitch, weighted by the line he plays in: 1.0 for a forward, 0.25 for a midfielder, 0.09 for a defender (`SHOT_WEIGHT_*` in `shared.rs`, which gives their source and what they assume). An outfielder who has gone in goal is left out. The striker of a 4-5-1 of equals so scores about 38% of its goals, and `engine/tests/goal_share_tests.rs` pins the shares.

If no goalkeeper is on the pitch, the first player still on it in lineup order stands in goal. He faces every shot, penalty and shootout kick until he leaves or a keeper comes on. If he leaves, the same rule picks his replacement. Both engines count his minutes in goal for the clean sheet. On a save, `ShotSaved` keeps the shooter as the primary player and names the stand-in as the secondary player. A regular keeper's saves keep the secondary player empty.

The assister is a midfielder on the pitch other than the shooter, or any other teammate when there is none. A shooter left alone on the pitch has no assist.

1. **Accuracy check** — base accuracy (configurable, default 22.5%) plus `(shooter_rating - 50) / 200`, from the shooter's `shooting + composure + decisions`, plus `(shooter_ovr - marker_ovr) / 300` and `(assister_ovr - marker_ovr) / 130`, the overall ratings as the players are now, against a defender's. Clamped to 10%–85%.
   - **Miss**: 40% chance the shot is blocked, 60% chance off target.
2. **Conversion check** — base conversion (default 25%, times the defending side's defensive-line modifier and divided by its short-handed cover) plus `(shooter_rating - goalkeeper_rating) / 150`. Clamped to 10%–70%.

Both bases are calibrated (#1132). Between two equal 70-rated sides, 46% of unblocked shots go on target, inside the Premier League's 45.10% over two decades to 49.96% in 2023/24 (premierleague.com, "Season trends: Clinical finishing key to record goals total", 27 May 2024; accuracy excluding blocks). This figure is cited, not derived. No open source gives a league-wide share of shots on target scored, so the conversion base is calibrated instead to the derived goal total: the shipped world's season lands in all five of #1001's scoreline bands (openfootball, CC0), at about 2.9 goals a game. It was set again after #1139's ceiling quantile map put more good players into the world: at 28% a season played 3.1 goals a game, with home clean sheets under their band. `engine/tests/shot_rate_tests.rs` pins both shares.
   - **Score**: Goal event emitted with scorer + assister.
   - **Save**: Shot saved event.

### Foul & Discipline

Fouls can occur after tackles in midfield and the attacking third:

1. **Foul probability** — base 40% (`foul_probability`), scaled by the fouler's `aggression` (`0.6 + aggression / 100 × 0.8`), the `HotHead` / `CoolHead` traits and the defending side's pressing and marking. Every shot also carries a fixed 3.6% chance of a foul in the box.
2. **If foul occurs in the box** → 50% chance of a **penalty** being awarded (`penalty_probability`).
3. **Card probability** — 20% chance of a card per foul, scaled by aggression (`0.5 + aggression / 100`), and a fifth of that for a player already booked. 2% of cards are a straight red.
4. **Second yellow** → automatic red card and sending off.

The card rates are calibrated against CIES Football Observatory Monthly Report n°57 (Poli, Ravenel and Besson, 2020; cited, not derived): the Big Five show 3.39 to 5.27 yellows and 0.12 to 0.27 reds a match. The shipped world shows about 4.0 and 0.21, with about 19% of matches having a red card. Without the booked player's caution, the real yellow rate would send about twice the real number of players off on a second yellow, since fouls fall on the few players in each duel. `engine/tests/card_rate_tests.rs` pins the rates.
5. **Injury** — 3% chance per foul that the fouled player is injured.

Sent-off players are excluded from all future player selection for their team.

#### A player out of position

In a club match a player's match rating carries a factor for the line he plays in, from his familiarity with it (`player_rating::familiarity`, the screens' three words): 1.0 where he is natural, **0.967** where he can play (an alternate, another position in his own line, or a winger at wide midfield on his flank), **0.90** out of position (another line, including a keeper outfield or an outfielder in goal). The live engine applies it at each duel that rates a player through `condition_adjusted_skill`, and to each line's strength (`position_attr_avg`, `line_strength`). Three sites read raw attributes instead, so neither familiarity nor condition reaches them: the header after a cross (aerial against aerial), in-match penalties, and shootout kicks.

`ofm_core/src/turn/squad/familiarity.rs` sets the factors. The line he kicks off in reads his exact slot, so a right-back at left-back pays from the first minute; every other line reads his best familiarity in it, because the engine moves players only between lines (a substitution, a change of shape). The engine's `PlayerData::line_familiarity` defaults to 1.0 in every line, so a caller that does not set it, and the instant engine's synthetic players (sim-bench, the sim lab), play exactly as before. The instant engine's duels ignore it.

The size is calibrated: the largest cost that keeps a shipped-world season's outcomes inside run-to-run noise, and under the AI's own price for the same move (`compatibility_penalty`: 14 points for another line, about twice what 10% of a 70 rating costs). Post-match ratings barely react to it, because the rating counts events (passes, tackles, shots), and a duel lost a little more often moves them little.

#### A side down to ten

In the live engine a player who has left the pitch (`is_on_the_pitch` is the one test for it) costs his side twice:

- **An empty slot in his line.** The midfield rating and the press divide the line's players on the pitch by the line's slots in the side's current shape, so a line one short plays weaker until a change of shape takes the empty slot away. A substitution can't fill it: a sent-off player can't be replaced, and a substitute takes the line of the player he replaces. A line with nobody off is its plain average, whatever the shape names.
- **Ground to cover when it defends.** Its press, its tackles in midfield and the attacking third, and the conversion chance of shots against it are scaled by a cover factor `1 / (1 + 0.7 × players missing)`. A change of shape doesn't lift it: the side is still a man down. Its attacking is untouched.

`engine/tests/short_handed_tests.rs` calibrates both against the literature on red cards. After a red at minute 30, the side left with eleven scores about twice as often (Ridder, Cramer and Hopstaken 1994: ×1.88; Červený, van Ours and van Tuijl 2018: ×2.2). The side down to ten scores about 0.9 times as often, the Ridder end of the band (Ridder: unchanged; Červený: ×0.53). The instant engine (sim-bench, the sim lab) does not model it.

---

## Player Attributes

The engine uses 19 player attributes, grouped into categories:

**Physical**: pace, stamina, strength, agility
**Technical**: passing, shooting, tackling, dribbling, defending
**Mental**: positioning, vision, decisions, composure, aggression, teamwork, leadership
**Goalkeeper**: handling, reflexes, aerial

### Overall Rating

A player's overall rating (OVR) is the mean of the 11 core outfield attributes (pace, stamina, strength, passing, shooting, tackling, dribbling, defending, positioning, vision, decisions).

### Effective Rating

The effective rating accounts for **condition** (stamina/fitness, 0–100):

```
effective_rating = rating × (0.85 + 0.15 × condition / 100)
```

Ten points of condition are worth about one of rating.

---

## Composite Team Ratings

The engine computes team-level ratings from player attributes by position:

| Rating | Source Players | Attributes Used | Weighting |
|---|---|---|---|
| **Defense** | Defenders (70%) + GK (30%) | defending, tackling, positioning, strength | Position average |
| **Midfield** | Midfielders | passing, vision, decisions, stamina | Position average |
| **Attack** | Forwards (75%) + Midfielders (25%) | shooting, dribbling, pace, positioning | Blended average |
| **Goalkeeper** | Goalkeepers | positioning, decisions, pace, strength | Position average |

---

## Play Styles

Each team has a play style that applies multiplicative modifiers to different phases of play:

| Play Style | Midfield | Attack | Defense | Press |
|---|---|---|---|---|
| **Balanced** | 1.00 | 1.00 | 1.00 | 1.00 |
| **Attacking** | 1.00 | **1.22** | 0.95 | 1.00 |
| **Defensive** | 1.00 | 0.93 | **1.12** | 1.00 |
| **Possession** | **1.15** | 0.97 | 1.00 | 1.00 |
| **Counter** | 0.92 | **1.14** | 1.00 | 1.00 |
| **High Press** | 1.00 | 1.00 | 0.96 | **1.20** |

These modifiers are applied to the relevant team rating during action resolution. For example, a Counter team gets a 14% boost to attack rating but an 8% penalty to midfield control.

---

## Phase Blueprint (TacticsConfig)

On top of the play style, each team carries a `TacticsConfig` (mapped from the
domain `TacticsPhaseSettings`) of nine dials. Every dial defaults to a neutral
option that multiplies by ×1.0 — and the transition dials roll nothing — so a
team on its defaults simulates **byte-identically** to the pre-dial engine.

Each dial has exactly one hook and one direction (no opposing effects stacked on
a single dial). The first five are applied in their per-action zone; the rest add
the possession/transition dimension the zones don't cover, hooked into the
per-minute possession contest.

| Dial | Hook | Effect |
|---|---|---|
| build_up | build-up pass success | Short retains, Long is riskier |
| width | cross probability (attacking third) | Wide crosses more |
| def_line | shot conversion conceded | High concedes better chances in behind |
| marking | foul probability | Man-to-man fouls more |
| pressing | possession contest (def) + build-up press + **in-match stamina** | Aggressive wins the ball back more, tires faster |
| tempo | midfield progression (att) + possession contest retention (att) | Direct shoots more / Patient holds the ball |
| defensive_shape | attacking-third defence (def) | Compact concedes fewer chances |
| counter_press | possession flip: losing side may re-win the ball | Long regains possession more |
| break_speed | possession flip: winner may counter into the final third | Fast turns turnovers into chances |

The weekly AI tactical review in `ofm_core::ai_tactics` treats at least 2.4
goals conceded per game as leaky and at most 0.8 scored as blunt: the same tail
(about 15% and 19%) of the five-match windows `tactical_adaptation_probe` reads, calibrated when a club
scored about **1.6 goals a game** (#1132). The probe's guard test fails when the
scoring rate moves away from that, so a scoring change re-reads the window table
before the cutoffs are trusted.

Both the instant engine (`engine/`) and the live engine (`live_match/`) consume
the dials identically, with one exception: the stamina cost of pressing needs
per-minute condition, so it exists only in the live engine — which, since every
competitive fixture goes through that engine, means it is now charged in every
match the game plays. Magnitudes live in `engine::shared` and are tabulated by
`cargo run -p sim-bench -- --phase-sweep`, each dial's effect on possession %,
shots and goals against a neutral opponent. Read that table with its path in
mind: the sweep runs through the instant engine, so it prices a dial in a match
with no bench and no pressing cost. `tests/tactical_identity_probe.rs` is the
measurement taken on the path the game actually plays.

---

## Home Advantage

The home team receives a configurable multiplier (default **1.11**, i.e. 11% boost) applied to all their ratings during action resolution. This models the effect of playing at home — crowd support, familiarity with the pitch, etc.

---

## Player Traits

Traits are computed from a player's attributes and position (see `domain::player::compute_traits()`). The engine uses trait names as strings and applies multiplicative bonuses in 7 contexts:

| Context | Relevant Traits | Bonus |
|---|---|---|
| **Shooting** | Sharpshooter (+8%), CoolHead (+4%), CompleteForward (+5%) | |
| **Dribbling** | Dribbler (+8%), Speedster (+4%), Agile (+4%) | |
| **Passing** | Playmaker (+8%), Visionary (+5%), SetPieceSpecialist (+3%) | |
| **Tackling** | BallWinner (+8%), Rock (+5%), Tank (+4%) | |
| **Goalkeeping** | SafeHands (+8%), CatReflexes (+6%), AerialDominance (+4%) | |
| **Foul** | HotHead (+25% foul chance), CoolHead (−30% foul chance) | |
| **Midfield** | Engine (+6%), TeamPlayer (+4%), Tireless (+3%) | |

Trait bonuses are multiplicative — a Sharpshooter with CoolHead gets `1.08 × 1.04 = 1.123` (12.3% boost) on shooting actions.

---

## Match Configuration

All probabilities and multipliers are tuneable via `MatchConfig`:

| Parameter | Default | Description |
|---|---|---|
| `home_advantage` | 1.11 | Multiplier for home team ratings |
| `shot_accuracy_base` | 0.225 | Base chance a shot is on target |
| `goal_conversion_base` | 0.25 | Base chance an on-target shot scores |
| `fatigue_per_minute` | 0.20 | Condition loss per minute (live mode) |
| `foul_probability` | 0.40 | Base chance a tackle results in a foul |
| `yellow_card_probability` | 0.20 | Chance a foul produces a yellow |
| `red_card_probability` | 0.02 | Chance a card is direct red |
| `penalty_probability` | 0.50 | Chance a box foul is a penalty |
| `stoppage_time_max` | 4 | Max stoppage time minutes per half |
| `injury_probability` | 0.03 | Chance of injury per foul |

---

## Match Report

After simulation, a `MatchReport` is generated from the raw event list:

- **TeamStats** — goals, shots (on/off/blocked), passes (completed/intercepted), tackles, interceptions, fouls, corners, free kicks, penalties, cards, possession ticks
- **PlayerMatchStats** — minutes played, goals, assists, shots, passes, tackles, interceptions, fouls, cards, match rating (0–10)
- **GoalDetails** — minute, scorer, assister, whether it was a penalty
- **Possession %** — computed from possession ticks: `home_ticks / (home_ticks + away_ticks)`

---

## Live Match System

The live match system (`live_match.rs`) wraps the core zone-based resolution into a **step-by-step** simulation with:

### Match Phases

```
PreKickOff → FirstHalf → HalfTime → SecondHalf → FullTime
                                                      ↓ (if drawn + extra time allowed)
                                              ExtraTimeFirstHalf → ExtraTimeHalfTime
                                                      → ExtraTimeSecondHalf → ExtraTimeEnd
                                                                                    ↓ (if still drawn)
                                                                            PenaltyShootout → Finished
```

### Commands

Users (and AI) can inject commands between minutes:

- **Substitute** — swap a player on the pitch with a bench player (max 5 subs per match)
- **ChangeFormation** — change the team's formation (e.g. "4-3-3" → "3-5-2"). Players stay in their line while the new shape has room for them; a line with too many passes its best-suited player one line toward the line that is short, so a back five takes its extra defender from midfield and a gap two lines away is filled through the middle. A change to the same shape moves nobody, and the eleven is regrouped back to front so player i keeps slot i.
- **ChangePlayStyle** — switch between the 6 play styles
- **SetFreeKickTaker / SetCornerTaker / SetPenaltyTaker / SetCaptain** — assign set piece roles

### Stamina Depletion

In live mode, player condition depletes each minute based on `fatigue_per_minute`. A `condition_adjusted_skill()` function scales all attribute checks by the player's current condition, so fatigued players perform worse. This makes substitutions tactically meaningful.

### In-match penalties

In a live match, a penalty awarded during play is taken by the side's designated penalty taker while that player is on the pitch. Otherwise, or when the taker has been sent off or substituted off, it goes to a forward. With no forward left it goes to a midfielder, then a defender, and the goalkeeper takes it only when nobody else is left. The instant engine picks a forward or, if none is left, any available player. Both engines leave the stand-in out of the automatic draw while a teammate can take the kick.

### Penalty Shootout

If a match is drawn after extra time (when allowed), a penalty shootout is resolved:
- 5 rounds of alternating penalties, home first. Within them, the shootout ends as soon as one side can no longer catch up, even mid-round: its remaining kicks, all scored, would still leave it behind (the Laws of the Game). The away side can then end one kick short
- If still tied, sudden death rounds continue until one team leads after equal attempts: a sudden-death round is always completed
- Each side kicks in an order fixed at the final whistle: the players on the pitch who were not sent off, with the designated penalty taker first, then the rest by penalty skill (shooting + composure, what the kick uses), and the goalkeeper last. Everyone kicks once before anyone kicks twice: the order carries on through sudden death and wraps to the top only after the last kicker has kicked
- Both sides use only as many kickers as the side with fewer players on the pitch; the side with more drops the end of its order
- A side with nobody left on the pitch does not hold the other side to nobody: the other then kicks in its full order
- No substitutions are allowed from the final whistle of extra time, so the players who kick are the ones on the pitch when it blew
- Before the first kick, a manager may reorder their own side with `MatchCommand::SetShootoutOrder` (every eligible player, reordered; the players past the kicker count sit out). AI managers keep the automatic order. The live session shows a manager only their own side's order (`PenaltyShootoutSnapshot.home_order` / `away_order`); the opponent's stays hidden until each kick is taken

### Match Snapshot

At any point, a `MatchSnapshot` can be taken — a serializable view of the entire match state including scores, teams with current conditions, events, phase, substitution records, and bench players. This is what the frontend renders.

---

## AI Manager

The AI manager (`ai.rs`) controls non-player sides during live matches. It is consulted once a
minute and can issue substitution and tactical commands. It reads the match through
`AiObservation` — a borrowed, side-relative view built by `LiveMatchState::observe()`, not a
`MatchSnapshot`.

### AI Profile

Each AI manager has:
- **Reputation** (0–1000) — higher = more sophisticated decisions
- **Experience** (0–100) — decides which checkpoints he works to, how early he replaces a spent
  player, and how often he gets a close call wrong
- **Personality** — `Pragmatist` waits for the scheduled moments; `Visionary` reaches for a
  different shape before a different label and looks up when a goal goes against him; `Reactive`
  takes stock every time the score changes

### When the manager looks up

Reactions are **not** rolled for each minute. A manager takes stock at fixed moments and
immediately when the match changes under him:

| Moment | Who |
|---|---|
| Half-time, and the interval in extra time | every manager |
| 80' | every manager |
| 70' | experience ≥ 40 |
| 60' | experience ≥ 70 |
| 113' | every manager — the last look before penalties |
| A sending-off, either side | every manager, that minute |
| A goal, either way | `Reactive` always; `Visionary` when it went against him |
| Nobody left in goal | every manager, every minute, ahead of everything else |

Exhaustion is judged **every** minute rather than at a checkpoint: a spent player is not a
judgement call, and the condition economy is calibrated on that branch firing the minute a
starter crosses the line.

### What he decides

**Substitutions** (one per evaluation, in this order):
1. No available goalkeeper on the pitch — a bench keeper comes on for the most spent outfielder,
   forwards first. He keeps `Position::Goalkeeper` rather than inheriting the vacated slot.
2. Any starter below the fatigue threshold (55 − experience×10 from 75', 45 − experience×8 from
   60', otherwise 35) — replaced in kind.
3. Chasing — two goals down at any checkpoint, one goal down from 60'. A forward comes on for the
   most spent defender or midfielder, never breaking up a back four below three.
4. Protecting a lead from 80' — a defender comes on for the most spent forward, always leaving one
   up front.

Who comes off is whoever has least left to give. Two players within 10 condition points look
identical from the touchline, and a manager takes the wrong one off with probability
(1 − experience/100)/2 — the in-match twin of the lineup picker's misjudgement. It never decides
*whether* he acts.

**Tactical changes** (one per evaluation):
- A `Visionary` who is losing after 60' changes shape first: 4-4-2 → 4-3-3 → 4-2-3-1. The chain
  ends, so this fires at most twice.
- Otherwise a target play style: Attacking two goals down, or one goal down from 60' unless already
  HighPress; Defensive with a lead from 80', or pinned in one's own half for 7 of the last 10
  minutes with nothing to chase.
- If the style is already right, one dial underneath it (`ChangeTacticalDial`). Chasing: a higher
  line, then a faster break, then a harder press. Protecting: a lower line, then a compact shape,
  then a passive press — subject to the ration on under-priced dials, at most two per side. The
  rule lives once, in `engine::ai::under_priced_dials` and `MAX_UNDER_PRICED_DIALS`; `ai_tactics`
  applies the same one between matches by asking the engine.

**Nothing here ever issues a command to undo an earlier one.** A position that has stopped calling
for a change produces no target rather than the opposite one, so a side that dropped deep under
pressure stays deep when the pressure lifts. That is the hysteresis.

All five substitutions are available to every branch; `max_subs` is the only limit.

---

## Integration: Domain ↔ Engine

The `ofm_core/turn/` bridge is the only place the conversion is allowed to live —
`engine` never imports `domain`, so every domain type is translated here.

1. **`turn/squad.rs`** — the single domain→engine squad builder, shared by both match
   paths. `build_team_with_bench()` picks eleven slot-aligned starters from the club's fit
   players and returns the bench separately, so only actual participants are handed to the
   engine. Who picks them depends on whose club it is: the user's own club goes through
   `select_starting_xi()`, which honours the saved XI and rebuilds one only when fewer than
   eight saved starters are still available; every other club goes through
   `ai_select_starting_xi()`, a reputation-driven policy that rotates for freshness. A club
   with too few fit players to fill the formation makes the shortfall up from its injured
   list rather than fielding a short side. A club with nobody at all forfeits 3-0,
   and the match goes down as 0-0 when neither has anyone (`turn/forfeit.rs`): the engine is
   never given an empty side. When it is the player's own
   match, no live session opens and `matchday::finish_forfeited_matchday_with_capture()`
   finishes the day instead. The builder also maps
   positions, play styles, roles, the nine tactical dials, and all 19 attributes + traits.
2. **`simulate_matchday()`** — for each fixture on a match day, opens a `LiveMatchSession`
   through `create_live_match()` and runs it to completion. The bench comes with it, so an
   unwatched match has substitutions and tactical changes like any other; `user_side` is
   cleared, because with nobody watching, both dugouts are the AI's — including the player's
   own club when the day was advanced past its fixture. A knockout tie plays extra time and,
   if still level, the engine's penalty shootout.
3. **`apply_match_report()`** — writes results back to the domain: fixture status, match result, standings updates, player season stats (goals, assists, cards, rating, clean sheets).
4. **`apply_player_stats()`** — updates individual `PlayerSeasonStats` from the engine's `PlayerMatchStats`.

For live matches, `live_match_manager.rs` provides:
- **`create_live_match()`** — builds a `LiveMatchSession` from the current game state, using the same `turn/squad.rs` builder and keeping the bench for substitutions
- **`LiveMatchSession`** — wraps `LiveMatchState` with an RNG, AI profiles for both sides, and metadata. Provides `step()`, `step_many()`, `run_to_completion()`, `snapshot()`, and `apply_command()` methods.

---

## Experimental engine: Attack Scenes

With the experimental match engine on in Settings (`experimental_match_engine`, off by default), every
club match in the world, leagues and cups, is played as a chain of scenes. National teams keep their own
engine (`national_team`). `StateManager` puts the setting on `Game::scene_matches` (never saved) at every write, and
`Game::plays_as_scenes` is the one rule.

- `ofm_core::scene_match` turns both sides into the scenes' own players, plays the scenes of each
  minute one from where the last ended, and tells them as engine events (`report.rs`).
- `LiveMatchState::step_minute_told` takes that minute in place of playing it. The clock, the players'
  legs, the intervals, the shootout, the substitutions, the AI managers and the report stay the engine's; the goals, the
  cards and the injuries are the scenes'.
- A man hurt on an AI side is replaced by whoever on the bench does best in his very slot; with no
  change left his side plays without him. The user's man stays on until the user changes him.
- The day's matches are played ahead of it, on several threads (`turn/ahead.rs`): behind the user's own
  match while they watch it, or all at once when the day needs them. The day still kicks each match off
  itself and takes the one played ahead only if it kicked off exactly alike
  (`LiveMatchSession::kicks_off_like`); otherwise it plays the match again. Results are applied in fixture
  order, so a day is the same with these matches or without them, and it replays.
- `scene_match/film.rs` keeps the scenes worth watching: how each was set up and its dice, played again
  when a screen asks. The live match shows those of its last step before the minute is told
  (`useLiveScenes`), and `Game::round_films` holds those of the user's whole round until the next one,
  never saved.

`crates/match-scene` is the spatial simulation itself. It plays one attack in tenths of a second with
all twenty-two on the pitch, every one of them thinking for himself. A scene opens settled, with the ball arriving in the final third, or on a turnover,
with the side that lost the ball still in its attacking shape: that is a counter-attack.
A third opening is from the back: the goalkeeper has the ball, his side spreads out to bring it up, and
the other waits in its shape or presses (`Tactics::press_from`). Losing the ball costs more the nearer
it is to one's own goal, so a pressed side kicks long.
A side that waits puts at most two men on each of the forwards; the others hold their place in the block.
The fourth is from midfield, with everybody in place: the ball is passed about until there is a way
through, and a midfielder on his way back leaves his man to the back line instead of dropping behind it.
Offside is judged where everybody stood when the ball was played, and whistled when the man touches it.
Passers and runners go by where the line was a moment before, so they get it wrong; a forward who
reads the game sees sooner that he is beyond it, and runs back, unless a ball already played is about to go past him. The best leader of the back four calls
the line up when the ball cannot be played behind it, and more often the higher it is told to stand;
positioning and teamwork are whether the others go with him.

**Set pieces** (`set_piece.rs`) are scenes of their own. At a corner, or a free kick near the box, the
best in the air go up, the best in the air mark them, and the taker picks near post, middle or far post
by where the others are short. His side knows where the ball is meant to go, the more so the more it plays
together. In front of goal he may shoot over the wall instead. At a penalty the taker picks a side and the
goalkeeper guesses one. The others wait for the rebound: once the ball is kicked the scene goes on like
any other. A throw-in, and a free kick far from goal, start an ordinary attack.

**Fouls** (`discipline.rs`) come from tackles that are late, more often from aggressive men and to stop a
break, seldom in one's own area or from a man already booked. They may cost a yellow card, a second one,
or a red one for whoever brings down a man with only the goalkeeper to beat. Men get hurt when brought
down, and now and then running on tired legs (`Player::injury_risk` is the game's).

A man clean through goes at the goal: being there is worth what he makes of it as a finisher, and less the
longer it takes and the nearer the defenders are by then. The goalkeeper goes down at his feet once, and
has the ball or is left behind. What a player misjudges he goes on misjudging for a while, instead of
changing his mind at every look.

Each player notices, chooses, moves, executes and contests, and each attribute acts at its own step.
A pass draws on more than passing: a through ball on vision too, a long one over the top on vision
and shooting, a first-time one on composure. Sprinting costs breath, and a player short of it sees
less, judges worse and defends later. Leaders steady the players near them, the captain the whole side. A
leader also passes on part of what he does better, to a team-mate of any line: a defender when the
side defends, a forward when it attacks, a midfielder something of both (`leading.rs`).

**Marks.** The scenes know how likely each pass was to arrive and each shot to go in (`Moment::likely`), and
tell it with the events (`engine::Craft`). The marks out of ten of such a match go by it: a failed pass
costs what it was expected to bring, a chance made counts whether or not it goes in, and one saved or put
wide costs its worth to whoever missed it. A goalkeeper is marked up for each save by how good the chance was. In a match on the zone engine nobody can tell, and the marks
go by the counts alone (`engine/src/rating.rs`).

From `src-tauri/`:

- `cargo run --release -p match-scene -- view --out scenes.html` writes a page to watch scenes in,
  with what the player on the ball saw, missed and chose.
- `cargo run --release -p match-scene -- openings` compares settled attacks with counter-attacks.
- `cargo run --release -p match-scene -- attributes` raises one attribute at a time and shows what it
  changes.
- `cargo run --release -p match-scene -- dials` turns one tactical dial at a time and shows what it buys
  and what it costs.
- `cargo run --release -p sim-bench -- --real-league SAVE` sets both engines against what each pairing
  should give (`sim-bench/src/expected.rs`): goals to expect from how strong the two elevens are, measured
  on real matches and on neither engine. It is what they are to be calibrated on, not a career's results. With
  `--weights` it gives every club other attributes and another style again and again, and prints what
  each attribute, line and style is worth in goals to each engine beside what it should be.
- `cargo run --release -p match-scene -- duels` plays one moment on its own (alone with the goalkeeper,
  taking a man on, in the air, a pass to a marked man, a penalty, a free kick, a corner) with only the
  ratings of the men in it changing, and
  checks that sides of any level score alike against their own like.
- `cargo run --release -p sim-bench -- --scene-ab -n 2500` plays the zone engine's attacks again as
  scenes and compares cost, results by strength, scorelines and season tables.
- `cargo run --release -p sim-bench -- --real-match save.db -n 400 --html match.html` plays the next
  match of a saved career: the save's squads, formations, roles, tactics and condition, the game's own
  kick-off, AI managers and substitutions, and a scene for every spell with the ball. It prints what each starter
  did and what his role changed, and writes one match to watch. It opens a copy of the save.

- `cargo run --release -p sim-bench -- --real-league save.db -n 8` plays whole seasons of the career's
  league with today's squads, all rested, and sets the table of the scenes beside the zone engine's and
  the career's own. With `--styles` every club plays every style in turn, which shows whether one pays
  more than another.

In both a match is a chain of scenes: each starts where the last one ended (`flow.rs`), so possession,
the number of attacks, corners, fouls and penalties come out of the play. The scenes keep the score and
the managers see it. A man sent off is gone from the next scene on; one who is hurt is replaced while his
side has substitutions left. The zone engine still runs beside them for tiredness and substitutions, and
its own cards and injuries are left out of the scenes.

Every scene has a rating from 0 to 100 (`highlight.rs`): how near it came to a goal, and in a match a
little more when it is late and close. `Detail` names the least rating for each level of what to watch,
from goals only to everything.

**Tactics** (`scene_sides.rs` turns the game's into the scene's, `Tactics` in `model.rs`):

| Setting | In a scene |
|---|---|
| Play style | How many men go forward (and are caught there when the ball is lost), how careful they are with the ball, and above all how often a ball just won becomes a counter-attack |
| Score and clock | A side one down sends its men forward from the 65th minute, two down from the 45th; one up it keeps them back from the 70th. On top of what the AI managers change |
| Break speed, the other's counter-press | How often it breaks at once; more often the more men the other side has forward |
| Tempo | Patient: giving the ball away weighs more, so the surer pass is played |
| Build-up | How readily it plays over the top |
| Shape | How wide the block stands; a compact one leaves the flanks |
| Marking | Man to man is closer to the man and follows him out of the line |
| Pressing | How near the man on the ball, a second man on him away from goal, and where the ball is won |
| Line | How far up the back line stands, and where the ball is won |
| Width | How wide the attack spreads |

The home side gains, and the visitors lose, a share of composure, decisions, teamwork, positioning,
aggression and stamina that grows with the crowd (`at_home`). The crowd is a parameter with an ordinary
value for now: the game does not say yet how full a ground is.

An attacking full-back and the man in front of him share the flank: the one in front comes inside
unless his role keeps him wide (`shape.rs`).

`--scene-ab` is what the scene's constants were set against. It replays every attack as a settled one,
with neutral tactics: counter-attacks and styles are not in that comparison. Not modelled yet:
players' traits, throw-ins as such, and fouls by the side on the ball.

---

## Test Coverage

The simulation has **69 dedicated tests**:

**Instant simulation** (`tests/simulation_tests.rs` — 36 tests):
- Types: overall rating, condition effect, position counts, rating scaling
- Zones: attacking box, attacking third, defensive third, zone advancement
- Events: builder pattern, goal detection, chronological ordering
- Simulation: deterministic seeds, varied results, goals match scores, scorer IDs
- Balance: strong team dominance, equal teams evenness, home advantage
- Play styles: possession team has more possession
- Stats: player stats populated, shots consistent, pass accuracy in range
- Edge cases: zero stoppage time, high foul probability, JSON serialization
- Realism: average goals per game in 0.5–8.0 range

**Live match** (`tests/live_match_tests.rs` — 33 tests):
- Lifecycle, phase transitions, halftime/fulltime events
- Extra time triggering, penalty shootout resolution
- Substitution mechanics (replace, max enforced, invalid player, recorded in events)
- Tactical commands (formation, play style, set pieces)
- Stamina depletion over match duration
- AI decisions (no early action, no crash, eventual substitutions)
- Score/goals matching, strong team advantage, realistic goals
- Possession percentages, chronological events, bench management, report generation
