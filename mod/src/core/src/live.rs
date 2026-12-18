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
/// X-Ray's ghost terrain while it is on.
static GHOST: RwLock<Option<Ghost>> = RwLock::new(None);
/// By block state id, the block sprite layer ghost terrain draws a hidden block with (u32::MAX:
/// none found), for the Blocks look.
static GHOST_LAYERS: RwLock<Option<Arc<[u32]>>> = RwLock::new(None);

/// How X-Ray's ghost terrain looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ghost {
    /// The blocks' own textures, see-through (the renderer's `terrain_fade`, in percent).
    Blocks { opacity: u8 },
    /// Clear glass tinted RGB.
    Glass { rgb: u32 },
}
/// X-Ray's states shown only where they touch a non-solid block, while that option is on.
static EXPOSED: RwLock<Option<Arc<[bool]>>> = RwLock::new(None);

/// The entity id of the player whose sword Sword Block carries as a block (-1: none).
static BLOCKING: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

pub fn set_blocking(id: Option<i64>) {
    BLOCKING.store(id.unwrap_or(-1), Ordering::Relaxed);
}

pub fn blocking() -> Option<i64> {
    Some(BLOCKING.load(Ordering::Relaxed)).filter(|&id| id >= 0)
}

/// The local player's entity id (-1: none), for hooks that see every entity.
static ME: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

pub fn set_me(id: Option<i64>) {
    ME.store(id.unwrap_or(-1), Ordering::Relaxed);
}

pub fn me() -> Option<i64> {
    Some(ME.load(Ordering::Relaxed)).filter(|&id| id >= 0)
}

static IGNORE_BORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Collisions' Ignore border, read by the player's motion.
pub fn set_ignore_border(on: bool) {
    IGNORE_BORDER.store(on, Ordering::Relaxed);
}

pub fn ignore_border() -> bool {
    IGNORE_BORDER.load(Ordering::Relaxed)
}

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

pub fn set_ghost(ghost: Option<Ghost>, layers: Option<Arc<[u32]>>) {
    *GHOST_LAYERS.write().unwrap_or_else(|e| e.into_inner()) = layers;
    *GHOST.write().unwrap_or_else(|e| e.into_inner()) = ghost;
}

pub fn ghost() -> Option<Ghost> {
    *GHOST.read().unwrap_or_else(|e| e.into_inner())
}

pub fn ghost_layers() -> Option<Arc<[u32]>> {
    GHOST_LAYERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The block sprites to try for block `name` (a full id), in order: its own, then its side's,
/// top's and first frame's.
pub fn ghost_sprites(name: &str) -> [String; 4] {
    let (ns, path) = name.split_once(':').unwrap_or(("minecraft", name));
    [
        format!("{ns}:block/{path}"),
        format!("{ns}:block/{path}_side"),
        format!("{ns}:block/{path}_top"),
        format!("{ns}:block/{path}_0"),
    ]
}

/// The faces X-Ray's ghost terrain draws in a padded section (`side`³ cells, x fastest, then
/// z, then y; `border` cells around the 16³ section): for each cell of the section itself that
/// was a `solid` block and is hidden now (`blocks` 0, `unhidden` not), the directions
/// (0 down, 1 up, 2 north, 3 south, 4 west, 5 east) where the block before hiding wasn't solid
/// (air, water, plants). Returned as (x, y, z in the section, direction).
pub fn ghost_faces(
    unhidden: &[u32],
    blocks: &[u32],
    side: usize,
    border: usize,
    solid: impl Fn(u32) -> bool,
) -> Vec<([u8; 3], u8)> {
    let at = |x: usize, y: usize, z: usize| x + side * z + side * side * y;
    let mut out = Vec::new();
    for y in border..border + 16 {
        for z in border..border + 16 {
            for x in border..border + 16 {
                let i = at(x, y, z);
                if blocks[i] != 0 || unhidden[i] == 0 || !solid(unhidden[i]) {
                    continue;
                }
                let around = [
                    at(x, y - 1, z),
                    at(x, y + 1, z),
                    at(x, y, z - 1),
                    at(x, y, z + 1),
                    at(x - 1, y, z),
                    at(x + 1, y, z),
                ];
                for (d, &n) in around.iter().enumerate() {
                    if !solid(unhidden[n]) {
                        out.push(([(x - border) as u8, (y - border) as u8, (z - border) as u8], d as u8));
                    }
                }
            }
        }
    }
    out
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
pub fn unexposed(
    blocks: &[u32],
    side: usize,
    border: usize,
    exposed: &[bool],
    solid: impl Fn(u32) -> bool,
) -> Vec<usize> {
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
                let around = [
                    at(x - 1, y, z),
                    at(x + 1, y, z),
                    at(x, y - 1, z),
                    at(x, y + 1, z),
                    at(x, y, z - 1),
                    at(x, y, z + 1),
                ];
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
    fn ghost_sprites_try_the_usual_names() {
        assert_eq!(ghost_sprites("minecraft:grass_block")[1], "minecraft:block/grass_block_side");
        assert_eq!(ghost_sprites("stone")[0], "minecraft:block/stone");
    }

    #[test]
    fn ghost_faces_are_where_hidden_stone_meets_air() {
        let (side, border) = (20, 2);
        let at = |x: usize, y: usize, z: usize| x + side * z + side * side * y;
        let mut unhidden = vec![1u32; side * side * side];
        unhidden[at(5, 6, 5)] = 0; // air over (5,5,5)
        let blocks = vec![0u32; side * side * side]; // all stone hidden
        let faces = ghost_faces(&unhidden, &blocks, side, border, |id| id == 1);
        // The air cell's six neighbours each show one face toward it.
        assert_eq!(faces.len(), 6);
        assert!(faces.contains(&([3, 3, 3], 1)));
        // A shown block (not hidden) gets none.
        let mut shown = blocks.clone();
        shown[at(5, 5, 5)] = 1;
        assert_eq!(ghost_faces(&unhidden, &shown, side, border, |id| id == 1).len(), 5);
    }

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
