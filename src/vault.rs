use std::{fs, io::Write, path::Path};

use argon2::{Algorithm, Argon2, Params, Version};
use atomicwrites::{AllowOverwrite, AtomicFile, DisallowOverwrite};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::model::Vault;

const FILE_MAGIC: &str = "SAP-VAULT";
const FORMAT_VERSION: u32 = 1;
const KEY_LENGTH: usize = 32;
const SALT_LENGTH: usize = 16;
const NONCE_LENGTH: usize = 24;
const AAD: &[u8] = b"SAP Vault file format v1";
const ARGON_MEMORY_KIB: u32 = 64 * 1024;
const ARGON_ITERATIONS: u32 = 3;
const ARGON_LANES: u32 = 1;

#[derive(Serialize, Deserialize)]
struct VaultEnvelope {
    magic: String,
    version: u32,
    salt: [u8; SALT_LENGTH],
    nonce: [u8; NONCE_LENGTH],
    ciphertext: Vec<u8>,
}

pub struct VaultSession {
    pub vault: Vault,
    key: Zeroizing<[u8; KEY_LENGTH]>,
    salt: [u8; SALT_LENGTH],
}

impl VaultSession {
    pub fn create(password: &str) -> Result<Self, String> {
        let mut salt = [0u8; SALT_LENGTH];
        getrandom::fill(&mut salt).map_err(|error| format!("Falha no gerador aleatório: {error}"))?;
        let key = derive_key(password, &salt)?;

        Ok(Self {
            vault: Vault::default(),
            key,
            salt,
        })
    }

    pub fn from_bytes(bytes: &[u8], password: &str) -> Result<Self, String> {
        let envelope: VaultEnvelope = serde_json::from_slice(bytes)
            .map_err(|_| "Arquivo do cofre inválido ou incompatível.".to_owned())?;
        if envelope.magic != FILE_MAGIC || envelope.version != FORMAT_VERSION {
            return Err("Formato do cofre não reconhecido.".to_owned());
        }

        let key = derive_key(password, &envelope.salt)?;
        let cipher = XChaCha20Poly1305::new_from_slice(&key[..])
            .map_err(|_| "Não foi possível inicializar a cifra do cofre.".to_owned())?;
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(
                    XNonce::from_slice(&envelope.nonce),
                    Payload {
                        msg: &envelope.ciphertext,
                        aad: AAD,
                    },
                )
                .map_err(|_| "Senha mestra incorreta ou arquivo do cofre alterado.".to_owned())?,
        );
        let vault = serde_json::from_slice(&plaintext)
            .map_err(|_| "Conteúdo do cofre inválido.".to_owned())?;

        Ok(Self {
            vault,
            key,
            salt: envelope.salt,
        })
    }

    pub fn load(path: &Path, password: &str) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("Não foi possível ler o cofre: {error}"))?;
        Self::from_bytes(&bytes, password)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&self.vault)
                .map_err(|error| format!("Não foi possível serializar o cofre: {error}"))?,
        );
        let mut nonce = [0u8; NONCE_LENGTH];
        getrandom::fill(&mut nonce).map_err(|error| format!("Falha no gerador aleatório: {error}"))?;

        let cipher = XChaCha20Poly1305::new_from_slice(&self.key[..])
            .map_err(|_| "Não foi possível inicializar a cifra do cofre.".to_owned())?;
        let ciphertext = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_slice(),
                    aad: AAD,
                },
            )
            .map_err(|_| "Não foi possível cifrar o cofre.".to_owned())?;

        serde_json::to_vec(&VaultEnvelope {
            magic: FILE_MAGIC.to_owned(),
            version: FORMAT_VERSION,
            salt: self.salt,
            nonce,
            ciphertext,
        })
        .map_err(|error| format!("Não foi possível preparar o arquivo do cofre: {error}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes()?;
        let parent = path
            .parent()
            .ok_or_else(|| "Pasta do cofre inválida.".to_owned())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Não foi possível preparar a pasta do cofre: {error}"))?;

        AtomicFile::new(path, AllowOverwrite)
            .write(|file| file.write_all(&bytes))
            .map_err(|error| format!("Não foi possível salvar o cofre: {error}"))
    }

    pub fn save_new(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes()?;
        let parent = path
            .parent()
            .ok_or_else(|| "Pasta do cofre inválida.".to_owned())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Não foi possível preparar a pasta do cofre: {error}"))?;

        AtomicFile::new(path, DisallowOverwrite)
            .write(|file| file.write_all(&bytes))
            .map_err(|error| format!("Não foi possível criar o cofre sem substituir um arquivo existente: {error}"))
    }
}

fn derive_key(password: &str, salt: &[u8; SALT_LENGTH]) -> Result<Zeroizing<[u8; KEY_LENGTH]>, String> {
    let params = Params::new(
        ARGON_MEMORY_KIB,
        ARGON_ITERATIONS,
        ARGON_LANES,
        Some(KEY_LENGTH),
    )
    .map_err(|error| format!("Parâmetros da chave inválidos: {error}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LENGTH]);
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut key[..])
        .map_err(|error| format!("Não foi possível derivar a chave do cofre: {error}"))?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use crate::model::Environment;

    use super::VaultSession;

fn sample_session() -> VaultSession {
        let mut session = VaultSession::create("uma senha mestra forte").expect("session created");
        let system_id = session.vault.add_system("ECC".to_owned());
        let environment_id = session
            .vault
            .add_environment(&system_id, "DEV".to_owned())
            .expect("system exists");
        session.vault.systems[0].environments[0] = Environment {
            id: environment_id,
            name: "DEV".to_owned(),
            sid: "DEV".to_owned(),
            login: "user".to_owned(),
            password: "senha-de-teste-secreta".to_owned(),
            language: "PT".to_owned(),
            client: "100".to_owned(),
            transaction: String::new(),
            sysname: String::new(),
        };
        session
    }

    #[test]
    fn encrypted_file_round_trips_without_exposing_password() {
        let session = sample_session();
        let bytes = session.to_bytes().expect("encrypted bytes");
        let file_text = String::from_utf8_lossy(&bytes);
        assert!(!file_text.contains("senha-de-teste-secreta"));
        assert!(!file_text.contains("user"));

        let reopened = VaultSession::from_bytes(&bytes, "uma senha mestra forte")
            .expect("vault decrypts");
        assert_eq!(reopened.vault.systems[0].environments[0].password, "senha-de-teste-secreta");
        assert_eq!(reopened.vault.systems[0].environments[0].sid, "DEV");
    }

    #[test]
    fn wrong_master_password_does_not_open_vault() {
        let session = sample_session();
        let bytes = session.to_bytes().expect("encrypted bytes");

        let result = VaultSession::from_bytes(&bytes, "senha incorreta");

        assert!(result.is_err());
    }

    #[test]
    fn altered_ciphertext_does_not_open_vault() {
        let session = sample_session();
        let mut bytes = session.to_bytes().expect("encrypted bytes");
        let mut envelope: serde_json::Value = serde_json::from_slice(&bytes).expect("json envelope");
        let ciphertext = envelope["ciphertext"].as_array_mut().expect("ciphertext bytes");
        let changed_first_byte = (ciphertext[0].as_u64().unwrap_or_default() as u8) ^ 1;
        ciphertext[0] = serde_json::json!(changed_first_byte);
        bytes = serde_json::to_vec(&envelope).expect("serialized envelope");

        assert!(VaultSession::from_bytes(&bytes, "uma senha mestra forte").is_err());
    }
}
