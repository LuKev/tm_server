use super::{Game, TownTile};
use crate::{
    economy::DevelopmentTrack,
    features::{
        available_card_slot, building_plane, held_card_slot, mark, role, seat_features, seat_start,
        GLOBALS,
    },
    rounds::Phase,
    Player,
};

impl Game {
    pub(crate) fn fill_features(
        &self,
        observer: Player,
        spatial: &mut impl crate::features::Spatial,
        global: &mut [f32; GLOBALS],
    ) {
        let (phase, opener, passed, spades) = match self.rounds.phase() {
            Phase::Action {
                owner,
                first_passer,
            } => (2, Some(owner), first_passer, [0, 0]),
            Phase::CultSpades { opener, remaining } => (3, Some(opener), None, remaining),
            Phase::Finished => (4, None, None, [0, 0]),
        };
        global[phase] = 1.0;
        global[5 + usize::from(self.rounds.round() - 1)] = 1.0;
        global[11] = f32::from(self.after_main_action);
        global[12] = f32::from(self.extra_actions) / 2.0;
        if let Some(p) = opener {
            global[13 + role(p, observer)] = 1.0;
        }
        for p in Player::ALL {
            global[15 + role(p, observer)] = f32::from(spades[p.index()]) / 2.0;
        }
        for bit in 0..6 {
            global[72 + bit] = f32::from(self.used_power & (1 << bit) != 0);
        }
        for (&id, &coins) in self.rounds.available() {
            let slot = available_card_slot(id);
            global[slot] = 1.0;
            global[slot + 1] = f32::from(coins) / 6.0;
        }
        for p in Player::ALL {
            let i = seat_start(p, observer);
            let w = self.wallet(p);
            seat_features(
                global,
                i,
                self.factions[p.index()] as usize,
                w,
                self.level(p, DevelopmentTrack::Shipping),
                self.level(p, DevelopmentTrack::Digging),
                self.cult_positions(p),
            );
            global[i + 27] = self.keys[p.index()] as f32 / 4.0;
            global[i + 28] =
                self.bridges.iter().filter(|&&(_, seat)| seat == p).count() as f32 / 3.0;
            global[i + 29] = f32::from(passed == Some(p));
            global[i + held_card_slot(self.rounds.card(p).id())] = 1.0;
            for (j, set) in self.favors(p).into_iter().enumerate() {
                global[i + 39 + j] = f32::from(set);
            }
            for j in 0..10 {
                global[i + 51 + j] = f32::from(self.used_special[p.index()] & (1 << j) != 0);
            }
            for (j, n) in self.cult_priest_counts(p).into_iter().flatten().enumerate() {
                global[i + 61 + j] = f32::from(n) / 7.0;
            }
            let promos = [TownTile::Shipping, TownTile::Points, TownTile::DoubleCult];
            for (j, kind) in TownTile::ALL.into_iter().chain(promos).enumerate() {
                global[i + 69 + j] = self
                    .town_tiles
                    .values()
                    .filter(|&&(seat, tile)| seat == p && tile == kind)
                    .count() as f32
                    / 2.0;
            }
        }
        for (&h, &terrain) in self.terrain.iter() {
            mark(spatial, 0, h);
            mark(spatial, 1 + usize::from(terrain), h);
        }
        for (&h, building) in &self.structures {
            mark(
                spatial,
                building_plane(building.kind, building.owner, observer),
                h,
            );
        }
        for &h in &self.town_buildings {
            mark(spatial, 19, h);
        }
        for (&h, &(p, _)) in &self.town_tiles {
            mark(spatial, 20 + role(p, observer), h);
        }
        let directions = [(1, -2), (2, -1), (1, 1), (-1, 2), (-2, 1), (-1, -1)];
        for &((a, b), seat) in &self.bridges {
            for (from, to) in [(a, b), (b, a)] {
                let d = directions
                    .iter()
                    .position(|&v| v == (to.0 - from.0, to.1 - from.1))
                    .unwrap();
                mark(spatial, 22 + 6 * role(seat, observer) + d, from);
            }
        }
        self.fill_reward_features(observer, spatial, global);
    }
}
