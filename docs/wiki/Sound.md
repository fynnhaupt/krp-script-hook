A script can play sounds and music of its own, and make the game's sounds louder, quieter or different. Only the player of this game hears it.

## Load a sound

| Function | What it does |
| --- | --- |
| `load_sound(path)` | Loads a WAV file, from the script's folder or a full path |
| `create_sound(samples, rate, channels)` | Makes a sound from samples of -1 to 1, with `rate` samples per second |

Both return a `Sound`. Keep it: dropping it stops it wherever it plays, and gives back what it replaces.

- A WAV file must be uncompressed, with 8 to 32 bits, mono or stereo.
- A sound has 1 or 2 channels and 1,000 to 192,000 samples per second. With 2 channels, left and right take turns.
- The game stands still while a sound loads. So load sounds in `Script::load`.

Scripts start before the game opens its audio. In `load` you can load sounds and [replace those of the game](#replace-a-sound-of-the-game), but nothing plays yet. Playing is an error until the first menu shows.

## Play a sound

`context.play_sound(&sound, &playback)` plays it. The same sound can play several times at once. This script beeps when the player presses B:

```rust
use krp_script_hook_sdk::{Context, Hotkey, Key, Playback, Result, Script, Sound, script};

struct Beeper {
    beep: Sound,
}

impl Script for Beeper {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::B)?;
        Ok(Self {
            beep: context.load_sound("beep.wav")?,
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        let playback = Playback {
            volume: 0.5,
            ..Playback::default()
        };
        if let Err(error) = context.play_sound(&self.beep, &playback) {
            context.log().warning(error.to_string());
        }
    }
}

script!(Beeper);
```

`Playback` says how it plays:

| Field | Default | Meaning |
| --- | --- | --- |
| `volume` | `1` | From 0 to 1, where 1 is as loud as the file |
| `pitch` | `1` | How much faster and higher, from 0.01 to 100: 1 is as in the file, 2 an octave higher |
| `is_looped` | `false` | Starts again whenever it ends. Can't change while it plays |
| `is_placed` | `false` | Comes from `position` and gets quieter with the distance. Otherwise it is equally loud everywhere. Can't change while it plays |
| `position` | the origin | Where it comes from |
| `velocity` | zero | How fast that place moves, in metres per second. What comes closer sounds higher |
| `reach` | `5` | In metres, up to 10,000. Up to this distance it has its full volume, at twice the distance half of it |

`Playback::at(position)` plays once from a place in the world. `.looped()` makes the same playback a loop.

- The volume of the game's settings applies to all sounds.
- Only the 32 loudest sounds are heard at a time. Scripts can have 256 playing at once, and more is an error.
- Sounds of a script go on while the game is paused.

## Change or stop a sound that plays

`play_sound` returns a `PlayingSound`. The sound goes on without it, so drop it if you don't want to change anything.

| Function | What it does |
| --- | --- |
| `is_playing()` | Whether it hasn't ended yet |
| `change(&playback)` | Changes volume, pitch, place, speed and reach. If one of the values is out of range, nothing changes at all, and there is no error |
| `stop()` | Stops it |

```rust
use krp_script_hook_sdk::{Context, Playback, PlayingSound};

/// Keeps a sound at a kart. Call it in `frame`.
fn move_along(context: &Context, playing: &mut PlayingSound, kart: i32) {
    if let Some(state) = context.kart_state(kart) {
        playing.change(&Playback {
            velocity: state.velocity,
            reach: 20.0,
            ..Playback::at(state.pose.position)
        });
    }
}
```

## Play music

Music is an Ogg Vorbis file that plays from the disk, from the script's folder or a full path.

```rust
use krp_script_hook_sdk::{Context, Error, Result};

/// Starts the next song when the last one is over.
fn play_on(context: &mut Context, song: &str) -> Result<()> {
    if context.is_music_playing() {
        return Ok(());
    }
    match context.play_music(song, 0.6) {
        Err(Error::Taken { by }) => {
            context.log().info(format!("{by} plays music already"));
            Ok(())
        }
        result => result,
    }
}
```

| Function | What it does |
| --- | --- |
| `play_music(path, volume)` | Plays a file in place of what this script played before |
| `is_music_playing()` | Whether this script's music is still playing |
| `set_music_volume(volume)` | Changes its volume |
| `stop_music()` | Stops it |

Volumes go from 0 to 1. The music volume in the game's settings applies as well. Only one piece of music can play in the whole game: `play_music` is an error if another script or the game's menu has it.

## Make the game's sounds louder or quieter

`context.hold_volume(kart, group, volume)` holds how loud some of the game's sounds are, as a multiple of what the game wants, from 0 to 4. Give the number of a kart, or `None` for everything of this kind. `release_volume(kart, group)` lets it go back.

```rust
use krp_script_hook_sdk::{Context, Result, SoundGroup};

/// All engines at a third, but the player's own as loud as before.
fn quiet_rivals(context: &mut Context, player: i32) -> Result<()> {
    context.hold_volume(None, SoundGroup::ENGINE, 0.33)?;
    // The two multiply
    context.hold_volume(Some(player), SoundGroup::ENGINE, 3.0)
}
```

| `SoundGroup` | What it covers | For one kart |
| --- | --- | --- |
| `EVERYTHING` | All sounds. With `None` it is the player's master volume, which covers everything that the game and the scripts play | yes |
| `ENGINE` | The engine with its limiter | yes |
| `GEARS` | Shifting | yes |
| `STARTER` | The starter | yes |
| `BRAKES` | The brakes | yes |
| `TYRES` | The tyres, rolling and sliding | yes |
| `IMPACTS` | Hits and scrapes | no |
| `WIND` | The wind in the cockpit view | no |
| `SIGNAL` | The signal at the start of a race | no |
| `INTERFACE` | The menus | no |

- Volumes for one kart and for all multiply.
- A single sound doesn't get louder than its file. `EVERYTHING` and `INTERFACE` don't get louder than the highest setting of the game.
- One script has a volume at a time. Others get `Error::Taken`.

## Replace a sound of the game

`context.replace_sound(kart, what, sample, &sound)` lets the game play your sound in place of one of its own. The game sets pitch and volume as for its own sound.

```rust
use krp_script_hook_sdk::{Context, GameSound, Result, Sound};

/// Another signal for the start of a race. Keep the sound as long as it should be used.
fn new_signal(context: &mut Context) -> Result<Sound> {
    let sound = context.load_sound("signal.wav")?;
    context.replace_sound(None, GameSound::SIGNAL, None, &sound)?;
    Ok(sound)
}
```

- `kart` is the number of a kart, or `None` for all, also those that come later. Impacts and the signal belong to no kart, so give `None` there.
- `sample` is one sample counted from 0, or `None` for all of them. Many sounds are mixed from several samples, for example one for each range of engine speed.
- Samples that play all the time, such as the engine's, are looped. So their ends must fit together.
- If another script already replaces the same sound, you get `Error::Taken`.
- `restore_sound(kart, what, sample)` gives the game its own sound back. Use the same kart and sample as before.

| `GameSound` | When it plays | Samples |
| --- | --- | --- |
| `ENGINE` | The engine on the throttle | 10, from low to high engine speed |
| `ENGINE_OFF_THROTTLE` | The engine off the throttle | 10, from low to high engine speed |
| `LIMITER` | The rev limiter, if the engine has a sound for it | 1 |
| `SHIFT` | A gear goes in, if the kart has gears | 1 |
| `MISSED_SHIFT` | A gear doesn't go in | 1 |
| `STARTER` | The starter, if the kart has one | 1 |
| `BRAKES` | The brakes | 2, from slow to fast wheels |
| `TYRES_ROLLING` | The tyres while they roll | 3 for each ground, from little to much slip |
| `TYRES_SLIDING` | The tyres while they slide | 3 for each ground, from little to much slip |
| `HIT_CONCRETE` | A kart hits concrete, a kerb or the asphalt | 4, from a light to a hard hit |
| `HIT_GRASS` | A kart hits grass or soil | 4, as above |
| `HIT_SAND` | A kart hits sand | 4, as above |
| `HIT_BARRIER` | A kart hits a metal barrier or hay bales | 4, as above |
| `HIT_TYRES` | A kart hits tyres | 4, as above |
| `HIT_FENCE` | A kart hits a wire fence | 4, as above |
| `HIT_KART` | A kart hits another | 4, as above |
| `SCRAPE_CONCRETE` | A kart scrapes along concrete, a kerb or the asphalt | 1 |
| `SCRAPE_GRASS` | A kart scrapes over grass or soil | 1 |
| `SCRAPE_SAND` | A kart scrapes over sand | 1 |
| `SCRAPE_BARRIER` | A kart scrapes along a metal barrier or hay bales | 1 |
| `SCRAPE_TYRES` | A kart scrapes along tyres | 1 |
| `SCRAPE_FENCE` | A kart scrapes along a wire fence | 1 |
| `SCRAPE_KART` | A kart scrapes along another | 1 |
| `SIGNAL` | The signal at the start of a race | 1 |

## When the script stops

All of its sounds and its music stop. The volumes it held go back, and the game has its own sounds again.

## See also

- [Content and settings](Content-and-Settings#read-the-players-settings), for the volumes that the player has set
- [Server: acting on players](Server-Acting-on-Players), for tones from a server script
- Example: [horn](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/horn.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
