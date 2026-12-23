//! Home screen layout in SpringBoard's format: pages of icons, page 0 is the dock.
//! Icons stay as raw plist values so unknown keys are written back untouched.

use anyhow::{Context, bail};
use plist::{Dictionary, Value};
use serde_json::{Value as Json, json};

pub type State = Vec<Vec<Value>>;

const FOLDER_PAGE: usize = 9;

pub fn from_plist(value: Value) -> anyhow::Result<State> {
    value
        .into_array()
        .context("unexpected layout format")?
        .into_iter()
        .map(|page| page.into_array().context("unexpected layout page"))
        .collect()
}

pub fn to_plist(state: &State) -> Value {
    Value::Array(state.iter().cloned().map(Value::Array).collect())
}

pub fn text<'a>(icon: &'a Value, key: &str) -> Option<&'a str> {
    icon.as_dictionary()?.get(key)?.as_string()
}

fn is_folder(icon: &Value) -> bool {
    text(icon, "listType") == Some("folder")
}

/// Every icon of a folder, across its pages.
fn inside(folder: &Value) -> impl Iterator<Item = &Value> {
    folder
        .as_dictionary()
        .and_then(|d| d.get("iconLists"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
}

fn summary(icon: &Value) -> Json {
    if is_folder(icon) {
        return json!({"folder": text(icon, "displayName"),
                      "apps": inside(icon).map(summary).collect::<Vec<_>>()});
    }
    json!(text(icon, "displayName").or_else(|| text(icon, "iconType")))
}

pub fn summarize(state: &State) -> Vec<Json> {
    state
        .iter()
        .enumerate()
        .map(|(n, page)| json!({"page": n, "icons": page.iter().map(summary).collect::<Vec<_>>()}))
        .collect()
}

/// The icon pages inside every folder.
fn folder_pages(state: &mut State) -> impl Iterator<Item = &mut Vec<Value>> {
    state
        .iter_mut()
        .flatten()
        .filter(|icon| is_folder(icon))
        .filter_map(|icon| {
            icon.as_dictionary_mut()?
                .get_mut("iconLists")?
                .as_array_mut()
        })
        .flatten()
        .filter_map(Value::as_array_mut)
}

fn is_app_named(icon: &Value, name: &str) -> bool {
    !is_folder(icon) && text(icon, "displayName") == Some(name)
}

/// Removes the only app with that name, wherever it is.
fn take_app(state: &mut State, name: &str) -> anyhow::Result<Value> {
    let count = state
        .iter()
        .flatten()
        .map(|icon| {
            if is_folder(icon) {
                inside(icon).filter(|i| is_app_named(i, name)).count()
            } else {
                usize::from(is_app_named(icon, name))
            }
        })
        .sum::<usize>();
    if count != 1 {
        bail!("'{name}': se esperaba una app con ese nombre y hay {count}");
    }
    for page in state.iter_mut() {
        if let Some(i) = page.iter().position(|icon| is_app_named(icon, name)) {
            return Ok(page.remove(i));
        }
    }
    for list in folder_pages(state) {
        if let Some(i) = list.iter().position(|icon| is_app_named(icon, name)) {
            return Ok(list.remove(i));
        }
    }
    bail!("'{name}': no encontrada")
}

/// The layout with those apps inside the folder, which is created on `page` if missing.
pub fn move_to_folder(
    state: &State,
    folder: &str,
    apps: &[String],
    page: i64,
) -> anyhow::Result<State> {
    let mut state = state.clone();
    let Some(page) = usize::try_from(page)
        .ok()
        .filter(|p| (1..state.len()).contains(p))
    else {
        bail!(
            "pagina {page} no existe: hay de la 1 a la {}",
            state.len().saturating_sub(1)
        );
    };
    let mut moved = Vec::new();
    for app in apps {
        moved.push(take_app(&mut state, app)?);
    }

    let targets: Vec<(usize, usize)> = state
        .iter()
        .enumerate()
        .flat_map(|(p, icons)| {
            icons
                .iter()
                .enumerate()
                .filter(|(_, i)| is_folder(i) && text(i, "displayName") == Some(folder))
                .map(move |(i, _)| (p, i))
        })
        .collect();
    let (p, i, mut content) = match targets[..] {
        [] => {
            let mut new = Dictionary::new();
            new.insert("displayName".into(), folder.into());
            new.insert("listType".into(), "folder".into());
            state[page].push(new.into());
            (page, state[page].len() - 1, Vec::new())
        }
        [(p, i)] => (p, i, inside(&state[p][i]).cloned().collect()),
        _ => bail!("hay {} carpetas llamadas '{folder}'", targets.len()),
    };
    content.extend(moved);
    let pages = content
        .chunks(FOLDER_PAGE)
        .map(|c| Value::Array(c.to_vec()))
        .collect();
    if let Some(dictionary) = state[p][i].as_dictionary_mut() {
        dictionary.insert("iconLists".into(), Value::Array(pages));
    }

    // iOS does not accept empty folders.
    for icons in &mut state {
        icons.retain(|icon| !is_folder(icon) || inside(icon).next().is_some());
    }
    Ok(state)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn app(name: &str) -> Value {
        let mut d = Dictionary::new();
        d.insert("displayName".into(), name.into());
        d.insert("bundleIdentifier".into(), name.into());
        d.insert("unknownKey".into(), 7.into());
        d.into()
    }

    fn folder(name: &str, apps: &[&str]) -> Value {
        let mut d = Dictionary::new();
        d.insert("displayName".into(), name.into());
        d.insert("listType".into(), "folder".into());
        let page = Value::Array(apps.iter().map(|a| app(a)).collect());
        d.insert("iconLists".into(), Value::Array(vec![page]));
        d.into()
    }

    #[test]
    fn apps_move_from_pages_and_folders_and_empty_folders_disappear() {
        let state = vec![
            vec![app("Phone")],
            vec![app("A"), folder("tmp", &["B"])],
            vec![folder("Proxy 1", &["Z"])],
        ];
        let names = ["A".to_string(), "B".to_string()];
        let new = move_to_folder(&state, "Proxy 2", &names, 2).unwrap();
        assert_eq!(
            summarize(&new)[1..],
            [
                json!({"page": 1, "icons": []}),
                json!({"page": 2, "icons": [{"folder": "Proxy 1", "apps": ["Z"]},
                                             {"folder": "Proxy 2", "apps": ["A", "B"]}]}),
            ]
        );
        assert_eq!(state[1][0], app("A"));
        // Icons are moved as they are, unknown keys included.
        assert_eq!(inside(&new[2][1]).next(), Some(&app("A")));
    }

    #[test]
    fn folders_hold_nine_icons_per_page() {
        let names: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let state = vec![vec![], names.iter().map(|n| app(n)).collect()];
        let new = move_to_folder(&state, "F", &names, 1).unwrap();
        let pages = new[1][0].as_dictionary().unwrap()["iconLists"]
            .as_array()
            .unwrap();
        assert_eq!(pages.len(), 2);
    }

    #[test]
    fn a_missing_or_ambiguous_name_is_an_error() {
        let state = vec![vec![], vec![app("A"), app("B"), app("B")]];
        let missing = move_to_folder(&state, "F", &["A".into(), "nope".into()], 1);
        assert!(missing.unwrap_err().to_string().contains("hay 0"));
        assert!(move_to_folder(&state, "F", &["B".into()], 1).is_err());
        assert!(move_to_folder(&state, "F", &["A".into()], 2).is_err());
    }
}
