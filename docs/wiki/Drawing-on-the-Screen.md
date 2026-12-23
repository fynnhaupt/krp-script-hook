A script can draw texts, shapes and images over the finished picture, on every screen of the game. This is the overlay.

To draw in the world instead, see [Objects in the world](Objects-in-the-World). For a window with buttons, see [Panels](Panels).

## Draw in every frame

`context.draw()` gives a `Draw`, whose functions draw. A drawing is there for one frame, so draw it anew in every `Script::frame`:

```rust
use krp_script_hook_sdk::{Color, Context, Result, Script, script};

struct Clock {
    seconds: f32,
}

impl Script for Clock {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self { seconds: 0.0 })
    }

    fn frame(&mut self, context: &mut Context) {
        self.seconds += context.elapsed();
        let text = format!("{:.0} s", self.seconds);
        let draw = context.draw();
        draw.rectangle((40.0, 40.0), 200.0, 60.0, Color::BLACK.alpha(0.6));
        draw.text((55.0, 50.0), 40.0, Color::WHITE, &text);
    }
}

script!(Clock);
```

- Draw in `frame` or `hotkey`. What a script draws in `event`, `telemetry` or `load` may not show up, as these can run before the frame begins. Keep what they find out in the script, and draw it in `frame`.
- Later drawings cover earlier ones. Those of scripts that started later cover those of the others.
- In a headset the overlay isn't visible, only on the monitor.
- A script can draw at most 50,000 shapes in a frame. What comes after them is left out.

## Know the units

The top left is `(0, 0)`. The screen is always 1080 units high (`SCREEN_HEIGHT`), so a drawing has the same size in every resolution. `draw.width()` gives the width: 1920 at 16:9, and another one for other shapes of the screen.

To place something at the right or in the middle, start from the width:

```rust
use krp_script_hook_sdk::{Color, Context, SCREEN_HEIGHT};

fn frame_corners(context: &mut Context) {
    let draw = context.draw();
    let (width, size) = (draw.width(), 20.0);
    for x in [0.0, width - size] {
        for y in [0.0, SCREEN_HEIGHT - size] {
            draw.rectangle((x, y), size, size, Color::YELLOW);
        }
    }
}
```

A place is a `Point` with `x` and `y`. A pair such as `(40.0, 60.0)` works too, except in `quad`, which takes `Point`s.

## Draw text

| Function | Draws |
| --- | --- |
| `text(at, size, color, text)` | A line of text, given by its top left corner and the height of the line. |
| `text_with(at, size, color, font, align, text)` | The same in a font, with its left end, its middle or its right end at the place. |
| `text_width(size, font, text)` | Nothing: it tells how wide a line of text gets. |

```rust
use krp_script_hook_sdk::{Align, Color, Context, Font};

/// A text in the middle of the screen, on a dark strip that fits it.
fn show_banner(context: &mut Context, text: &str) {
    const SIZE: f32 = 50.0;
    let draw = context.draw();
    let middle = draw.width() / 2.0;
    let width = draw.text_width(SIZE, Font::BOLD, text) + 40.0;
    draw.rectangle((middle - width / 2.0, 90.0), width, SIZE + 20.0, Color::BLACK.alpha(0.7));
    draw.text_with((middle, 100.0), SIZE, Color::YELLOW, Font::BOLD, Align::CENTER, text);
}
```

| `Font` | For |
| --- | --- |
| `NORMAL` | Most texts. |
| `BOLD` | Headings. |
| `MONO` | Columns: all characters have the same width. |

| `Align` | At the place is |
| --- | --- |
| `LEFT` | The left end of the text. |
| `CENTER` | Its middle. |
| `RIGHT` | Its right end. |

Each call draws a single line. For several lines, call it several times and move `y` down.

## Draw shapes

| Function | Draws |
| --- | --- |
| `rectangle(at, width, height, color)` | A filled rectangle, given by its top left corner and its size. |
| `line(from, to, thickness, color)` | A line. |
| `circle(center, radius, color)` | A filled circle. |
| `quad(corners, color)` | A filled surface with four corners, in order around it. No corner may point inwards. |

```rust
use krp_script_hook_sdk::{Color, Context, Point};

/// A dial with a needle, for a value from 0 to 1.
fn show_dial(context: &mut Context, value: f32) {
    let draw = context.draw();
    let center = Point { x: 160.0, y: 920.0 };
    let angle = (value.clamp(0.0, 1.0) * 270.0 - 135.0).to_radians();
    let tip = (center.x + 90.0 * angle.sin(), center.y - 90.0 * angle.cos());
    draw.circle(center, 110.0, Color::BLACK.alpha(0.6));
    draw.line(center, tip, 6.0, Color::RED);
    draw.circle(center, 10.0, Color::WHITE);
}

/// A slanted bar.
fn show_slanted_bar(context: &mut Context) {
    let corners = [(60.0, 700.0), (40.0, 740.0), (340.0, 740.0), (360.0, 700.0)];
    context.draw().quad(corners.map(Point::from), Color::BLUE);
}
```

## Choose colours

A `Color` has `red`, `green`, `blue` and `alpha`, each from 0 to 1. `alpha` says how much it covers: 0 is invisible.

- `Color::rgb(red, green, blue)` makes a colour that covers fully.
- `color.alpha(0.5)` is the same colour, covering this much.
- The constants are `WHITE`, `BLACK`, `RED`, `GREEN`, `BLUE` and `YELLOW`. `Color::default()` is white.

All of these also work in constants:

```rust
use krp_script_hook_sdk::Color;

const BACKGROUND: Color = Color::rgb(0.1, 0.1, 0.15).alpha(0.8);
```

## Show an image

`context.load_image(path)` loads a PNG or JPEG file. A relative path starts at the [script's folder](How-Scripts-Work). Load it once, in `load`, and keep it in the script. `draw.image(&image, at, width, height, tint)` draws it into a rectangle. `Color::WHITE` leaves its colours as they are.

```rust
use krp_script_hook_sdk::{Color, Context, Image, Result, Script, script};

struct Logo {
    image: Image,
}

impl Script for Logo {
    fn load(context: &mut Context) -> Result<Self> {
        let image = context.load_image("logo.png")?;
        Ok(Self { image })
    }

    fn frame(&mut self, context: &mut Context) {
        let height = 80.0;
        let width = height * self.image.width() as f32 / self.image.height() as f32;
        let draw = context.draw();
        let at = (draw.width() - width - 30.0, 30.0);
        draw.image(&self.image, at, width, height, Color::WHITE.alpha(0.9));
    }
}

script!(Logo);
```

- `width()` and `height()` of an `Image` are in pixels.
- An image is at most 8192 pixels wide and high.
- `load_image` fails if the file is missing or isn't such an image. In `load`, `?` then keeps the script from starting.
- Dropping an `Image` frees its memory. Its drawings of this frame then don't show either, so don't load an image inside `frame` only to draw it once.

## Make an image from pixels

`context.create_image(width, height, &pixels)` makes an image from its pixels, row by row from the top. Each pixel has red, green, blue and alpha, from 0 to 255. `image.update(&pixels)` replaces them later.

```rust
use krp_script_hook_sdk::{Context, Image, Result};

const SIZE: u32 = 64;

/// A square that gets brighter to the right.
fn pixels(blue: u8) -> Vec<[u8; 4]> {
    (0..SIZE * SIZE)
        .map(|index| [(index % SIZE * 4) as u8, 0, blue, 255])
        .collect()
}

fn make(context: &mut Context) -> Result<Image> {
    context.create_image(SIZE, SIZE, &pixels(0))
}

fn turn_blue(image: &mut Image) -> Result<()> {
    image.update(&pixels(255))
}
```

- Both fail if the number of pixels doesn't fit the size of the image.
- After `update`, what draws the image shows the new pixels from this frame on, also if it was drawn before in the frame.
- The pixels go to the graphics card anew each time, so a large image in every frame costs frame rate.

`Shape` and `ImageInfo` in the API reference belong to the C interface. A script doesn't need them.

## See also

- [Panels](Panels), [Input](Input), [Reading the game](Reading-the-Game), [Cameras and HUD](Cameras-and-HUD) to hide the game's own HUD
- A server script can [show texts to players](Server-Acting-on-Players) too.
- Examples: [`hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/hello.rs), [`dashboard`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/dashboard.rs)
- docs.rs: [`Draw`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Draw.html), [`Image`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Image.html), [`Color`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Color.html)
