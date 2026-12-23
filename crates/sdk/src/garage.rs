//! What the player keeps in the garage: saved setups and tyre sets.

use crate::abi::Str;
use crate::{Context, Error, Result, Text};

/// A setup that the player has saved for the kart and the track.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedSetup {
    /// Its name.
    pub name: Text<100>,
    /// It was the last one loaded or saved. The kart's setup may have changed since then.
    pub is_loaded: bool,
}

/// A set of tyres of the player's kart. Its number is its place in
/// [`Context::tyre_sets`], from 0, and also the index for
/// [`SetupItem::TYRE_SET`](crate::SetupItem::TYRE_SET).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TyreSet {
    /// Its name, such as `Medium 1`.
    pub name: Text<100>,
    /// Its type, as the index for [`SetupItem::TYRE_TYPE`](crate::SetupItem::TYRE_TYPE).
    pub tyre_type: i32,
    /// It is on the kart.
    pub is_fitted: bool,
    /// Wear of each tyre's three zones from 0 (new) to 1. Front left, front right, rear left, rear
    /// right.
    pub wear: [[f32; 3]; 4],
}

/// # Saved setups and tyre sets
///
/// Those of the player's kart, with the limits of the game's garage: what the server's
/// [rules](Context::rules) don't allow gives an error or, in a loaded setup, stays as it is. What
/// changes the kart works only while it is in the pit and the player hasn't opened the garage. To
/// change single items of the setup, see [`change_setup`](Context::change_setup).
impl Context {
    /// The setups that the player has saved for this kart on this track, sorted by name. Those that
    /// come with a kart aren't among them, nor those with a [name](Self::save_setup) that a script
    /// can't use.
    pub fn saved_setups(&self) -> Vec<SavedSetup> {
        self.list(self.api.saved_setups)
    }

    /// Puts a saved setup on the player's kart, as the game's garage does. It counts from when the
    /// kart next leaves the pit. The next session begins with the one that the player has chosen in
    /// the garage.
    ///
    /// Fails and changes nothing if there is no such setup, or if it is for another kart, damaged,
    /// or has something that the kart doesn't offer. With a [fixed
    /// setup](crate::EventRules::has_fixed_setup), only what the server leaves free is taken from it.
    pub fn load_setup(&mut self, name: &str) -> Result<()> {
        if name.is_empty() {
            return Err(Error::new("a setup needs a name"));
        }
        // SAFETY: on the main thread, with a text that lasts as long as the call.
        self.check(unsafe { (self.api.load_setup)(self.script, Str::new(name)) })
    }

    /// Puts the setup on the player's kart that it has when it is new. Otherwise as
    /// [`load_setup`](Self::load_setup).
    pub fn load_default_setup(&mut self) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.load_setup)(self.script, Str::new("")) })
    }

    /// Saves the present setup of the player's kart, with the player's notes, for this kart on this
    /// track. The garage lists it and shows it as the loaded one. Works on the track too, but
    /// not while the player has the garage open.
    ///
    /// Fails if there is a setup of this name, in capital or small letters. A name takes up to 95
    /// bytes. It can't have `<>:"/\|?*` or characters that the system's code page doesn't have, end
    /// with a dot, or begin or end with a space.
    pub fn save_setup(&mut self, name: &str) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.save_setup)(self.script, Str::new(name), false) })
    }

    /// The same, but replaces a setup of this name. **What the player had saved there is lost**, so
    /// ask before, or use it only for names that the script has given.
    pub fn overwrite_setup(&mut self, name: &str) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.save_setup)(self.script, Str::new(name), true) })
    }

    /// The tyre sets of the player's kart, of all types.
    pub fn tyre_sets(&self) -> Vec<TyreSet> {
        self.list(self.api.tyre_sets)
    }

    /// Puts another set on the player's kart, by its number. If it is of another type, the
    /// pressures become those that this type has at first, as in the garage. With a [fixed
    /// setup](crate::EventRules::has_fixed_setup) that needs
    /// [`can_change_tyres`](crate::EventRules::can_change_tyres).
    pub fn fit_tyre_set(&mut self, set: usize) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.fit_tyre_set)(self.script, number(set)) })
    }

    /// Makes a set new: takes its wear and heat away. Fails where the sets are
    /// [limited](crate::Rules::limited_tyre_sets).
    ///
    /// Elsewhere the set on the kart also becomes new whenever it leaves the pit, unless the player
    /// has switched [that aid](crate::Aid::AUTO_TYRE_CHANGE) off.
    pub fn renew_tyre_set(&mut self, set: usize) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.renew_tyre_set)(self.script, number(set)) })
    }
}

/// The hook refuses a number that no set has.
fn number(set: usize) -> i32 {
    i32::try_from(set).unwrap_or(i32::MAX)
}
