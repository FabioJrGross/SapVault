use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroize;

#[derive(Debug, Default, Serialize, Deserialize, Zeroize)]
pub struct Vault {
    pub systems: Vec<SapSystem>,
}

impl Vault {
    pub fn add_system(&mut self, name: String) -> String {
        let id = Uuid::new_v4().to_string();
        self.systems.push(SapSystem {
            id: id.clone(),
            name,
            environments: Vec::new(),
        });
        id
    }

    pub fn add_environment(&mut self, system_id: &str, name: String) -> Option<String> {
        let suggested_login = self
            .systems
            .iter()
            .flat_map(|system| system.environments.iter())
            .find(|environment| !environment.login.trim().is_empty())
            .map(|environment| environment.login.clone())
            .unwrap_or_default();

        let system = self.systems.iter_mut().find(|system| system.id == system_id)?;
        let id = Uuid::new_v4().to_string();
        system.environments.push(Environment {
            id: id.clone(),
            name,
            sid: String::new(),
            login: suggested_login,
            password: String::new(),
            language: "PT".to_owned(),
            client: String::new(),
			transaction: String::new(),
			sysname: String::new(),
        });
        Some(id)
    }

	pub fn to_template(&self) -> Self {
        Self {
            systems: self
                .systems
                .iter()
                .map(|sys| SapSystem {
                    id: Uuid::new_v4().to_string(),
                    name: sys.name.clone(),
                    environments: sys
                        .environments
                        .iter()
                        .map(|env| Environment {
                            id: Uuid::new_v4().to_string(),
                            name: env.name.clone(),
                            sid: env.sid.clone(),
                            login: String::new(),    // sempre em branco no template
                            password: String::new(), // sempre em branco no template
                            language: env.language.clone(),
                            client: env.client.clone(),
                            transaction: env.transaction.clone(),
							sysname: env.sysname.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }	
	}
}

impl Drop for Vault {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[derive(Debug, Default, Serialize, Deserialize, Zeroize)]
pub struct SapSystem {
    pub id: String,
    pub name: String,
    pub environments: Vec<Environment>,
}

impl Drop for SapSystem {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[derive(Debug, Serialize, Deserialize, Zeroize)]
pub struct Environment {
	pub id: String,
    pub name: String,
    pub sid: String,
    pub login: String,
    pub password: String,
    pub language: String,
    pub client: String,
    #[serde(default)]
    pub transaction: String,
	#[serde(default)]
    pub sysname: String,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            sid: String::new(),
            login: String::new(),
            password: String::new(),
            language: "PT".to_owned(),
            client: String::new(),
			transaction: String::new(),
			sysname: String::new(),
        }
    }
}

impl Drop for Environment {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::Vault;

    #[test]
    fn new_environment_uses_a_known_login_and_portuguese_language() {
        let mut vault = Vault::default();
        let first_system = vault.add_system("ECC".to_owned());
        let first_environment = vault
            .add_environment(&first_system, "DEV".to_owned())
            .expect("system exists");
        let first = vault.systems[0]
            .environments
            .iter_mut()
            .find(|environment| environment.id == first_environment)
            .expect("environment exists");
        first.login = "user".to_owned();

        let second_system = vault.add_system("Fiori".to_owned());
        let second_environment = vault
            .add_environment(&second_system, "QAS".to_owned())
            .expect("system exists");
        let second = vault.systems[1]
            .environments
            .iter()
            .find(|environment| environment.id == second_environment)
            .expect("environment exists");

        assert_eq!(second.login, "user");
        assert_eq!(second.language, "PT");
        assert!(second.password.is_empty());
        assert!(second.sid.is_empty());
        assert!(second.client.is_empty());
    }
}
