use std::{collections::BTreeMap, env, fs, path::PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize};
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

pub const PREFIXES_DIR_NAME: &str = "Prefixes";

const SETTINGS_FILE_NAME: &str = "Cider.toml";

const RUNTIME_VERSION_KEY: &str = "runtime_version";
const DEFAULT_PREFIX_KEY: &str = "default_prefix";
const PREFIXES_KEY: &str = "prefixes";
const CUSTOM_DIR_KEY: &str = "custom_dir";
const RETINA_MODE_KEY: &str = "retina_mode";

#[derive(Default, Deserialize)]
pub struct Properties {
    pub runtime_version: String,
    pub default_prefix: Option<String>,
    #[serde(default)]
    pub prefixes: BTreeMap<String, PrefixProperties>,
}

#[derive(Default, Deserialize)]
pub struct PrefixProperties {
    pub custom_dir: Option<String>,
    #[serde(default)]
    pub retina_mode: bool,
}

macro_rules! settings_file {
    () => {
        app_support_dir()?.join(SETTINGS_FILE_NAME)
    };
}

impl Properties {
    pub fn load() -> Result<Self> {
        let settings_file = settings_file!();
        if settings_file.exists() {
            let settings_toml = fs::read_to_string(&settings_file)?;
            toml::from_str(&settings_toml).with_context(|| format!("Unable to parse settings `{}`", settings_file.display()))
        } else {
            Ok(Properties::default())
        }
    }

    pub fn save(&self) -> Result<()> {
        let settings_file = settings_file!();
        let mut settings_toml = if settings_file.exists() {
            fs::read_to_string(&settings_file)?.parse::<DocumentMut>()?
        } else {
            DocumentMut::new()
        };
        let root_table = settings_toml.as_table_mut();

        set_toml_value(root_table, RUNTIME_VERSION_KEY, Some(Value::from(&self.runtime_version)));
        set_toml_value(root_table, DEFAULT_PREFIX_KEY, self.default_prefix.as_deref().map(Value::from));

        let prefixes_table = root_table.entry(PREFIXES_KEY).or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        }).as_table_like_mut().with_context(|| format!("`{PREFIXES_KEY}` settings item is not a table"))?;

        let removed_prefixes: Vec<String> = prefixes_table.iter()
            .map(|(name, _)| name.to_owned())
            .filter(|name| !self.prefixes.contains_key(name))
            .collect();

        for name in removed_prefixes {
            prefixes_table.remove(&name);
        }

        for (name, prefix_properties) in &self.prefixes {
            if !prefixes_table.contains_key(name) {
                prefixes_table.insert(name, Item::Table(Table::new()));
            }
            let prefix_table = prefixes_table.get_mut(name)
                .and_then(Item::as_table_like_mut)
                .with_context(|| format!("Prefix `{name}` settings item is not a table"))?;

            set_toml_value(prefix_table, CUSTOM_DIR_KEY, prefix_properties.custom_dir.as_deref().map(Value::from));
            set_toml_value(prefix_table, RETINA_MODE_KEY, Some(Value::from(prefix_properties.retina_mode)));
        }

        fs::write(settings_file, settings_toml.to_string()).context("Unable to save settings")
    }
}

pub fn app_support_dir() -> Result<PathBuf> {
    let home_dir = env::home_dir().context("No home directory defined for the current user")?;
    let app_support_dir = home_dir.join("Library/Application Support/Cider");
    if !app_support_dir.exists() {
        let prefixes_dir = app_support_dir.join(PREFIXES_DIR_NAME);
        fs::create_dir_all(&prefixes_dir)?;
    }
    Ok(app_support_dir)
}

fn set_toml_value(table: &mut dyn TableLike, key: &str, value: Option<Value>) {
    if let Some(mut new) = value {
        if let Some(old) = table.get_mut(key).and_then(Item::as_value_mut) {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        } else {
            table.insert(key, Item::Value(new));
        }
    } else {
        table.remove(key);
    }
}
