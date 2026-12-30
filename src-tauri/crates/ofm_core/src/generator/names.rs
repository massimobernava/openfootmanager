//! What a generated person is called: the name pool of his nationality, the one a nation without a
//! pool borrows from, and a surname his team-mates do not have already.

use std::collections::HashSet;

use domain::player::Player;
use rand::{Rng, RngExt};

use super::definitions::{NamePool, NamesDefinition, default_names_definition};
use crate::nations;

/// Pick a name from the NamesDefinition for a given nationality code.
pub(super) fn pick_name_from_def(
    nationality: &str,
    names_def: &NamesDefinition,
    rng: &mut impl Rng,
) -> (String, String) {
    let british = matches!(nationality, "ENG" | "SCO" | "WAL" | "NIR").then_some("GB");
    let own = [Some(nationality), british, lender(nationality)]
        .into_iter()
        .flatten()
        .filter_map(|code| names_def.pools.get(code))
        .find(|pool| pool.is_usable());
    match own.or_else(|| fallback_pool(nationality, names_def, rng)) {
        Some(pool) => draw_name(pool, rng),
        None => ("Player".to_string(), "Unknown".to_string()),
    }
}

/// How often a man is given another name because a team-mate has his surname. Not without end: in
/// Korea one in five is called Kim, and a small pool may have nothing else to give.
const RENAMES: usize = 12;

/// Gives a generated player another name while somebody in `surnames` has his, then adds his to them.
/// Never to be called on a player an author has named.
pub(super) fn tell_apart(
    player: &mut Player,
    surnames: &mut HashSet<String>,
    names_def: &NamesDefinition,
    rng: &mut impl Rng,
) {
    for _ in 0..RENAMES {
        if !surnames.contains(&player.match_name) {
            break;
        }
        let (first, last) = pick_name_from_def(&player.nationality, names_def, rng);
        player.full_name = format!("{first} {last}");
        player.match_name = last;
    }
    surnames.insert(player.match_name.clone());
}

/// [`tell_apart`] for youngsters a career brings to a club: from its players, and from each other.
pub(crate) fn tell_apart_from_team_mates<'a>(
    youngsters: impl Iterator<Item = &'a mut Player>,
    team_id: &str,
    players: &[Player],
    rng: &mut impl Rng,
) {
    let mut surnames = players
        .iter()
        .filter(|player| player.team_id.as_deref() == Some(team_id))
        .map(|player| player.match_name.clone())
        .collect();
    for youngster in youngsters {
        tell_apart(youngster, &mut surnames, default_names_definition(), rng);
    }
}

/// A random first/last pair from `pool`. Callers must have checked it is usable.
fn draw_name(pool: &NamePool, rng: &mut impl Rng) -> (String, String) {
    let first = pool.first_names[rng.random_range(0..pool.first_names.len())].clone();
    let last = pool.last_names[rng.random_range(0..pool.last_names.len())].clone();
    (first, last)
}

/// The nation whose names a nation without a pool of its own uses: the nearest by language, or by
/// the names its players bear. Some are only the least wrong of the pools there are (an Indian with
/// an English name), and a package that ships the pool itself is not affected.
fn lender(nationality: &str) -> Option<&'static str> {
    Some(match nationality {
        "AT" | "CH" | "LI" | "LU" => "DE",
        "BA" | "SI" => "HR",
        "ME" | "MK" => "RS",
        "BY" | "BG" | "GE" | "AM" | "KZ" | "UZ" | "TJ" | "KG" | "TM" => "RU",
        "AL" | "XK" | "AZ" => "TR",
        "SK" => "CZ",
        "FI" | "EE" => "SE",
        "IS" | "FO" => "NO",
        "LT" | "LV" => "PL",
        "MD" => "RO",
        "CY" => "GR",
        "MT" | "SM" => "IT",
        "AD" | "GI" | "PH" => "ES",
        "IL" | "CA" | "GU" => "US",
        "PY" => "AR",
        "BO" => "PE",
        "GT" | "HN" | "SV" | "NI" => "MX",
        "CR" | "PA" => "CO",
        "CU" | "DO" | "PR" => "VE",
        "HT" | "MG" | "MU" | "SC" | "NC" | "PF" => "FR",
        "JM" | "TT" | "BB" | "AG" | "GD" | "KN" | "LC" | "VC" | "DM" | "BS" | "BM" | "KY"
        | "MS" | "VG" | "VI" | "TC" | "AI" | "BZ" | "GY" | "AU" | "NZ" | "PG" | "FJ" | "SB"
        | "CK" | "AS" | "WS" | "TO" | "VU" | "IN" | "NP" | "LK" | "BT" => "ENG",
        "CW" | "AW" | "SR" => "NL",
        "DZ" | "TN" | "LY" => "MA",
        "SD" | "ET" | "ER" | "DJ" | "SO" | "KM" | "IQ" | "JO" | "LB" | "PS" | "SY" | "PK"
        | "BD" | "MV" => "EG",
        "MR" | "GM" | "GN" | "ML" => "SN",
        "BF" | "BJ" | "TG" | "NE" => "CI",
        "GA" | "CG" | "CD" | "CF" | "TD" | "GQ" | "RW" | "BI" => "CM",
        "AO" | "CV" | "GW" | "MZ" | "ST" | "TL" => "PT",
        "SL" | "LR" | "KE" | "UG" | "TZ" | "ZM" | "ZW" | "MW" | "BW" | "LS" | "SZ" | "NA"
        | "ZA" | "SS" => "GH",
        "QA" | "AE" | "BH" | "KW" | "OM" | "YE" | "ID" | "MY" | "BN" => "SA",
        "AF" => "IR",
        "TW" | "HK" | "MO" | "SG" | "VN" | "TH" | "LA" | "KH" | "MM" | "MN" => "CN",
        "KP" => "KR",
        _ => return None,
    })
}

/// The pool to borrow from when neither a nationality nor its [`lender`] has one, as in a package
/// or an override with pools of its own.
///
/// Prefers a pool from the same confederation, then any usable pool. This used to
/// take `pools.keys().min()`, the lexicographically smallest key, which for the
/// shipped set is always `AR`: a Pole, a Nigerian and a Japanese player were
/// all named Ezequiel, deterministically.
///
/// Both sides of the region comparison must resolve to a *declared* region.
/// `region_for_code` answers `europe` for anything it does not recognise, so
/// matching on it would file every unknown key — a package keying its pools
/// `BRA`/`ESP`/`JPN`, say — as European, then hand a Pole a Japanese name
/// while a Brazilian matched none of them. An unknown code on either side falls
/// straight through to "any usable pool" instead, which is merely arbitrary
/// rather than confidently wrong.
///
/// Candidates are sorted before the draw because `pools` is a `HashMap` whose
/// iteration order is randomized per process.
fn fallback_pool<'a>(
    nationality: &str,
    names_def: &'a NamesDefinition,
    rng: &mut impl Rng,
) -> Option<&'a NamePool> {
    let usable = NamePool::is_usable;
    let region_of = |code: &str| nations::nation_by_code(code).map(|nation| nation.region_id);

    let mut candidates: Vec<(&String, &NamePool)> = Vec::new();
    if let Some(region) = region_of(nationality) {
        candidates = names_def
            .pools
            .iter()
            .filter(|(code, pool)| usable(pool) && region_of(code) == Some(region))
            .collect();
    }
    if candidates.is_empty() {
        candidates = names_def
            .pools
            .iter()
            .filter(|(_, pool)| usable(pool))
            .collect();
    }
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by(|left, right| left.0.cmp(right.0));

    Some(candidates[rng.random_range(0..candidates.len())].1)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use rand::{SeedableRng, rngs::StdRng};

    use super::*;
    use crate::seed::rng_from_u64;

    /// Given every nation a player can come from
    /// When his name pool is looked for among the ones the game ships
    /// Then it is his nation's own or that of the nation it borrows from, never a random one.
    #[test]
    fn every_nation_has_names_of_its_own_or_a_nation_to_borrow_them_from() {
        let pools = &default_names_definition().pools;
        for nation in nations::all_nations() {
            let lender = lender(nation.code).unwrap_or(nation.code);
            assert!(pools.contains_key(lender), "{}: {lender}", nation.name);
        }
    }

    /// Given the names the game ships
    /// When three hundred Italians are named
    /// Then they are hardly ever called the same, and Rossi comes up more than a rare surname.
    #[test]
    fn common_names_come_up_more_often_and_few_are_repeated_in_full() {
        let names = default_names_definition();
        let mut rng = rng_from_u64(7);
        let drawn: Vec<_> = (0..300)
            .map(|_| pick_name_from_def("IT", names, &mut rng))
            .collect();
        let different: HashSet<_> = drawn.iter().collect();
        assert!(different.len() > 280, "{} different", different.len());

        let surnames = &names.pools["IT"].last_names;
        let times = |name: &str| surnames.iter().filter(|one| *one == name).count();
        assert!(times("Rossi") > 3 * times("Maldini"));
        assert!(times("Maldini") > 0);
    }

    /// Given a club with a Ricci among its players, and another club with a Rossi
    /// When three youngsters called Ricci join the first
    /// Then every one of them is given a surname nobody in the club has.
    #[test]
    fn youngsters_do_not_share_a_surname_with_their_team_mates() {
        let mut rng = rng_from_u64(11);
        let mut man = |team: &str, surname: &str| {
            let mut player =
                crate::generator::generate_national_team_player("IT", 5, 2026, &mut rng);
            player.team_id = Some(team.into());
            player.match_name = surname.into();
            player
        };
        let players = [man("bari", "Ricci"), man("parma", "Rossi")];
        let mut youngsters = [(); 3].map(|_| man("bari", "Ricci"));
        tell_apart_from_team_mates(
            youngsters.iter_mut(),
            "bari",
            &players,
            &mut rng_from_u64(1),
        );
        let mut surnames: HashSet<&str> = youngsters.iter().map(|one| &*one.match_name).collect();
        assert_eq!(surnames.len(), 3);
        assert!(surnames.insert("Ricci"));
    }

    /// Given a new world
    /// When every club has its players
    /// Then in none of them two men share a surname.
    #[test]
    fn a_new_world_has_no_club_with_a_surname_twice() {
        let (_, players, _) = crate::generator::generate_world_with_rng(
            rng_from_u64(597),
            &crate::generator::WorldGenConfig::compact(),
            &crate::generator::DefinitionSources::embedded_only(),
        );
        let mut seen = HashSet::new();
        let twice: Vec<_> = players
            .iter()
            .filter(|player| player.team_id.is_some())
            .filter(|player| !seen.insert((&player.team_id, &player.match_name)))
            .map(|player| &player.full_name)
            .collect();
        assert!(seen.len() > 300);
        assert!(twice.is_empty(), "{twice:?}");
    }

    /// Given a pool of three surnames and a squad of four
    /// When they are told apart
    /// Then the first three have one each, and the fourth keeps a name although it is taken.
    #[test]
    fn a_surname_is_repeated_only_when_there_is_no_other_left() {
        let pool = NamePool {
            first_names: vec!["Marco".into()],
            last_names: vec!["Ricci".into(), "Rossi".into(), "Bianchi".into()],
        };
        let names = NamesDefinition {
            version: 1,
            description: String::new(),
            pools: [("IT".to_string(), pool)].into(),
        };
        let mut rng = rng_from_u64(3);
        let mut surnames = HashSet::new();
        let squad: Vec<Player> = (0..4)
            .map(|_| {
                let mut player =
                    crate::generator::generate_national_team_player("IT", 5, 2026, &mut rng);
                player.match_name = "Ricci".into();
                tell_apart(&mut player, &mut surnames, &names, &mut rng);
                player
            })
            .collect();
        assert_eq!(surnames.len(), 3);
        for player in &squad[1..3] {
            assert_eq!(player.full_name, format!("Marco {}", player.match_name));
        }
    }

    #[test]
    fn test_pick_name_from_def() {
        let mut rng = crate::seed::rng_from_u64(597);
        let names_def = default_names_definition();
        // Known nationality (ISO alpha-2)
        let (first, last) = pick_name_from_def("ES", names_def, &mut rng);
        assert!(!first.is_empty());
        assert!(!last.is_empty());
        // Football identity falls back to GB pool if a dedicated pool does not exist yet.
        let (eng_first, eng_last) = pick_name_from_def("ENG", names_def, &mut rng);
        assert!(!eng_first.is_empty());
        assert!(!eng_last.is_empty());
        // Unknown code falls back to any pool
        let (first2, last2) = pick_name_from_def("ZZ", names_def, &mut rng);
        assert!(!first2.is_empty());
        assert!(!last2.is_empty());
    }

    /// The region preference has to be shown working on a nationality whose region is *not*
    /// `europe`: `region_for_code` answers `europe` for anything it does not recognise, so a
    /// European test case cannot tell a successful lookup apart from everything falling to the
    /// default.
    #[test]
    fn the_name_fallback_resolves_a_non_default_region() {
        let pool = |first: &str| NamePool {
            first_names: vec![first.to_string()],
            last_names: vec!["Silva".to_string()],
        };
        let names_def = NamesDefinition {
            version: 1,
            description: String::new(),
            pools: [("AR", "Ezequiel"), ("BR", "Joao"), ("SE", "Erik")]
                .map(|(code, first)| (code.to_string(), pool(first)))
                .into(),
        };
        let mut rng = StdRng::seed_from_u64(17);

        for _ in 0..64 {
            let (first, _) = pick_name_from_def("UY", &names_def, &mut rng);
            assert_ne!(first, "Erik", "Uruguay should borrow from South America");
        }
    }

    /// A pool whose key is not a catalogued nation cannot be region-matched, and
    /// must not be treated as European just because the lookup defaults there —
    /// otherwise a package keyed `BRA`/`JPN` hands a Pole a Japanese name while
    /// a Brazilian matches none of them.
    #[test]
    fn uncatalogued_pool_keys_are_not_filed_as_european() {
        let pools = HashMap::from([
            (
                "JPN".to_string(),
                NamePool {
                    first_names: vec!["Kenji".to_string()],
                    last_names: vec!["Sato".to_string()],
                },
            ),
            (
                "SE".to_string(),
                NamePool {
                    first_names: vec!["Erik".to_string()],
                    last_names: vec!["Svensson".to_string()],
                },
            ),
        ]);
        let names_def = NamesDefinition {
            version: 1,
            description: String::new(),
            pools,
        };
        let mut rng = StdRng::seed_from_u64(23);

        for _ in 0..32 {
            let (first, _) = pick_name_from_def("PL", &names_def, &mut rng);
            assert_eq!(
                first, "Erik",
                "only the catalogued European pool should match a European nationality"
            );
        }
    }

    /// A nationality with no pool should borrow from its own part of the world.
    /// `BR` sorts before `SE`, so the old lexicographic fallback handed a Polish
    /// player a Brazilian name.
    #[test]
    fn the_name_fallback_prefers_a_pool_from_the_same_region() {
        let pools = HashMap::from([
            (
                "SE".to_string(),
                NamePool {
                    first_names: vec!["Erik".to_string()],
                    last_names: vec!["Svensson".to_string()],
                },
            ),
            (
                "BR".to_string(),
                NamePool {
                    first_names: vec!["Joao".to_string()],
                    last_names: vec!["Silva".to_string()],
                },
            ),
        ]);
        let names_def = NamesDefinition {
            version: 1,
            description: String::new(),
            pools,
        };
        let mut rng = StdRng::seed_from_u64(1);

        for _ in 0..32 {
            let (first, _) = pick_name_from_def("PL", &names_def, &mut rng);
            assert_eq!(
                first, "Erik",
                "a European nationality should borrow from the European pool"
            );
        }
    }

    /// With nothing in its own region to borrow from, any pool will do — but the
    /// choice must still vary rather than pinning to one key, and it must never
    /// panic on a pool set that cannot satisfy the region preference.
    #[test]
    fn the_name_fallback_still_works_when_no_regional_pool_exists() {
        let pools = HashMap::from([(
            "SE".to_string(),
            NamePool {
                first_names: vec!["Erik".to_string()],
                last_names: vec!["Svensson".to_string()],
            },
        )]);
        let names_def = NamesDefinition {
            version: 1,
            description: String::new(),
            pools,
        };
        let mut rng = StdRng::seed_from_u64(2);

        let (first, last) = pick_name_from_def("JP", &names_def, &mut rng);

        assert_eq!(first, "Erik");
        assert_eq!(last, "Svensson");
    }
}
