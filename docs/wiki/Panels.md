A panel is a window with buttons, sliders and other widgets that the SDK draws for a script. The player uses it with the mouse, can move it by its title bar, and can go on driving meanwhile.

## Open and close a panel

Keep the `Panel` in the script, and call `show` in every frame while it is open. The function that you pass adds the widgets, from top to bottom. This script opens a panel with F1:

```rust
use krp_script_hook_sdk::{Context, Hotkey, Key, Panel, Result, Script, script};

struct Settings {
    panel: Panel,
    is_open: bool,
    has_lights: bool,
    volume: f32,
}

impl Script for Settings {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F1)?;
        Ok(Self {
            panel: Panel::new("Settings"),
            is_open: false,
            has_lights: true,
            volume: 0.5,
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.is_open = !self.is_open;
        if !self.is_open {
            self.panel.close(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if !self.is_open {
            return;
        }
        let shown = self.panel.show(context, |ui| {
            ui.checkbox("Lights", &mut self.has_lights);
            ui.slider("Volume", &mut self.volume, 0.0..=1.0);
            ui.space();
            if ui.button("Write into the log") {
                ui.context().log().info("clicked");
            }
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context.log().warning(format!("the panel can't open: {error}"));
            false
        });
    }
}

script!(Settings);
```

`show` returns

- `Ok(true)` while the panel stays open,
- `Ok(false)` once the player closes it with the cross,
- an error if another script has the [input](Input#take-the-mouse-or-all-input).

**Call `close` when the script stops showing the panel by itself**, as in `hotkey` above. It gives the mouse back to the game. After the cross it isn't needed.

Show only one panel at a time. A script has the input once, so two panels would take the clicks and the typed text from each other. For more room, use [tabs](#split-it-into-pages).

The panel takes the mouse, and everything while the player edits a text field. Then nobody drives the kart.

## Set its place and width

| Function | Does |
| --- | --- |
| `Panel::new(title)` | Makes a panel near the top left of the screen, 420 wide. |
| `.at((x, y))` | Puts its top left corner elsewhere. |
| `.width(width)` | Changes its width. |

The height follows from the widgets. The units are those of the [overlay](Drawing-on-the-Screen#know-the-units).

```rust
use krp_script_hook_sdk::Panel;

fn wide_panel() -> Panel {
    Panel::new("Karts").at((700.0, 200.0)).width(600.0)
}
```

## Pick the widgets

The function gets a `Ui`. Each of its functions adds one widget below the last one. A widget changes the value that you pass, so keep the value in the script.

| Widget | Shows | Returns `true` |
| --- | --- | --- |
| `label(text)` | A line of text. | |
| `button(text)` | A button. | when it is clicked |
| `checkbox(text, &mut bool)` | A box to tick. | when it changes |
| `slider(text, &mut f32, range)` | A number between two limits, to drag. | when it changes |
| `text_field(hint, &mut String)` | A line of text to edit after a click on it. The hint shows while it is empty. | when the player presses Enter |
| `choice(text, &mut usize, options)` | One of several options, by its place among them. A click opens the list. | when the player chooses another one |
| `color(text, &mut Color)` | A colour. A click opens a slider for each of red, green and blue. How much it covers stays. | when it changes |
| `tabs(&mut usize, names)` | One of several pages, by its place in the names. | when the player changes to another |
| `progress(text, part)` | A bar that shows how far something is, from 0 to 1. | |
| `space()` | Nothing: it leaves some room. | |

`ui.context()` gives the `Context`, so a button can act at once.

Widgets are told apart by their order, so **keep the order while the player uses one**. If a widget comes and goes, put it at the end, or show a `label` in its place.

## Act when a value changes

Sliders return `true` in each frame in which they change. That suits what costs little, such as a colour. Do slow work, such as writing a file, from a button instead.

A click can only be known inside the function. To do something with the script itself afterwards, note it in a variable:

```rust
use krp_script_hook_sdk::{Context, Panel, Result};

/// Returns whether the panel stays open.
fn show_karts(panel: &mut Panel, context: &mut Context, watched: &mut i32) -> Result<bool> {
    let karts = context.karts();
    let mut clicked = None;
    let is_open = panel.show(context, |ui| {
        ui.label(&format!("Watching kart {watched}"));
        for kart in &karts {
            if ui.button(&format!("{} {}", kart.number, kart.driver)) {
                clicked = Some(kart.number);
            }
        }
    })?;
    if let Some(number) = clicked {
        *watched = number;
    }
    Ok(is_open)
}
```

## Let the player type

A click on a `text_field` starts editing. The field then takes the whole keyboard, so the kart rolls on without a driver. Enter ends it, and so does a click elsewhere. Typing always goes to the end of the text, and Backspace deletes there.

```rust
use krp_script_hook_sdk::Ui;

/// Returns the name once it is entered.
fn ask_for_name(ui: &mut Ui, name: &mut String) -> Option<String> {
    let is_entered = ui.text_field("Your name", name);
    (is_entered && !name.is_empty()).then(|| name.clone())
}
```

The value changes with each character, before Enter.

## Offer a choice

`choice` works with the place in the list, from 0. A long list shows 8 options at once, and the mouse wheel scrolls it.

```rust
use krp_script_hook_sdk::{Font, Ui};

const FONTS: [(&str, Font); 3] = [
    ("Normal", Font::NORMAL),
    ("Bold", Font::BOLD),
    ("Mono", Font::MONO),
];

fn choose_font(ui: &mut Ui, selected: &mut usize) -> Font {
    ui.choice("Font", selected, &FONTS.map(|(name, _)| name));
    FONTS[*selected].1
}
```

Only one `choice` or `color` is open at a time. A click on it closes it again. If the place is outside the list, or the list is empty, the widget shows no option.

## Split it into pages

Show the widgets of the chosen page below the `tabs`:

```rust
use krp_script_hook_sdk::{Color, Ui};

#[derive(Default)]
struct Look {
    page: usize,
    name: String,
    size: f32,
    color: Color,
}

fn add(ui: &mut Ui, look: &mut Look) {
    ui.tabs(&mut look.page, &["Driver", "Look"]);
    match look.page {
        0 => _ = ui.text_field("Name", &mut look.name),
        _ => {
            ui.slider("Size", &mut look.size, 20.0..=200.0);
            ui.color("Colour", &mut look.color);
        }
    }
}
```

Changing the page closes an open list and ends editing.

## Show progress

`progress` takes a part from 0 to 1. Less shows an empty bar, more a full one.

```rust
use krp_script_hook_sdk::{Context, Ui};

fn show_fuel(ui: &mut Ui, number: i32) {
    let context: &Context = ui.context();
    let (Some(info), Some(state)) = (context.kart_info(number), context.kart_state(number)) else {
        return ui.label("The kart isn't on the track");
    };
    ui.progress(&format!("Fuel {:.1} l", state.fuel), state.fuel / info.tank);
}
```

## See also

- [Input](Input), [Drawing on the screen](Drawing-on-the-Screen)
- Examples: [`menu`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/menu.rs) has tabs and most widgets, [`tuning`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/tuning.rs) changes the kart, [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs) has a button for each question.
- docs.rs: [`Panel`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Panel.html), [`Ui`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Ui.html)
