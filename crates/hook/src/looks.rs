//! Other parts and paints for the game's karts. The recipes are from
//! `docs/research/live-swaps.md`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::{CString, c_int};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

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
pub const REPAINT: c_int = 158;
const MOST_FILES: usize = 10;

const FREE_MODEL: usize = 0x737F0;
const HIDE_MODEL: usize = 0x73570;
const SOUNDS_ON: usize = 0x74430;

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

/// A paint file, and the names of the textures it paints.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub path: CString,
    pub textures: BTreeSet<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Wish {
    look: Option<KartLook>,
    paints: Vec<Paint>,
}

impl Wish {
    fn textures(&self) -> BTreeSet<&Vec<u8>> {
        self.paints
            .iter()
            .flat_map(|paint| &paint.textures)
            .collect()
    }
}

struct Held {
    script: ScriptId,
    kart: i32,
    wish: Wish,
    /// What the kart has now
    shown: Wish,
    /// The kart's own look, over which `shown` was put on
    own: Option<KartLook>,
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
    // What the paints before had and the new ones lack would stay
    if shown.look != wish.look || !shown.textures().is_subset(&wish.textures()) {
        Step::Load
    } else if shown.paints != wish.paints || (is_new && !wish.paints.is_empty()) {
        Step::Paint
    } else {
        Step::Nothing
    }
}

/// The address of a kart's models, if it has some.
pub fn block(kart: i32) -> Option<usize> {
    let slot = state::slot(kart).filter(|slot| state::has_models(*slot))?;
    let block = game::base() + slot + BLOCK;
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
    if state::slot(kart).is_some_and(state::has_left) {
        return Err(Refusal::Failed(format!(
            "the driver of kart {kart} has left"
        )));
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
        .map(|file| read_paint(file))
        .collect::<Result<Vec<_>, _>>()?;
    hold(script, kart, |held| {
        held.wish.paints = paints;
        held.is_new = true;
    })
}

/// Looks into a paint file, as the engine says nothing about a missing one.
pub fn read_paint(file: &Path) -> Result<Paint, Refusal> {
    let textures = File::open(file)
        .and_then(textures)
        .map_err(|error| Refusal::Failed(format!("{}: {error}", file.display())))?
        .ok_or_else(|| Refusal::Failed(format!("{} is no paint", file.display())))?;
    let path = ansi::path(file).ok_or_else(|| {
        Refusal::Failed(format!("the game can't use the path {}", file.display()))
    })?;
    Ok(Paint { path, textures })
}

/// The names of the textures in a paint file, or nothing if it isn't a whole one. The layout is
/// from `docs/research/model-files.md`.
fn textures(mut file: impl Read + Seek) -> io::Result<Option<BTreeSet<Vec<u8>>>> {
    const TITLE: usize = 100;
    /// Name, width, height, key and the size of the pixels that follow
    const HEADER: usize = 128;
    const PIXELS: usize = 124;
    let size = file.seek(SeekFrom::End(0))?;
    file.rewind()?;
    let mut start = [0; 4 + TITLE + 4];
    if size < start.len() as u64 {
        return Ok(None);
    }
    file.read_exact(&mut start)?;
    if !start.starts_with(b"PNT\0") {
        return Ok(None);
    }
    let mut place = start.len() as u64;
    let mut names = BTreeSet::new();
    let number = |bytes: &[u8]| bytes.try_into().map_or(0, u32::from_le_bytes);
    for _ in 0..number(&start[4 + TITLE..]) {
        if size < place + HEADER as u64 {
            return Ok(None);
        }
        let mut header = [0; HEADER];
        file.seek(SeekFrom::Start(place))?;
        file.read_exact(&mut header)?;
        place += HEADER as u64 + u64::from(number(&header[PIXELS..]));
        let name = header[..TITLE].split(|byte| *byte == 0).next();
        names.insert(name.unwrap_or_default().to_vec());
    }
    Ok((place <= size).then_some(names))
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
        let Some(slot) = state::slot(held.kart) else {
            continue;
        };
        if state::has_left(slot) {
            // The recording may still show the kart, with its own look
            held.wish = Wish::default();
        }
        // Or it isn't loaded yet
        if let Some(block) = block(held.kart) {
            let own = state::kart_look(held.kart);
            let is_changed = held.own.is_some() && held.own != own;
            if reloaded.contains(&slot) || is_changed {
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
    }
    if !held.wish.paints.is_empty() {
        paint(block, &held.wish.paints);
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

/// Puts paints on all models of a kart.
fn paint(block: usize, paints: &[Paint]) {
    let paths = paints
        .iter()
        .map(|paint| paint.path.as_bytes())
        .collect::<Vec<_>>();
    let paths = CString::new(paths.join(&b'|')).unwrap_or_default();
    for handle in parts(block) {
        // SAFETY: the model exists, and the engine reads the text.
        unsafe { game::engine()(REPAINT, handle, paths.as_ptr()) };
    }
}

/// The models of a kart, from outside and in the cockpit.
fn parts(block: usize) -> Vec<c_int> {
    PARTS.iter().flat_map(|part| models(block, *part)).collect()
}

/// The models of one part, from outside and in the cockpit.
fn models(block: usize, part: usize) -> impl Iterator<Item = c_int> {
    let sets = if read(block, HAS_COCKPIT) == 0 {
        &[0][..]
    } else {
        &[0, COCKPIT]
    };
    sets.iter()
        .map(move |set| read(block, set + part))
        .filter(|handle| *handle != 0)
}

/// The models of one part of a kart, by its place in the block.
pub fn part(kart: i32, part: usize) -> impl Iterator<Item = c_int> {
    block(kart)
        .into_iter()
        .flat_map(move |block| models(block, part))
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
        let paint = |files: &[(&std::ffi::CStr, &str)]| Wish {
            paints: files
                .iter()
                .map(|(path, texture)| Paint {
                    path: (*path).to_owned(),
                    textures: [texture.as_bytes().to_vec()].into(),
                })
                .collect(),
            ..Wish::default()
        };
        let red = paint(&[(c"red.pnt", "body")]);
        let blue = paint(&[(c"blue.pnt", "body")]);
        let both = paint(&[(c"red.pnt", "body"), (c"helmet.pnt", "helmet")]);
        assert_eq!(step(&own, &own, true), Step::Nothing);
        assert_eq!(step(&own, &look, false), Step::Load);
        assert_eq!(step(&look, &own, false), Step::Load);
        assert_eq!(step(&own, &red, true), Step::Paint);
        assert_eq!(step(&red, &blue, true), Step::Paint);
        assert_eq!(step(&red, &red, false), Step::Nothing);
        assert_eq!(step(&red, &red, true), Step::Paint);
        assert_eq!(step(&red, &own, false), Step::Load);
        assert_eq!(step(&red, &both, true), Step::Paint);
        assert_eq!(step(&both, &red, true), Step::Load);
    }

    #[test]
    fn a_paint_file_tells_its_textures() {
        let mut file = b"PNT\0".to_vec();
        file.extend([0; 100]);
        file.extend(2_u32.to_le_bytes());
        for (name, pixels) in [("helmet", 9_u32), ("visor", 0)] {
            let mut header = [0; 128];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[124..].copy_from_slice(&pixels.to_le_bytes());
            file.extend(header);
            file.extend(vec![1; pixels as usize]);
        }
        let textures = |bytes: &[u8]| textures(io::Cursor::new(bytes.to_vec())).unwrap();
        let names = [b"helmet".to_vec(), b"visor".to_vec()];
        assert_eq!(textures(&file), Some(names.into()));
        assert_eq!(textures(&file[..file.len() - 1]), None);
        assert_eq!(textures(&file[..240]), None);
        assert_eq!(textures(b"PNT\0"), None);
        file[0] = b'Q';
        assert_eq!(textures(&file), None);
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
