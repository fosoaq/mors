//! What hooks on other threads read without taking the runtime's lock: the network thread
//! (Ping Spoof, Server Spoof's brand) and the meshing workers (X-Ray's exposed ores). The game
//! side writes them once a tick.

use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU64, Ordering},
};

/// Ping Spoof's delay in milliseconds; 0 while off.
static PING_DELAY: AtomicU64 = AtomicU64::new(0);
/// Server Spoof's brand while it is on.
static BRAND: RwLock<Option<String>> = RwLock::new(None);
/// X-Ray's states shown only where they touch a non-solid block, while that option is on.
static EXPOSED: RwLock<Option<Arc<[bool]>>> = RwLock::new(None);

pub fn set_ping_delay(ms: u64) {
    PING_DELAY.store(ms, Ordering::Relaxed);
}

pub fn ping_delay() -> u64 {
    PING_DELAY.load(Ordering::Relaxed)
}

pub fn set_brand(brand: Option<String>) {
    let mut b = BRAND.write().unwrap_or_else(|e| e.into_inner());
    if *b != brand {
        *b = brand;
    }
}

pub fn brand() -> Option<String> {
    BRAND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_exposed(table: Option<Arc<[bool]>>) {
    *EXPOSED.write().unwrap_or_else(|e| e.into_inner()) = table;
}

pub fn exposed() -> Option<Arc<[bool]>> {
    EXPOSED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The cells of a padded section (`side`³ cells, x fastest, then z, then y; `border` cells
/// around the 16³ section) to hide: those whose state `exposed` lists and whose six
/// neighbours are all `solid`. Only the section's own cells are looked at.
pub fn unexposed(blocks: &[u32], side: usize, border: usize, exposed: &[bool], solid: impl Fn(u32) -> bool) -> Vec<usize> {
    let at = |x: usize, y: usize, z: usize| x + side * z + side * side * y;
    let mut out = Vec::new();
    for y in border..border + 16 {
        for z in border..border + 16 {
            for x in border..border + 16 {
                let i = at(x, y, z);
                let id = blocks[i];
                if id == 0 || !exposed.get(id as usize).copied().unwrap_or(false) {
                    continue;
                }
                let around = [at(x - 1, y, z), at(x + 1, y, z), at(x, y - 1, z), at(x, y + 1, z), at(x, y, z - 1), at(x, y, z + 1)];
                if around.iter().all(|&n| solid(blocks[n])) {
                    out.push(i);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ore_inside_stone_hides_and_one_by_air_stays() {
        let (side, border) = (20, 2);
        // All stone (1), an ore (2) at (5,5,5) buried, another at (8,8,8) with air above.
        let mut blocks = vec![1u32; side * side * side];
        let at = |x: usize, y: usize, z: usize| x + side * z + side * side * y;
        blocks[at(5, 5, 5)] = 2;
        blocks[at(8, 8, 8)] = 2;
        blocks[at(8, 9, 8)] = 0;
        let exposed = [false, false, true];
        let hide = unexposed(&blocks, side, border, &exposed, |id| id == 1 || id == 2);
        assert_eq!(hide, vec![at(5, 5, 5)]);
    }
}
