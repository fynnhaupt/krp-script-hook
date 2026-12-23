//! Saved setups and tyre sets: a word for the function, then its argument.

use krp_script_hook_sdk::{Context, Result};

fn done(result: Result<()>) -> Vec<String> {
    vec![result.map_or_else(|error| format!("ERROR {error}"), |()| "ok".to_owned())]
}

pub fn answer(context: &mut Context, arguments: &[String]) -> Option<Vec<String>> {
    let word = || arguments.get(1).map(String::as_str);
    let set = || word()?.parse::<usize>().ok();
    Some(match arguments.first()?.as_str() {
        "setups" => {
            let setups = context.saved_setups();
            let names = setups.iter().map(|setup| {
                let mark = if setup.is_loaded { " (loaded)" } else { "" };
                format!("{}{mark}", setup.name)
            });
            vec![format!("setups: {}", names.collect::<Vec<_>>().join(", "))]
        }
        "load" => done(context.load_setup(word()?)),
        "default" => done(context.load_default_setup()),
        "save" => done(context.save_setup(word()?)),
        "overwrite" => done(context.overwrite_setup(word()?)),
        "tyres" => {
            let sets = context.tyre_sets();
            let lines = sets.iter().map(|set| format!("{set:?}"));
            std::iter::once(format!("tyre sets: {}", sets.len()))
                .chain(lines)
                .collect()
        }
        "fit" => done(context.fit_tyre_set(set()?)),
        "renew" => done(context.renew_tyre_set(set()?)),
        _ => return None,
    })
}
