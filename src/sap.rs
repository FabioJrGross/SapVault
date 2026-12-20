use std::path::Path;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::model::Environment;

pub fn find_saplogon_on_c() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Program Files (x86)\SAP\FrontEnd\SapGui\saplogon.exe",
            r"C:\Program Files\SAP\FrontEnd\SapGui\saplogon.exe",
            r"C:\Program Files (x86)\SAP\FrontEnd\SapGui\saplgpad.exe",
            r"C:\Program Files\SAP\FrontEnd\SapGui\saplgpad.exe",
        ];
        if let Some(path) = candidates
            .iter()
            .map(std::path::PathBuf::from)
            .find(|path| path.is_file())
        {
            return Some(path);
        }

        let mut fallback_lgpad = None;
        for entry in walkdir::WalkDir::new(r"C:\")
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if name.eq_ignore_ascii_case("saplogon.exe") {
                return Some(entry.into_path());
            }
            if fallback_lgpad.is_none() && name.eq_ignore_ascii_case("saplgpad.exe") {
                fallback_lgpad = Some(entry.into_path());
            }
        }
        return fallback_lgpad;
    }

    #[cfg(not(windows))]
    {
        None
    }
}

pub fn shortcut_argument(environment: &Environment) -> Result<String, String> {
    let values = [
        ("SID", environment.sid.as_str()),
        ("Mandante", environment.client.as_str()),
        ("Idioma", environment.language.as_str()),
        ("Login", environment.login.as_str()),
        ("Senha", environment.password.as_str()),
    ];
    for (label, value) in values {
        if value.trim().is_empty() {
            return Err(format!("Preencha o campo {label} antes de entrar."));
        }
        if value.contains('"') || value.chars().any(char::is_control) {
            return Err(format!(
                "O campo {label} não pode conter aspas duplas ou caracteres de controle."
            ));
        }
    }

    let command_part = if environment.transaction.trim().is_empty() {
        String::new()
    } else {
        let tx = environment.transaction.trim();
        if tx.contains('"') || tx.chars().any(char::is_control) {
            return Err(
                "O campo Transação não pode conter aspas duplas ou caracteres de controle."
                    .to_owned(),
            );
        }
        format!(" -command=\"{tx}\"")
    };

    Ok(format!(
        "/SHORTCUT=\"-sid=\"{}\" -clt=\"{}\" -language=\"{}\" -user=\"{}\" -pw=\"{}\"{command_part}",
        environment.sid,
        environment.client,
        environment.language,
        environment.login,
        environment.password
    ))
}

fn is_saplogon_executable(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name.eq_ignore_ascii_case("saplogon.exe") || name.eq_ignore_ascii_case("saplgpad.exe")
    })
}

pub fn launch(saplogon_path: &Path, environment: &Environment) -> Result<(), String> {
    if !saplogon_path.is_file() || !is_saplogon_executable(saplogon_path) {
        return Err(
            "O caminho configurado não aponta para um arquivo saplogon.exe ou saplgpad.exe existente."
                .to_owned(),
        );
    }

    let sysname = environment.sysname.trim();
    if !sysname.is_empty() {
        return launch_via_sapshcut(saplogon_path, environment, sysname);
    }

    let shortcut = shortcut_argument(environment)?;

    #[cfg(windows)]
    {
        let raw_args = format!("{shortcut} -maxgui");
        std::process::Command::new(saplogon_path)
            .raw_arg(raw_args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Não foi possível iniciar o SAP GUI: {error}"))
    }

    #[cfg(not(windows))]
    {
        let _ = shortcut;
        Err("A abertura do SAP GUI está disponível somente no Windows.".to_owned())
    }
}

fn launch_via_sapshcut(
    saplogon_path: &Path,
    environment: &Environment,
    sysname: &str,
) -> Result<(), String> {
    let sapshcut_path = saplogon_path
        .parent()
        .map(|dir| dir.join("sapshcut.exe"))
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            "O arquivo sapshcut.exe não foi encontrado na mesma pasta do SAP Logon.".to_owned()
        })?;

    if sysname.contains('"') || sysname.chars().any(char::is_control) {
        return Err(
            "O campo Descrição SAP não pode conter aspas duplas ou caracteres de controle."
                .to_owned(),
        );
    }

    let tx = environment.transaction.trim();
    let command_part = if tx.is_empty() {
        String::new()
    } else {
        if tx.contains('"') || tx.chars().any(char::is_control) {
            return Err(
                "O campo Transação não pode conter aspas duplas ou caracteres de controle."
                    .to_owned(),
            );
        }
        format!(" -command={tx}")
    };

    let raw_args = format!(
        "-system={} -sysname=\"{}\" -client={} -language={} -user={} -pw=\"{}\"{} -maxgui",
        environment.sid.trim(),
        sysname,
        environment.client.trim(),
        environment.language.trim(),
        environment.login.trim(),
        environment.password,
        command_part
    );

    #[cfg(windows)]
    {
        std::process::Command::new(&sapshcut_path)
            .raw_arg(raw_args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Não foi possível iniciar o sapshcut.exe: {error}"))
    }

    #[cfg(not(windows))]
    {
        let _ = raw_args;
        Err("A abertura do SAP GUI está disponível somente no Windows.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use crate::model::Environment;

    use super::shortcut_argument;

    fn sample_environment() -> Environment {
        Environment {
            id: "env-id".to_owned(),
            name: "DEV".to_owned(),
            sid: "DEV".to_owned(),
            login: "user".to_owned(),
            password: "SamplePassword".to_owned(),
            language: "PT".to_owned(),
            client: "100".to_owned(),
            transaction: String::new(),
            sysname: String::new(),
        }
    }

    #[test]
    fn builds_the_sap_shortcut_argument_from_the_active_environment() {
        let argument = shortcut_argument(&sample_environment()).expect("complete environment");

        assert_eq!(
            argument,
            "/SHORTCUT=\"-sid=\"DEV\" -clt=\"100\" -language=\"PT\" -user=\"user\" -pw=\"SamplePassword\""
        );
    }

    #[test]
    fn rejects_missing_values_and_shortcut_delimiters() {
        let mut environment = sample_environment();
        environment.client.clear();
        assert!(shortcut_argument(&environment).is_err());

        environment.client = "100\" -evil=1".to_owned();
        assert!(shortcut_argument(&environment).is_err());
    }
}