//! Other parts and paints for the game's karts. The recipes are from
//! `docs/research/live-swaps.md`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CString, c_int};
use std::path::PathBuf;

use krp_script_hook_sdk::KartLook;
use krp_script_hook_sdk::abi::ScriptId;

use crate::game::{self, EngineCall};
use crate::karts::{self, MODEL_SIZE, NO_COCKPIT, NO_SOUNDS};
use crate::vehicle::Refusal;
use crate::{ansi, log, state};

/// Loads a model with a paint, and makes one from a loaded one. Both write its handle to the place
/// they get.
const LOAD: u32 = 82;
const COPY: u32 = 156;
const REPAINT: c_int = 158;
const MOST_FILES: usize = 10;

const FREE_MODEL: usize = 0x737F0;
const HIDE_MODEL: usize = 0x73570;
const SOUNDS_ON: usize = 0x74430;
const FIND_OBJECT: usize = 0x1C0910;
const MODELS: usize = 0x975990;

/// In a slot: the block with the kart's models.
const BLOCK: usize = 0x198;
/// In the block: the cockpit's models, which have the same layout.
const COCKPIT: usize = 0x2F10;
const HAS_COCKPIT: usize = 0x2F08;
const HAS_ENGINE_SOUNDS: usize = 0x5E30;
/// Whether the sounds are on, and two volumes
const SOUNDS: usize = 0x5E24;
const IS_HIDDEN: usize = 0x80F4;
/// Chassis, tyres, rims, engine, intake, tank, seat, bumpers, sidepods, driver, helmet and dash.
const PARTS: [usize; 19] = [
    0x0, 0x10, 0x14, 0x18, 0x1C, 0x30, 0x34, 0x38, 0x3C, 0xE4, 0x198, 0x368, 0x36C, 0x370, 0x374,
    0x378, 0x870, 0x874, 0x928,
];

/// In a model: its textures.
const TEXTURE_COUNT: usize = 536;
const TEXTURES: usize = 544;
const TEXTURE_RECORD: usize = 72;
const TEXTURE_KEY: usize = 132;

type Name = [u8; 100];
type Key = [u8; 16];
/// Each part's textures, by which the engine tells pictures apart.
type Textures = BTreeMap<(usize, Name), Key>;

#[derive(Clone, Debug, Default, PartialEq)]
struct Wish {
    look: Option<KartLook>,
    paints: Vec<CString>,
}

struct Held {
    script: ScriptId,
    kart: i32,
    wish: Wish,
    /// What the kart has now
    shown: Wish,
    /// The kart's own look, over which `shown` was put on
    own: Option<KartLook>,
    /// The textures that the paints have changed
    painted: Textures,
    /// The files may have other pixels than before
    is_new: bool,
}

thread_local! {
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(vec![]) };
    /// The slots whose kart the game has loaded anew.
    static RELOADED: RefCell<Vec<usize>> = const { RefCell::new(vec![]) };
    static IS_LOADING: Cell<bool> = const { Cell::new(false) };
}

/// What to do with a kart to fulfil a wish.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Paint,
    /// Loads it anew, and then paints it
    Load,
}

fn step(shown: &Wish, wish: &Wish, is_new: bool) -> Step {
    if shown.look != wish.look || (wish.paints.is_empty() && !shown.paints.is_empty()) {
        Step::Load
    } else if shown.paints != wish.paints || (is_new && !wish.paints.is_empty()) {
        Step::Paint
    } else {
        Step::Nothing
    }
}

/// The address of a kart's models, if it has some.
fn block(kart: i32) -> Option<usize> {
    let block = game::base() + state::slot(kart)? + BLOCK;
    (read(block, 0) != 0).then_some(block)
}

fn read(block: usize, offset: usize) -> c_int {
    // SAFETY: the callers' offsets lie in the block, which is static data.
    unsafe { ((block + offset) as *const c_int).read_unaligned() }
}

fn hold(script: ScriptId, kart: i32, change: impl FnOnce(&mut Held)) -> Result<(), Refusal> {
    if kart < 0 {
        return Err("a spawned kart has the look it was made with".into());
    }
    if block(kart).is_none() {
        return Err(Refusal::Failed(format!("there is no kart {kart}")));
    }
    HELD.with_borrow_mut(|all| {
        let index = all.iter().position(|held| held.kart == kart);
        let held = match index {
            // One that waits to be taken off belongs to nobody
            Some(index) if all[index].script != script && !is_over(&all[index]) => {
                return Err(Refusal::Taken(all[index].script));
            }
            Some(index) => &mut all[index],
            None => {
                all.push(Held {
                    script,
                    kart,
                    wish: Wish::default(),
                    shown: Wish::default(),
                    own: None,
                    painted: Textures::new(),
                    is_new: false,
                });
                let last = all.len() - 1;
                &mut all[last]
            }
        };
        held.script = script;
        change(held);
        Ok(())
    })
}

fn is_over(held: &Held) -> bool {
    held.wish == Wish::default()
}

pub fn hold_look(script: ScriptId, kart: i32, look: &KartLook) -> Result<(), Refusal> {
    if block(kart).is_some() {
        karts::check(look)?;
    }
    hold(script, kart, |held| held.wish.look = Some(*look))
}

pub fn hold_paints(script: ScriptId, kart: i32, files: &[PathBuf]) -> Result<(), Refusal> {
    if files.is_empty() || files.len() > MOST_FILES {
        return Err(Refusal::Failed(format!(
            "{} is not from 1 to {MOST_FILES} files",
            files.len()
        )));
    }
    let paints = files
        .iter()
        .map(|file| {
            // The engine says nothing about a missing one
            let is_paint = std::fs::File::open(file)
                .and_then(|mut file| {
                    let mut magic = [0; 4];
                    std::io::Read::read_exact(&mut file, &mut magic).map(|()| magic)
                })
                .map_err(|error| Refusal::Failed(format!("{}: {error}", file.display())))?;
            if &is_paint != b"PNT\0" {
                return Err(Refusal::Failed(format!("{} is no paint", file.display())));
            }
            ansi::path(file).ok_or_else(|| {
                Refusal::Failed(format!("the game can't use the path {}", file.display()))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    hold(script, kart, |held| {
        held.wish.paints = paints;
        held.is_new = true;
    })
}

fn release(fits: impl Fn(&Held) -> bool, change: impl Fn(&mut Wish)) {
    HELD.with_borrow_mut(|all| {
        for held in all.iter_mut().filter(|held| fits(held)) {
            change(&mut held.wish);
        }
    });
}

pub fn release_look(script: ScriptId, kart: i32) {
    release(
        |held| (held.script, held.kart) == (script, kart),
        |wish| wish.look = None,
    );
}

pub fn release_paints(script: ScriptId, kart: i32) {
    release(
        |held| (held.script, held.kart) == (script, kart),
        |wish| wish.paints.clear(),
    );
}

/// The karts of a stopped script get their own look back on the next frame.
pub fn remove(script: ScriptId) {
    release(|held| held.script == script, |wish| *wish = Wish::default());
}

/// The event closes, and the game frees its karts.
pub fn close() {
    HELD.take();
    RELOADED.take();
}

/// Notes when the game loads the chassis of a kart, which comes first.
pub fn change(call: &EngineCall) {
    if !matches!(call.id(), LOAD | COPY) || IS_LOADING.get() {
        return;
    }
    if HELD.with_borrow(Vec::is_empty) {
        return;
    }
    let place = (call.argument(0) as usize).wrapping_sub(game::base());
    if let Some(slot) = place
        .checked_sub(BLOCK)
        .filter(|slot| state::is_slot(*slot))
    {
        RELOADED.with_borrow_mut(|slots| slots.push(slot));
    }
}

/// Swaps what scripts wish. Between the game's own work with the karts.
pub fn frame() {
    if HELD.with_borrow(Vec::is_empty) {
        return;
    }
    let reloaded = RELOADED.take();
    let mut index = 0;
    // Out of the list meanwhile: the game's functions make engine calls, which look at the list
    while let Some(mut held) =
        HELD.with_borrow_mut(|all| (index < all.len()).then(|| all.remove(index)))
    {
        // The driver has left, or the kart isn't loaded yet
        let Some(slot) = state::slot(held.kart) else {
            continue;
        };
        if let Some(block) = block(held.kart) {
            let own = state::kart_look(held.kart);
            let is_changed = held.own.is_some() && held.own != own;
            if reloaded.contains(&slot) || is_changed {
                held.painted.clear();
                // A paint that the game changed is put on over ours, so only a load is sure
                held.shown = Wish::default();
                if is_changed && !reloaded.contains(&slot) && !is_over(&held) {
                    load(block, held.wish.look.or(own).as_ref());
                    held.shown.look = held.wish.look;
                }
            }
            held.own = own;
            update(&mut held, block);
        }
        if !is_over(&held) {
            HELD.with_borrow_mut(|all| all.insert(index, held));
            index += 1;
        }
    }
}

fn update(held: &mut Held, block: usize) {
    let step = step(&held.shown, &held.wish, held.is_new);
    held.is_new = false;
    if step == Step::Nothing {
        return;
    }
    if step == Step::Load {
        load(block, held.wish.look.or(held.own).as_ref());
        held.painted.clear();
    }
    if !held.wish.paints.is_empty() {
        let painted = paint(block, &held.wish.paints);
        // What the paints before had and these lack would stay
        let is_left = |name: &(usize, Name)| !painted.contains_key(name);
        if !painted.is_empty() && held.painted.keys().any(is_left) {
            load(block, held.wish.look.or(held.own).as_ref());
            held.painted = paint(block, &held.wish.paints);
        } else {
            held.painted.extend(painted);
        }
    }
    held.shown = held.wish.clone();
}

/// Loads all models of a kart anew.
fn load(block: usize, look: Option<&KartLook>) {
    let Some(look) = look else { return };
    let mut flags = 0;
    if read(block, HAS_COCKPIT) == 0 {
        flags |= NO_COCKPIT;
    }
    if read(block, HAS_ENGINE_SOUNDS) == 0 {
        flags |= NO_SOUNDS;
    }
    let is_hidden = read(block, IS_HIDDEN) != 0;
    let has_sounds = read(block, SOUNDS) != 0;
    // The game counts them from 1
    let [first, second] =
        [4, 8].map(|part| f32::from_bits(read(block, SOUNDS + part) as u32) - 1.0);
    IS_LOADING.set(true);
    // SAFETY: the block is one of the game's, which its own functions free and fill.
    let result = unsafe {
        type Simple = unsafe extern "C" fn(*mut u8) -> c_int;
        let simple = |rva: usize| -> Simple { std::mem::transmute(game::base() + rva) };
        let models = block as *mut u8;
        simple(FREE_MODEL)(models);
        // Or a load that fails would leave handles of what is gone
        models.write_bytes(0, MODEL_SIZE);
        let result = karts::load(models, look, flags);
        if result.is_ok() && has_sounds {
            type Sounds = unsafe extern "C" fn(*mut u8, f32, f32) -> c_int;
            let sounds: Sounds = std::mem::transmute(game::base() + SOUNDS_ON);
            sounds(models, first, second);
        }
        if result.is_ok() && is_hidden {
            simple(HIDE_MODEL)(models);
        }
        result
    };
    IS_LOADING.set(false);
    if let Err(Refusal::Failed(reason)) = result {
        log::error(format!("a kart could not be loaded: {reason}"));
    }
}

/// Puts paints on all models of a kart. Returns the textures they changed.
fn paint(block: usize, paints: &[CString]) -> Textures {
    let files = paints
        .iter()
        .map(|file| file.as_bytes())
        .collect::<Vec<_>>();
    let files = CString::new(files.join(&b'|')).unwrap_or_default();
    let before = textures(block);
    for (_, handle) in parts(block) {
        // SAFETY: the model exists, and the engine reads the text.
        unsafe { game::engine()(REPAINT, handle, files.as_ptr()) };
    }
    let mut after = textures(block);
    after.retain(|name, key| before.get(name) != Some(key));
    after
}

/// The models of a kart, from outside and in the cockpit, with their places.
fn parts(block: usize) -> Vec<(usize, c_int)> {
    let sets = if read(block, HAS_COCKPIT) == 0 {
        &[0][..]
    } else {
        &[0, COCKPIT]
    };
    sets.iter()
        .flat_map(|set| PARTS.map(|part| set + part))
        .map(|place| (place, read(block, place)))
        .filter(|(_, handle)| *handle != 0)
        .collect()
}

fn textures(block: usize) -> Textures {
    let mut textures = Textures::new();
    for (part, handle) in parts(block) {
        // SAFETY: the function looks the handle up and answers null if it isn't there. A model has
        // this many records, each beginning with the address of a texture.
        unsafe {
            let find: unsafe extern "C" fn(usize, c_int) -> usize =
                std::mem::transmute(game::base() + FIND_OBJECT);
            let model = find(game::read(MODELS), handle);
            if model == 0 {
                continue;
            }
            let count = ((model + TEXTURE_COUNT) as *const c_int).read_unaligned();
            let records = ((model + TEXTURES) as *const usize).read_unaligned();
            for index in 0..count.max(0) as usize {
                let texture = ((records + TEXTURE_RECORD * index) as *const usize).read_unaligned();
                if texture != 0 {
                    let name = (texture as *const Name).read_unaligned();
                    let key = ((texture + TEXTURE_KEY) as *const Key).read_unaligned();
                    textures.insert((part, name), key);
                }
            }
        }
    }
    textures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kart_is_loaded_only_if_paint_is_not_enough() {
        let own = Wish::default();
        let look = Wish {
            look: Some(KartLook::default()),
            ..Wish::default()
        };
        let paint = |file: &std::ffi::CStr| Wish {
            paints: vec![file.to_owned()],
            ..Wish::default()
        };
        let (red, blue) = (paint(c"red.pnt"), paint(c"blue.pnt"));
        assert_eq!(step(&own, &own, true), Step::Nothing);
        assert_eq!(step(&own, &look, false), Step::Load);
        assert_eq!(step(&look, &own, false), Step::Load);
        assert_eq!(step(&own, &red, true), Step::Paint);
        assert_eq!(step(&red, &blue, true), Step::Paint);
        assert_eq!(step(&red, &red, false), Step::Nothing);
        assert_eq!(step(&red, &red, true), Step::Paint);
        assert_eq!(step(&red, &own, false), Step::Load);
    }

    #[test]
    fn without_the_game_no_kart_has_a_look() {
        assert!(hold_look(1, 7, &KartLook::default()).is_err());
        assert!(hold_look(1, -7, &KartLook::default()).is_err());
        assert!(hold_paints(1, 7, &[]).is_err());
        assert!(hold_paints(1, 7, &[PathBuf::from("missing.pnt")]).is_err());
        release_look(1, 7);
        remove(1);
        frame();
        close();
    }
}
