use std::{fs, io::Write, path::PathBuf};

use atomicwrites::{AllowOverwrite, AtomicFile};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub saplogon_path: Option<PathBuf>,
    #[serde(default)]
    pub ui_lang: Option<String>,
}

pub fn app_data_dir() -> Result<PathBuf, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "O Windows não informou a pasta LocalAppData.".to_owned())?;
    Ok(PathBuf::from(local_app_data).join("SAP Vault"))
}

pub fn load(path: &std::path::Path) -> Result<AppSettings, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "Configurações inválidas; será necessário selecionar o SAP Logon novamente.".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(error) => Err(format!("Não foi possível ler as configurações: {error}")),
    }
}

pub fn save(path: &std::path::Path, settings: &AppSettings) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|error| format!("Não foi possível preparar as configurações: {error}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Não foi possível preparar a pasta de configurações: {error}"))?;
    }
    AtomicFile::new(path, AllowOverwrite)
        .write(|file| file.write_all(&bytes))
        .map_err(|error| format!("Não foi possível salvar as configurações: {error}"))
}