use std::{path::PathBuf, process::{Command, Stdio}};

use anyhow::{anyhow, Context, Result};

use crate::{downloader, settings::{self, PrefixProperties, Properties}};

const GPTK_APP_FILE_NAME: &str = "Game Porting Toolkit.app";

const WINE_EXECUTABLE_PATH: &str = "Contents/Resources/wine/bin/wine64";

const CUSTOM_DIR_KEY: &str = "dir";
const RETINA_MODE_KEY: &str = "retina_mode";

macro_rules! prefix_not_found {
    ($prefix:ident) => {
        format!("Prefix `{}` not found", &$prefix)
    };
}

macro_rules! prefix_properties {
    ($properties:ident, $prefix:ident, $prefix_properties:ident) => {
        let $properties = Properties::load()?;
        let $prefix = select_prefix($prefix, &$properties)?;
        let $prefix_properties = $properties.prefixes.get(&$prefix).with_context(|| prefix_not_found!($prefix))?;
    };
}

macro_rules! mut_prefix_properties {
    ($properties:ident, $prefix:ident, $prefix_properties:ident) => {
        let mut $properties = Properties::load()?;
        let $prefix = select_prefix($prefix, &$properties)?;
        #[allow(unused_mut)]
        let mut $prefix_properties = $properties.prefixes.get_mut(&$prefix).with_context(|| prefix_not_found!($prefix))?;
    };
}

macro_rules! add_prefix_prelude {
    ($properties:ident, $prefix:ident, $prefix_properties:ident) => {
        let mut $properties = Properties::load()?;

        if $properties.prefixes.contains_key(&$prefix) {
            return Err(anyhow!("Prefix `{}` already exists", $prefix))
        }

        let mut $prefix_properties = PrefixProperties::default();
    };
}

macro_rules! std_prefix_path {
    ($prefix:expr) => {
        (settings::app_support_dir()?).join(settings::PREFIXES_DIR_NAME).join($prefix)
    };
}

macro_rules! std_prefix_path_string {
    ($prefix:expr) => {
        std_prefix_path!($prefix).into_os_string().into_string().map_err(|e| anyhow!("Unable to parse prefix path `{:?}`", e))?
    }
}

macro_rules! prefix_path {
    ($prefix_path:ident, $prefix:expr, $prefix_properties:expr) => {
        let $prefix_path = match &$prefix_properties.custom_dir {
            Some(custom_dir) => {
                custom_dir
            },
            None => {
                &std_prefix_path_string!($prefix)
            },
        };
    };
}

macro_rules! string_to_bool {
    ($value:ident) => {
        matches!($value.to_lowercase().as_str(), "true" | "yes" | "y" | "1")
    };
}

macro_rules! print_properties {
    ($($property:expr),*) => {
        $(
            println!("{}={}", $property.0, $property.1);
        )*
    }
}

macro_rules! wine_cmd {
    ($prefix_path:expr) => {
        Command::new((settings::app_support_dir()?).join(GPTK_APP_FILE_NAME).join(WINE_EXECUTABLE_PATH).into_os_string().as_os_str())
            .env("WINEPREFIX", $prefix_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
    };
}

macro_rules! spawn_wine_cmd {
    ($command:expr) => {
        $command.spawn().context("Unable to spawn Wine process, is the Game Porting Toolkit installed?")?
    };
}

fn select_prefix(prefix: Option<String>, properties: &Properties) -> Result<String> {
    if let Some(prefix) = prefix.or(properties.default_prefix.clone()) {
        Ok(prefix)
    } else {
        Err(anyhow!("No prefix specified and no default prefix set"))
    }
}

pub fn add_prefix(prefix: String, dir: String) -> Result<()> {
    add_prefix_prelude!(properties, prefix, prefix_properties);

    if !PathBuf::from(&dir).exists() {
        return Err(anyhow!("Directory `{dir}` not found"))
    }

    prefix_properties.custom_dir = Some(dir);

    println!("Prefix `{prefix}` added");

    properties.prefixes.insert(prefix, prefix_properties);

    properties.save()
}

pub fn create_prefix(prefix: String, dir: Option<String>) -> Result<()> {
    add_prefix_prelude!(properties, prefix, prefix_properties);

    let prefix_path = match dir {
        Some(dir) => {
            prefix_properties.custom_dir = Some(dir.clone());
            dir
        },
        None => {
            std_prefix_path_string!(&prefix)
        },
    };

    let mut process = spawn_wine_cmd!(wine_cmd!(&prefix_path)
        .arg("winecfg")
    );

    let status = process.wait()?;

    if status.success() {
        println!("Prefix `{prefix}` created");
        properties.prefixes.insert(prefix, prefix_properties);
        properties.save()
    } else {
        Err(anyhow!("Unable to create prefix: {status}"))
    }
}

pub fn default_prefix(prefix: Option<String>) -> Result<()> {
    let mut properties = Properties::load()?;
    match prefix {
        Some(prefix) => {
            if prefix.is_empty() {
                properties.default_prefix = None;
                println!("Default prefix unset");
                properties.save()
            } else if properties.prefixes.contains_key(&prefix) {
                properties.default_prefix = Some(prefix.clone());
                println!("Prefix `{prefix}` set as default");
                properties.save()
            } else {
                Err(anyhow!(prefix_not_found!(prefix)))
            }
        },
        None => {
            match properties.default_prefix {
                Some(default_prefix) => {
                    println!("Default prefix: `{default_prefix}`");
                },
                None => {
                    println!("No default prefix set");
                }
            }
            Ok(())
        },
    }
}

pub fn list_prefixes() -> Result<()> {
    let properties = Properties::load()?;
    for prefix in properties.prefixes.keys() {
        println!("{prefix}{}", if properties.default_prefix.as_ref() == Some(prefix) { " (default)" } else { "" });
    }
    Ok(())
}

pub fn remove_prefix(prefix: Option<String>) -> Result<()> {
    mut_prefix_properties!(properties, prefix, prefix_properties);

    let prefix_path = match &prefix_properties.custom_dir {
        Some(custom_dir) => {
            PathBuf::from(custom_dir)
        },
        None => {
            std_prefix_path!(&prefix)
        },
    };

    std::fs::remove_dir_all(&prefix_path).with_context(|| format!("Unable to remove prefix directory `{}`", prefix_path.display()))?;
    if properties.default_prefix.as_ref() == Some(&prefix) {
        properties.default_prefix = None;
    }
    properties.prefixes.remove(&prefix);

    println!("Prefix `{prefix}` removed");

    properties.save()
}

pub fn prefix_config(prefix: Option<String>, settings: Vec<(String, String)>) -> Result<()> {
    if settings.is_empty() {
        prefix_properties!(properties, prefix, prefix_properties);

        println!("Prefix `{prefix}` properties:");
        print_properties!(
            (CUSTOM_DIR_KEY, prefix_properties.custom_dir.as_deref().unwrap_or(format!(" # {} (default)", std_prefix_path!(&prefix).display()).as_str())),
            (RETINA_MODE_KEY, prefix_properties.retina_mode)
        );

        Ok(())
    } else {
        mut_prefix_properties!(properties, prefix, prefix_properties);

        let mut set_retina_mode = false;

        for (key, value) in settings {
            match key.as_str() {
                CUSTOM_DIR_KEY => {
                    prefix_properties.custom_dir = (!value.is_empty()).then_some(value);
                    print_properties!((CUSTOM_DIR_KEY, prefix_properties.custom_dir.as_deref().unwrap_or("")));
                },
                RETINA_MODE_KEY => {
                    let new_value = string_to_bool!(value);
                    if prefix_properties.retina_mode == new_value {
                        print_properties!((RETINA_MODE_KEY, prefix_properties.retina_mode));
                    } else {
                        prefix_properties.retina_mode = new_value;
                        set_retina_mode = true;
                    }
                },
                _ => {
                    return Err(anyhow!("Unsupported property `{key}`"));
                },
            }
        }

        if set_retina_mode {
            prefix_path!(prefix_path, &prefix, prefix_properties);

            let mut process = wine_cmd!(prefix_path)
                .arg("reg")
                .arg("add")
                .arg("HKCU\\Software\\Wine\\Mac Driver")
                .arg("/v")
                .arg("RetinaMode")
                .arg("/t")
                .arg("REG_SZ")
                .arg("/d")
                .arg(if prefix_properties.retina_mode { "Y" } else { "N" })
                .arg("/f")
                .spawn()?;

            let status = process.wait()?;

            if !status.success() {
                println!("Unable to set Retina mode: {status}");
                prefix_properties.retina_mode = !prefix_properties.retina_mode;
            }

            print_properties!((RETINA_MODE_KEY, prefix_properties.retina_mode));
        }

        properties.save()
    }
}

pub fn run(command: String, prefix: Option<String>, args: Vec<String>) -> Result<()> {
    prefix_properties!(properties, prefix, prefix_properties);

    prefix_path!(prefix_path, prefix, prefix_properties);

    let mut process = spawn_wine_cmd!(wine_cmd!(prefix_path)
        .arg(command)
        .args(args)
    );

    let status = process.wait()?;

    if status.success() {
        Ok(())
    } else {
        Err(anyhow!("Unable to run command: {status}"))
    }
}

pub fn update(dry_run: bool, force: bool) -> Result<()> {
    let mut properties = Properties::load()?;

    let (client, artifact) = downloader::get_latest()?;

    if artifact.published_at > properties.runtime_version || force {
        if dry_run {
            println!("Update available: `{}`", artifact.name);
            Ok(())
        } else {
            let archive_file = downloader::download(&client, &artifact.download_url)?;

            downloader::extract(&archive_file, &settings::app_support_dir()?)?;

            println!("\rUpdated runtime to `{}`", artifact.name);

            properties.runtime_version = artifact.published_at;

            properties.save()
        }
    } else {
        println!("Already up to date");
        Ok(())
    }
}
