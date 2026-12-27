//! Were the places of the recordings mixed up? Another order of the same places can fit as well as the one given, and
//! then the plane is somewhere else and flies another way (BUG-20261227-02).

use super::{Outcome, Recording, Trust, solve};

/// Every other order of three places. Two microphones aren't here: exchanged, they fit exactly as well.
const ORDERS: [[usize; 3]; 5] = [[1, 0, 2], [2, 1, 0], [0, 2, 1], [1, 2, 0], [2, 0, 1]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mixup {
    /// Recording `i` would have been made at the place given for recording `order[i]`.
    pub order: [usize; 3],
    /// It explains the sound so much better than the order given that the order given can't be believed.
    pub better: bool,
}

/// The order of the places that fits best besides the one given, whose best flight came at `cost`.
pub fn mixup(rec: &Recording, trust: &Trust, cost: f64) -> Option<Mixup> {
    if rec.mics.len() != 3 || !rec.fits_together() {
        return None;
    }
    let try_one = |order: [usize; 3]| {
        let other = Recording { mics: order.map(|i| rec.mics[i]).to_vec(), ..rec.clone() };
        let found = match solve::locate(&other, trust) {
            Outcome::Located(f) => vec![f],
            Outcome::Several(f) => f,
            Outcome::CantTell(..) => vec![],
        };
        found.into_iter().map(|f| f.cost).min_by(f64::total_cmp).map(|c| (order, c))
    };
    let fits: Vec<([usize; 3], f64)> = std::thread::scope(|s| {
        let jobs: Vec<_> = ORDERS.iter().map(|&o| s.spawn(move || try_one(o))).collect();
        jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect()
    });
    let (order, best) = fits.into_iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(Mixup { order, better: best + solve::RIVAL < cost })
}
