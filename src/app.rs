use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

use eframe::egui::{
    self, Color32, Context, FontId, RichText, SidePanel, Stroke, TextEdit, TopBottomPanel,
};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    i18n::{Strings, UiLang},
    sap,
    settings::{self, AppSettings},
    vault::VaultSession,
};

const BACKGROUND: Color32 = Color32::from_rgb(13, 19, 32);
const SIDEBAR: Color32 = Color32::from_rgb(17, 25, 42);
const CARD: Color32 = Color32::from_rgb(24, 34, 54);
const INPUT_BG: Color32 = Color32::from_rgb(12, 18, 30);
const BORDER: Color32 = Color32::from_rgb(44, 58, 84);
const ACCENT: Color32 = Color32::from_rgb(46, 204, 154);
const ACCENT_DARK: Color32 = Color32::from_rgb(10, 38, 30);
const TEXT: Color32 = Color32::from_rgb(236, 241, 248);
const MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const ERROR: Color32 = Color32::from_rgb(255, 128, 128);

const MIN_MASTER_PASSWORD_LEN: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SapPathState {
    Ready,
    Scanning,
    Missing,
}

#[derive(Clone, Copy)]
enum StatusKind {
    Info,
    Error,
}

#[derive(Clone)]
struct StatusMessage {
    text: String,
    kind: StatusKind,
}

#[derive(Clone)]
struct NewEnvironmentDraft {
    name: String,
    sid: String,
    login: String,
    password: String,
    language: String,
    client: String,
    transaction: String,
    sysname: String,
}

impl Default for NewEnvironmentDraft {
    fn default() -> Self {
        Self {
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

pub struct SapVaultApp {
    vault_path: Option<PathBuf>,
    vault_exists: bool,
    settings_path: Option<PathBuf>,
    settings: AppSettings,
    ui_lang: UiLang,
    session: Option<VaultSession>,
    master_password: Zeroizing<String>,
    confirm_password: Zeroizing<String>,
    selected_system: Option<String>,
    selected_environment: Option<String>,
    reveal_password: bool,
    show_all_fields: bool,
    add_system_open: bool,
    add_system_name: String,
    add_environment_open: bool,
    new_env: NewEnvironmentDraft,
    unsaved_changes: bool,
    sap_path_state: SapPathState,
    sap_search: Option<Receiver<Option<PathBuf>>>,
    status: Option<StatusMessage>,
    confirm_delete_system: Option<String>,
    confirm_delete_env: Option<(String, String)>,
    rename_system: Option<(String, String)>,
    rename_env: Option<(String, String, String)>,
}

impl SapVaultApp {
    pub fn new(creation_context: &eframe::CreationContext<'_>) -> Self {
        set_theme(&creation_context.egui_ctx);

        let mut status = None;
        let (vault_path, settings_path, mut settings) = match settings::app_data_dir() {
            Ok(data_dir) => {
                let settings_path = data_dir.join("settings.json");
                let settings = match settings::load(&settings_path) {
                    Ok(settings) => settings,
                    Err(error) => {
                        status = Some(StatusMessage {
                            text: error,
                            kind: StatusKind::Error,
                        });
                        AppSettings::default()
                    }
                };
                (
                    Some(data_dir.join("vault.svlt")),
                    Some(settings_path),
                    settings,
                )
            }
            Err(error) => {
                status = Some(StatusMessage {
                    text: error,
                    kind: StatusKind::Error,
                });
                (None, None, AppSettings::default())
            }
        };

        let ui_lang = UiLang::from_code(settings.ui_lang.as_deref());

        let vault_exists = match vault_path.as_ref().map(|path| path.try_exists()) {
            Some(Ok(exists)) => exists,
            Some(Err(error)) => {
                status = Some(StatusMessage {
                    text: format!("Não foi possível verificar o cofre: {error}"),
                    kind: StatusKind::Error,
                });
                true
            }
            None => false,
        };

        let configured_path_is_valid = settings
            .saplogon_path
            .as_ref()
            .is_some_and(|path| is_saplogon_path(path) && path.is_file());
        if !configured_path_is_valid {
            settings.saplogon_path = None;
        }

        let (sap_path_state, sap_search) = if configured_path_is_valid {
            (SapPathState::Ready, None)
        } else {
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = sender.send(sap::find_saplogon_on_c());
            });
            (SapPathState::Scanning, Some(receiver))
        };

        Self {
            vault_path,
            vault_exists,
            settings_path,
            settings,
            ui_lang,
            session: None,
            master_password: Zeroizing::new(String::new()),
            confirm_password: Zeroizing::new(String::new()),
            selected_system: None,
            selected_environment: None,
            reveal_password: false,
            show_all_fields: false,
            add_system_open: false,
            add_system_name: String::new(),
            add_environment_open: false,
            new_env: NewEnvironmentDraft::default(),
            unsaved_changes: false,
            sap_path_state,
            sap_search,
            status,
            confirm_delete_system: None,
            confirm_delete_env: None,
            rename_system: None,
            rename_env: None,
        }
    }

    fn set_ui_lang(&mut self, lang: UiLang) {
        if self.ui_lang != lang {
            self.ui_lang = lang;
            self.settings.ui_lang = Some(lang.code().to_owned());
            if let Some(path) = self.settings_path.as_ref() {
                let _ = settings::save(path, &self.settings);
            }
        }
    }

    fn poll_sap_search(&mut self, ctx: &Context) {
        let result = self.sap_search.as_ref().map(Receiver::try_recv);
        match result {
            Some(Ok(found)) => {
                self.sap_search = None;
                if self.settings.saplogon_path.is_none() {
                    if let Some(path) = found.filter(|path| is_saplogon_path(path) && path.is_file()) {
                        self.register_saplogon_path(path);
                    } else {
                        self.sap_path_state = SapPathState::Missing;
                        self.status = Some(StatusMessage {
                            text: self.ui_lang.tr().saplogon_missing.to_owned(),
                            kind: StatusKind::Info,
                        });
                        self.choose_saplogon();
                    }
                }
            }
            Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(Duration::from_millis(180)),
            Some(Err(TryRecvError::Disconnected)) => {
                self.sap_search = None;
                if self.settings.saplogon_path.is_none() {
                    self.sap_path_state = SapPathState::Missing;
                    self.status = Some(StatusMessage {
                        text: self.ui_lang.tr().saplogon_missing.to_owned(),
                        kind: StatusKind::Error,
                    });
                    self.choose_saplogon();
                }
            }
            None => {}
        }
    }

    fn register_saplogon_path(&mut self, path: PathBuf) {
        if !is_saplogon_path(&path) || !path.is_file() {
            self.sap_path_state = SapPathState::Missing;
            self.status = Some(error_status("saplogon.exe / saplgpad.exe"));
            return;
        }

        self.settings.saplogon_path = Some(path);
        self.sap_path_state = SapPathState::Ready;
        self.status = match self.settings_path.as_ref() {
            Some(settings_path) => match settings::save(settings_path, &self.settings) {
                Ok(()) => Some(StatusMessage {
                    text: self.ui_lang.tr().saplogon_configured.to_owned(),
                    kind: StatusKind::Info,
                }),
                Err(error) => Some(error_status(error)),
            },
            None => Some(StatusMessage {
                text: self.ui_lang.tr().saplogon_configured.to_owned(),
                kind: StatusKind::Info,
            }),
        };
    }

    fn choose_saplogon(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("saplogon.exe / saplgpad.exe")
            .add_filter("SAP Logon (saplogon.exe / saplgpad.exe)", &["exe"])
            .pick_file()
        {
            self.register_saplogon_path(path);
        }
    }

    fn export_backup(&mut self) {
        let Some(source) = self.vault_path.as_ref() else {
            self.status = Some(error_status("Vault path unavailable."));
            return;
        };
        if !source.is_file() {
            self.status = Some(error_status("Vault file not found."));
            return;
        }
        if let Some(dest) = rfd::FileDialog::new()
            .set_title("SAP Vault Backup")
            .set_file_name("sap-vault-backup.svlt")
            .add_filter("SAP Vault Backup (*.svlt)", &["svlt"])
            .save_file()
        {
            match std::fs::copy(source, &dest) {
                Ok(_) => {
                    self.status = Some(StatusMessage {
                        text: format!("{} ({})", self.ui_lang.tr().backup_exported, dest.display()),
                        kind: StatusKind::Info,
                    });
                }
                Err(error) => {
                    self.status = Some(error_status(format!("{error}")));
                }
            }
        }
    }

    fn import_backup(&mut self) {
        let Some(dest) = self.vault_path.as_ref() else {
            self.status = Some(error_status("Vault path unavailable."));
            return;
        };
        let Some(source) = rfd::FileDialog::new()
            .set_title("SAP Vault Backup")
            .add_filter("SAP Vault Backup (*.svlt)", &["svlt"])
            .pick_file()
        else {
            return;
        };

        let bytes = match std::fs::read(&source) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.status = Some(error_status(format!("{error}")));
                return;
            }
        };

        let is_valid = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("magic")?.as_str().map(|m| m == "SAP-VAULT"))
            .unwrap_or(false);
        if !is_valid {
            self.status = Some(error_status(self.ui_lang.tr().backup_invalid));
            return;
        }

        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match atomicwrites::AtomicFile::new(dest, atomicwrites::AllowOverwrite).write(|file| {
            use std::io::Write;
            file.write_all(&bytes)
        }) {
            Ok(()) => {
                self.vault_exists = true;
                self.session.take();
                self.selected_system = None;
                self.selected_environment = None;
                self.show_all_fields = false;
                self.unsaved_changes = false;
                self.master_password.zeroize();
                self.confirm_password.zeroize();
                self.status = Some(StatusMessage {
                    text: self.ui_lang.tr().backup_imported.to_owned(),
                    kind: StatusKind::Info,
                });
            }
            Err(error) => {
                self.status = Some(error_status(format!("{error}")));
            }
        }
    }

    fn export_template(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let template = session.vault.to_template();
        let json = match serde_json::to_vec_pretty(&template) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.status = Some(error_status(format!("{error}")));
                return;
            }
        };

        if let Some(dest) = rfd::FileDialog::new()
            .set_title("SAP Vault Template")
            .set_file_name("sap-vault-template.json")
            .add_filter("Template JSON (*.json)", &["json"])
            .save_file()
        {
            match std::fs::write(&dest, json) {
                Ok(()) => {
                    self.status = Some(StatusMessage {
                        text: format!(
                            "{} ({})",
                            self.ui_lang.tr().template_exported,
                            dest.display()
                        ),
                        kind: StatusKind::Info,
                    });
                }
                Err(error) => {
                    self.status = Some(error_status(format!("{error}")));
                }
            }
        }
    }

    fn import_template(&mut self) {
        let is_empty = self
            .session
            .as_ref()
            .is_some_and(|s| s.vault.systems.is_empty());
        if !is_empty {
            return;
        }

        let Some(source) = rfd::FileDialog::new()
            .set_title("SAP Vault Template")
            .add_filter("Template JSON (*.json)", &["json"])
            .pick_file()
        else {
            return;
        };

        let bytes = match std::fs::read(&source) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.status = Some(error_status(format!("{error}")));
                return;
            }
        };

        let mut imported: crate::model::Vault = match serde_json::from_slice(&bytes) {
            Ok(vault) => vault,
            Err(_) => {
                self.status = Some(error_status(self.ui_lang.tr().template_invalid));
                return;
            }
        };

        for sys in &mut imported.systems {
            for env in &mut sys.environments {
                env.login.clear();
                env.password.clear();
            }
        }

        if let Some(session) = self.session.as_mut() {
            session.vault = imported;
            self.selected_system = session.vault.systems.first().map(|s| s.id.clone());
            self.selected_environment = session
                .vault
                .systems
                .first()
                .and_then(|s| s.environments.first().map(|e| e.id.clone()));
            self.show_all_fields = true;
            self.unsaved_changes = true;
            if let Some(path) = self.vault_path.as_ref() {
                if session.save(path).is_ok() {
                    self.unsaved_changes = false;
                }
            }
            self.status = Some(StatusMessage {
                text: self.ui_lang.tr().template_imported.to_owned(),
                kind: StatusKind::Info,
            });
        }
    }

    fn draw_sap_banner(&mut self, ctx: &Context) {
        if self.sap_path_state == SapPathState::Ready {
            return;
        }
        let t = self.ui_lang.tr();
        let mut choose = false;
        TopBottomPanel::top("sap-logon-location")
            .frame(egui::Frame::new().fill(SIDEBAR).inner_margin(egui::Margin::symmetric(16, 10)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.sap_path_state == SapPathState::Scanning {
                        ui.spinner();
                        ui.label(RichText::new(t.scanning_saplogon).size(14.0));
                    } else {
                        ui.label(RichText::new(t.saplogon_missing).size(14.0).color(MUTED));
                    }
                    if ui.button(t.select_saplogon_btn).clicked() {
                        choose = true;
                    }
                });
            });
        if choose {
            self.choose_saplogon();
        }
    }

    fn draw_authentication(&mut self, ctx: &Context) {
        let creating = !self.vault_exists;
        let t = self.ui_lang.tr();
        let mut chosen_lang = None;
        let mut import_clicked = false;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BACKGROUND).inner_margin(egui::Margin::same(16)))
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    for lang in UiLang::ALL.into_iter().rev() {
                        let selected = self.ui_lang == lang;
                        if ui
                            .selectable_label(selected, RichText::new(lang.label()).size(13.0).strong())
                            .clicked()
                        {
                            chosen_lang = Some(lang);
                        }
                    }
                });

                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(56.0);
                        ui.label(RichText::new("SAP VAULT").size(14.0).strong().color(ACCENT));
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(if creating { t.create_vault_title } else { t.unlock_vault_title })
                                .size(30.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if creating { t.create_vault_desc } else { t.unlock_vault_desc })
                                .size(15.0)
                                .color(MUTED),
                        );
                        ui.add_space(28.0);

                        egui::Frame::new()
                            .fill(CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(12.0)
                            .inner_margin(egui::Margin::same(28))
                            .show(ui, |ui| {
                                ui.set_width(380.0);
                                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.label(RichText::new(t.master_password).size(14.0).strong().color(TEXT));
                                    ui.add_space(6.0);
                                    let password_response = ui.add_sized(
                                        [380.0, 42.0],
                                        TextEdit::singleline(&mut *self.master_password)
                                            .password(true)
                                            .font(FontId::proportional(16.0))
                                            .margin(egui::Margin::symmetric(12, 10))
                                            .hint_text(t.password_hint),
                                    );
                                    clear_text_undoer(ui.ctx(), password_response.id);

                                    if creating {
                                        ui.add_space(16.0);
                                        ui.label(RichText::new(t.confirm_password).size(14.0).strong().color(TEXT));
                                        ui.add_space(6.0);
                                        let confirm_response = ui.add_sized(
                                            [380.0, 42.0],
                                            TextEdit::singleline(&mut *self.confirm_password)
                                                .password(true)
                                                .font(FontId::proportional(16.0))
                                                .margin(egui::Margin::symmetric(12, 10))
                                                .hint_text(t.password_confirm_hint),
                                        );
                                        clear_text_undoer(ui.ctx(), confirm_response.id);
                                    }

                                    ui.add_space(22.0);
                                    let button_text = if creating { t.create_vault_btn } else { t.unlock_btn };
                                    let clicked = ui
                                        .add_sized(
                                            [380.0, 46.0],
                                            egui::Button::new(
                                                RichText::new(button_text).size(16.0).strong().color(ACCENT_DARK),
                                            )
                                            .fill(ACCENT)
                                            .corner_radius(8.0),
                                        )
                                        .clicked();
                                    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if clicked || enter_pressed {
                                        if creating {
                                            self.create_vault();
                                        } else {
                                            self.unlock_vault();
                                        }
                                    }

                                    ui.add_space(10.0);
                                    if ui
                                        .add_sized(
                                            [380.0, 38.0],
                                            egui::Button::new(RichText::new(t.import_backup_btn).size(14.0).color(MUTED))
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::new(1.0_f32, BORDER))
                                                .corner_radius(8.0),
                                        )
                                        .clicked()
                                    {
                                        import_clicked = true;
                                    }

                                    if creating {
                                        ui.add_space(12.0);
                                        ui.label(RichText::new(t.no_recovery_note).size(13.0).color(MUTED));
                                    }
                                });
                            });

                        ui.add_space(18.0);
                        if let Some(status) = &self.status {
                            show_status(ui, status);
                        }
                    });
                });
            });

        if let Some(lang) = chosen_lang {
            self.set_ui_lang(lang);
        }
        if import_clicked {
            self.import_backup();
        }
    }

    fn create_vault(&mut self) {
        let t = self.ui_lang.tr();
        if self.master_password.chars().count() < MIN_MASTER_PASSWORD_LEN {
            self.status = Some(error_status(t.password_too_short));
            return;
        }
        if self.master_password.as_str() != self.confirm_password.as_str() {
            self.status = Some(error_status(t.passwords_mismatch));
            return;
        }
        let Some(path) = self.vault_path.as_ref() else {
            self.status = Some(error_status("Vault path unavailable."));
            return;
        };
        match path.try_exists() {
            Ok(false) => {}
            Ok(true) => {
                self.vault_exists = true;
                return;
            }
            Err(error) => {
                self.status = Some(error_status(format!("{error}")));
                return;
            }
        }

        let session = match VaultSession::create(self.master_password.as_str()) {
            Ok(session) => session,
            Err(error) => {
                self.status = Some(error_status(error));
                return;
            }
        };
        if let Err(error) = session.save_new(path) {
            self.status = Some(error_status(error));
            return;
        }

        self.vault_exists = true;
        self.session = Some(session);
        self.master_password.zeroize();
        self.confirm_password.zeroize();
        self.status = Some(StatusMessage {
            text: t.vault_created.to_owned(),
            kind: StatusKind::Info,
        });
    }

    fn unlock_vault(&mut self) {
        let Some(path) = self.vault_path.as_ref() else {
            self.status = Some(error_status("Vault path unavailable."));
            return;
        };
        match VaultSession::load(path, self.master_password.as_str()) {
            Ok(session) => {
                self.session = Some(session);
                self.master_password.zeroize();
                self.confirm_password.zeroize();
                self.selected_system = None;
                self.selected_environment = None;
                self.show_all_fields = false;
                self.unsaved_changes = false;
                self.status = None;
            }
            Err(error) => {
                self.master_password.zeroize();
                self.status = Some(error_status(error));
            }
        }
    }

    fn draw_workspace(&mut self, ctx: &Context) {
        let t = self.ui_lang.tr();
        let current_ui_lang = self.ui_lang;
        let mut chosen_ui_lang = None;
        let mut selected_system = self.selected_system.clone();
        let mut selected_environment = self.selected_environment.clone();
        let mut reveal_password = self.reveal_password;
        let mut show_all_fields = self.show_all_fields;
        let mut add_system_open = self.add_system_open;
        let mut add_environment_open = self.add_environment_open;
        let mut add_system_name = std::mem::take(&mut self.add_system_name);
        let mut new_env = std::mem::take(&mut self.new_env);
        let mut status = self.status.take();
        let mut confirm_delete_system = self.confirm_delete_system.clone();
        let mut confirm_delete_env = self.confirm_delete_env.clone();
        let mut rename_system = self.rename_system.clone();
        let mut rename_env = self.rename_env.clone();
        let mut dirty = false;
        let mut retry_save = false;
        let mut unsaved_changes = self.unsaved_changes;
        let mut save_failure: Option<String> = None;
        let mut lock_requested = false;
        let mut choose_saplogon_requested = false;
        let mut export_backup_requested = false;
        let mut export_template_requested = false;
        let mut import_template_requested = false;
        let mut pending_launch: Option<String> = None;
        let vault_path = self.vault_path.clone();
        let saplogon_path = self.settings.saplogon_path.clone();

        if let Some(session) = self.session.as_mut() {
            SidePanel::left("system-list")
                .resizable(false)
                .exact_width(248.0)
                .frame(
                    egui::Frame::new()
                        .fill(SIDEBAR)
                        .inner_margin(egui::Margin::symmetric(16, 20)),
                )
                .show(ctx, |ui| {
                    ui.label(RichText::new("SAP VAULT").strong().size(20.0).color(ACCENT));
                    ui.add_space(26.0);
                    ui.label(RichText::new(t.systems_header).size(12.0).strong().color(MUTED));
                    ui.add_space(10.0);

                    if ui
                        .add_sized(
                            [ui.available_width(), 38.0],
                            egui::Button::new(RichText::new(t.add_system_btn).size(14.0).strong())
                                .corner_radius(8.0),
                        )
                        .clicked()
                    {
                        add_system_open = true;
                    }
                    ui.add_space(12.0);

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let system_count = session.vault.systems.len();
                            let drag_id = egui::Id::new("dragging_system_idx");
                            let mut dragging_idx = ui.ctx().data(|d| d.get_temp::<usize>(drag_id));
                            let mut move_system: Option<(usize, usize)> = None;

                            for idx in 0..system_count {
                                let system_id = session.vault.systems[idx].id.clone();
                                let system_name = session.vault.systems[idx].name.clone();
                                let selected =
                                    selected_system.as_deref() == Some(system_id.as_str());
                                let is_dragging_this = dragging_idx == Some(idx);

                                let fill = if is_dragging_this {
                                    Color32::from_rgb(38, 102, 132)
                                } else if selected {
                                    Color32::from_rgb(29, 78, 102)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let stroke = if selected || is_dragging_this {
                                    Stroke::new(1.0_f32, Color32::from_rgb(56, 145, 184))
                                } else {
                                    Stroke::NONE
                                };

                                let response = ui.add_sized(
                                    [ui.available_width(), 40.0],
                                    egui::Button::new(
                                        RichText::new(&system_name)
                                            .size(15.0)
                                            .strong()
                                            .color(if selected || is_dragging_this {
                                                Color32::WHITE
                                            } else {
                                                TEXT
                                            }),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(8.0)
                                    .sense(egui::Sense::click_and_drag()),
                                );

                                if response.drag_started() {
                                    dragging_idx = Some(idx);
                                    ui.ctx().data_mut(|d| d.insert_temp(drag_id, idx));
                                }

                                if response.clicked() {
                                    selected_system = Some(system_id.clone());
                                    selected_environment = None;
                                    show_all_fields = false;
                                }

                                response.context_menu(|ui| {
                                    if ui.button(t.rename_btn).clicked() {
                                        rename_system = Some((system_id.clone(), system_name.clone()));
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button(RichText::new(t.delete_system_btn).color(ERROR))
                                        .clicked()
                                    {
                                        confirm_delete_system = Some(system_id.clone());
                                        ui.close_menu();
                                    }
                                });

                                if let Some(from) = dragging_idx {
                                    if from != idx && response.hovered() {
                                        let y = if from < idx {
                                            response.rect.bottom() + 2.0
                                        } else {
                                            response.rect.top() - 2.0
                                        };
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(response.rect.left(), y),
                                                egui::pos2(response.rect.right(), y),
                                            ],
                                            Stroke::new(2.0_f32, ACCENT),
                                        );
                                        if ui.input(|i| i.pointer.any_released()) {
                                            move_system = Some((from, idx));
                                        }
                                    }
                                }

                                ui.add_space(4.0);
                            }

                            if dragging_idx.is_some() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                if ui.input(|i| i.pointer.any_released()) {
                                    ui.ctx().data_mut(|d| d.remove::<usize>(drag_id));
                                }
                            }

                            if let Some((from, to)) = move_system {
                                let item = session.vault.systems.remove(from);
                                session.vault.systems.insert(to, item);
                                dirty = true;
                            }
                        });

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
						ui.hyperlink_to(
                            RichText::new("GitHub").size(12.0).color(ACCENT),
                            "https://github.com/FabioJrGross/SapVault",
                        );
                        ui.add_space(4.0);
                        ui.label(RichText::new(t.encrypted_local_note).size(12.0).color(MUTED));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            for lang in UiLang::ALL {
                                let selected = current_ui_lang == lang;
                                if ui
                                    .selectable_label(selected, RichText::new(lang.label()).size(12.0).strong())
                                    .clicked()
                                {
                                    chosen_ui_lang = Some(lang);
                                }
                            }
                        });
                    });
                });

            if let Some(id) = selected_system.as_deref() {
                if !session.vault.systems.iter().any(|system| system.id == id) {
                    selected_system = session.vault.systems.first().map(|system| system.id.clone());
                    selected_environment = None;
                }
            } else if selected_system.is_none() && !session.vault.systems.is_empty() {
                selected_system = session.vault.systems.first().map(|system| system.id.clone());
            }

            let suggested_login_for_new = session
                .vault
                .systems
                .iter()
                .flat_map(|system| system.environments.iter())
                .find(|environment| !environment.login.trim().is_empty())
                .map(|environment| environment.login.clone())
                .unwrap_or_default();

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(BACKGROUND)
                        .inner_margin(egui::Margin::symmetric(32, 24)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                        let title = selected_system
                            .as_deref()
                            .and_then(|id| session.vault.systems.iter().find(|s| s.id == id))
                            .map(|s| s.name.as_str())
                            .unwrap_or("SAP Vault");
                        ui.label(RichText::new(title).size(26.0).strong().color(TEXT));
                        ui.label(RichText::new(t.app_subtitle).size(14.0).color(MUTED));
                        ui.add_space(12.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                            if ui
                                .add_sized(
                                    [152.0, 34.0],
                                    egui::Button::new(RichText::new(t.change_saplogon_btn).size(13.0))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                choose_saplogon_requested = true;
                            }
                            if ui
                                .add_sized(
                                    [148.0, 34.0],
                                    egui::Button::new(RichText::new(t.export_template_btn).size(13.0))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                export_template_requested = true;
                            }
                            if ui
                                .add_sized(
                                    [142.0, 34.0],
                                    egui::Button::new(RichText::new(t.export_backup_btn).size(13.0))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                export_backup_requested = true;
                            }
                            if ui
                                .add_sized(
                                    [130.0, 34.0],
                                    egui::Button::new(RichText::new(t.lock_vault_btn).size(13.0))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                lock_requested = true;
                            }
                        });

                        if let Some(message) = &status {
                            ui.add_space(10.0);
                            show_status(ui, message);
                        }
                        if unsaved_changes && ui.button("Retry save").clicked() {
                            retry_save = true;
                        }

                        ui.add_space(20.0);

                        let system_index = selected_system.as_deref().and_then(|id| {
                            session.vault.systems.iter().position(|system| system.id == id)
                        });
                        let Some(system_index) = system_index else {
                            ui.vertical_centered(|ui| {
                                ui.add_space(64.0);
                                ui.label(RichText::new(t.vault_ready_title).size(24.0).strong());
                                ui.add_space(6.0);
                                ui.label(RichText::new(t.vault_ready_desc).size(15.0).color(MUTED));
                                ui.add_space(20.0);
                                if ui
                                    .add_sized(
                                        [220.0, 44.0],
                                        egui::Button::new(
                                            RichText::new(t.add_system_btn).size(15.0).strong().color(ACCENT_DARK),
                                        )
                                        .fill(ACCENT)
                                        .corner_radius(8.0),
                                    )
                                    .clicked()
                                {
                                    add_system_open = true;
                                }
                                ui.add_space(10.0);
                                if ui
                                    .add_sized(
                                        [220.0, 40.0],
                                        egui::Button::new(RichText::new(t.import_template_btn).size(14.0).color(TEXT))
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                            .corner_radius(8.0),
                                    )
                                    .clicked()
                                {
                                    import_template_requested = true;
                                }
                            });
                            return;
                        };

                        let system = &mut session.vault.systems[system_index];
                        let current_sys_id = system.id.clone();

                        // Abas dos ambientes com drag-and-drop e menu de contexto
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                            let env_count = system.environments.len();
                            let drag_id = egui::Id::new("dragging_env_idx");
                            let mut dragging_idx = ui.ctx().data(|d| d.get_temp::<usize>(drag_id));
                            let mut move_env: Option<(usize, usize)> = None;

                            for idx in 0..env_count {
                                let env_id = system.environments[idx].id.clone();
                                let env_name = system.environments[idx].name.clone();
                                let selected =
                                    selected_environment.as_deref() == Some(env_id.as_str());
                                let is_dragging_this = dragging_idx == Some(idx);

                                let fill = if is_dragging_this {
                                    Color32::from_rgb(38, 102, 132)
                                } else if selected {
                                    Color32::from_rgb(29, 78, 102)
                                } else {
                                    CARD
                                };
                                let stroke = if selected || is_dragging_this {
                                    Stroke::new(1.0_f32, Color32::from_rgb(56, 145, 184))
                                } else {
                                    Stroke::new(1.0_f32, BORDER)
                                };

                                let response = ui.add_sized(
                                    [92.0, 38.0],
                                    egui::Button::new(
                                        RichText::new(&env_name)
                                            .size(15.0)
                                            .strong()
                                            .color(if selected || is_dragging_this {
                                                Color32::WHITE
                                            } else {
                                                TEXT
                                            }),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(8.0)
                                    .sense(egui::Sense::click_and_drag()),
                                );

                                if response.drag_started() {
                                    dragging_idx = Some(idx);
                                    ui.ctx().data_mut(|d| d.insert_temp(drag_id, idx));
                                }

                                if response.clicked() {
                                    selected_environment = Some(env_id.clone());
                                }

                                response.context_menu(|ui| {
                                    if ui.button(t.rename_btn).clicked() {
                                        rename_env = Some((
                                            current_sys_id.clone(),
                                            env_id.clone(),
                                            env_name.clone(),
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button(RichText::new(t.delete_env_btn).color(ERROR))
                                        .clicked()
                                    {
                                        confirm_delete_env =
                                            Some((current_sys_id.clone(), env_id.clone()));
                                        ui.close_menu();
                                    }
                                });

                                if let Some(from) = dragging_idx {
                                    if from != idx && response.hovered() {
                                        let x = if from < idx {
                                            response.rect.right() + 4.0
                                        } else {
                                            response.rect.left() - 4.0
                                        };
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(x, response.rect.top()),
                                                egui::pos2(x, response.rect.bottom()),
                                            ],
                                            Stroke::new(2.0_f32, ACCENT),
                                        );
                                        if ui.input(|i| i.pointer.any_released()) {
                                            move_env = Some((from, idx));
                                        }
                                    }
                                }
                            }

                            if dragging_idx.is_some() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                if ui.input(|i| i.pointer.any_released()) {
                                    ui.ctx().data_mut(|d| d.remove::<usize>(drag_id));
                                }
                            }

                            if let Some((from, to)) = move_env {
                                let item = system.environments.remove(from);
                                system.environments.insert(to, item);
                                dirty = true;
                            }

                            if ui
                                .add_sized(
                                    [160.0, 38.0],
                                    egui::Button::new(RichText::new(t.add_env_btn).size(14.0).strong())
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                new_env = NewEnvironmentDraft {
                                    login: suggested_login_for_new.clone(),
                                    ..Default::default()
                                };
                                add_environment_open = true;
                            }
                        });

                        ui.add_space(18.0);

                        if system.environments.is_empty() {
                            egui::Frame::new()
                                .fill(CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(12.0)
                                .inner_margin(egui::Margin::same(28))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(t.no_envs_title).size(16.0).strong());
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(t.no_envs_desc).size(14.0).color(MUTED));
                                });
                        } else {
                            if selected_environment.as_deref().map_or(true, |id| {
                                !system.environments.iter().any(|environment| environment.id == id)
                            }) {
                                selected_environment = system.environments.first().map(|environment| environment.id.clone());
                            }
                            let environment_index = selected_environment.as_deref().and_then(|id| {
                                system.environments.iter().position(|environment| environment.id == id)
                            });

                            if let Some(environment_index) = environment_index {
                                let environment = &mut system.environments[environment_index];

                                egui::Frame::new()
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(12.0)
                                    .inner_margin(egui::Margin::same(28))
                                    .show(ui, |ui| {
                                        ui.set_min_width(520.0);

                                        dirty |= edit_text(ui, t.login_label, &mut environment.login, 380.0);
                                        ui.add_space(10.0);
                                        dirty |= language_selector(ui, t, &mut environment.language);
                                        if show_all_fields {
                                            ui.add_space(6.0);
                                            dirty |= edit_text(ui, t.other_language_label, &mut environment.language, 140.0);
                                        }
                                        if show_all_fields {
                                            ui.add_space(14.0);
                                            ui.separator();
                                            ui.add_space(12.0);
                                            dirty |= edit_text(ui, t.sid_label, &mut environment.sid, 380.0);
                                            ui.add_space(8.0);
                                            dirty |= edit_text(ui, t.client_label, &mut environment.client, 380.0);
                                            ui.add_space(8.0);
                                            dirty |= edit_text(ui, t.transaction_label, &mut environment.transaction, 380.0);
                                            ui.add_space(8.0);
                                            dirty |= edit_text(ui, t.sysname_label, &mut environment.sysname, 380.0);
                                            ui.label(RichText::new(t.sysname_hint).size(12.0).color(MUTED));
                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.add_sized(
                                                    [120.0, 38.0],
                                                    egui::Label::new(RichText::new(t.password_label).size(15.0).color(MUTED)),
                                                );
                                                let response = ui.add_sized(
                                                    [380.0, 38.0],
                                                    TextEdit::singleline(&mut environment.password)
                                                        .password(!reveal_password)
                                                        .font(FontId::proportional(15.0))
                                                        .margin(egui::Margin::symmetric(12, 8))
                                                        .hint_text(t.password_field_hint),
                                                );
                                                clear_text_undoer(ui.ctx(), response.id);
                                                dirty |= response.changed();
                                                if ui
                                                    .add_sized(
                                                        [86.0, 38.0],
                                                        egui::Button::new(
                                                            RichText::new(if reveal_password { t.hide_btn } else { t.show_btn }).size(13.0),
                                                        )
                                                        .corner_radius(8.0),
                                                    )
                                                    .clicked()
                                                {
                                                    reveal_password = !reveal_password;
                                                }
                                            });
                                        }

                                        ui.add_space(24.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add_sized(
                                                    [210.0, 48.0],
                                                    egui::Button::new(
                                                        RichText::new(t.launch_sap_btn)
                                                            .size(16.0)
                                                            .strong()
                                                            .color(ACCENT_DARK),
                                                    )
                                                    .fill(ACCENT)
                                                    .corner_radius(8.0),
                                                )
                                                .clicked()
                                            {
                                                pending_launch = Some(environment.id.clone());
                                            }
                                            ui.add_space(8.0);
                                            let toggle_label = if show_all_fields {
                                                t.hide_fields_btn
                                            } else {
                                                t.show_all_fields_btn
                                            };
                                            if ui
                                                .add_sized(
                                                    [200.0, 48.0],
                                                    egui::Button::new(RichText::new(toggle_label).size(14.0).color(TEXT))
                                                        .fill(Color32::TRANSPARENT)
                                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                                        .corner_radius(8.0),
                                                )
                                                .clicked()
                                            {
                                                show_all_fields = !show_all_fields;
                                            }
                                        });
                                    });
                            }
                        }
                    });
                });

            // Pop-up: Adicionar sistema
            let mut pending_system_name = None;
            if add_system_open {
                egui::Window::new(t.add_system_window)
                    .open(&mut add_system_open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(360.0);
                        ui.label(RichText::new(t.add_system_hint).size(14.0).color(MUTED));
                        ui.add_space(8.0);
                        ui.add_sized(
                            [360.0, 40.0],
                            TextEdit::singleline(&mut add_system_name)
                                .font(FontId::proportional(15.0))
                                .margin(egui::Margin::symmetric(12, 8))
                                .hint_text(t.add_system_placeholder),
                        );
                        ui.add_space(16.0);
                        if ui
                            .add_sized(
                                [360.0, 42.0],
                                egui::Button::new(RichText::new(t.add_btn).size(15.0).strong().color(ACCENT_DARK))
                                    .fill(ACCENT)
                                    .corner_radius(8.0),
                            )
                            .clicked()
                        {
                            pending_system_name = Some(add_system_name.trim().to_owned());
                        }
                    });
            }
            if let Some(name) = pending_system_name {
                if !name.is_empty()
                    && !session
                        .vault
                        .systems
                        .iter()
                        .any(|system| system.name.eq_ignore_ascii_case(&name))
                {
                    let id = session.vault.add_system(name);
                    selected_system = Some(id);
                    selected_environment = None;
                    add_system_name.clear();
                    add_system_open = false;
                    dirty = true;
                }
            }

            // Pop-up: Novo ambiente
            let mut confirm_new_env = false;
            if add_environment_open {
                egui::Window::new(t.new_env_window)
                    .open(&mut add_environment_open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(510.0);
                        edit_text(ui, t.tab_name_label, &mut new_env.name, 360.0);
                        ui.add_space(6.0);
                        edit_text(ui, t.sid_label, &mut new_env.sid, 360.0);
                        ui.add_space(6.0);
                        edit_text(ui, t.client_label, &mut new_env.client, 360.0);
                        ui.add_space(6.0);
                        edit_text(ui, t.transaction_label, &mut new_env.transaction, 360.0);
                        ui.add_space(6.0);
                        edit_text(ui, t.sysname_label, &mut new_env.sysname, 360.0);
                        ui.add_space(6.0);
                        edit_text(ui, t.login_label, &mut new_env.login, 360.0);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [120.0, 38.0],
                                egui::Label::new(RichText::new(t.password_label).size(15.0).color(MUTED)),
                            );
                            let response = ui.add_sized(
                                [360.0, 38.0],
                                TextEdit::singleline(&mut new_env.password)
                                    .password(true)
                                    .font(FontId::proportional(15.0))
                                    .margin(egui::Margin::symmetric(12, 8))
                                    .hint_text(t.password_field_hint),
                            );
                            clear_text_undoer(ui.ctx(), response.id);
                        });
                        ui.add_space(8.0);
                        language_selector(ui, t, &mut new_env.language);
                        ui.add_space(20.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 44.0],
                                egui::Button::new(
                                    RichText::new(t.save_env_btn).size(15.0).strong().color(ACCENT_DARK),
                                )
                                .fill(ACCENT)
                                .corner_radius(8.0),
                            )
                            .clicked()
                        {
                            confirm_new_env = true;
                        }
                    });
            }
            if confirm_new_env {
                let name = new_env.name.trim().to_owned();
                if !name.is_empty() {
                    if let Some(system_id) = selected_system.as_deref() {
                        let duplicate = session
                            .vault
                            .systems
                            .iter()
                            .find(|system| system.id == system_id)
                            .is_some_and(|system| {
                                system
                                    .environments
                                    .iter()
                                    .any(|environment| environment.name.eq_ignore_ascii_case(&name))
                            });
                        if !duplicate {
                            if let Some(id) = session.vault.add_environment(system_id, name) {
                                if let Some(system) = session.vault.systems.iter_mut().find(|s| s.id == system_id) {
                                    if let Some(env) = system.environments.iter_mut().find(|e| e.id == id) {
                                        env.sid = new_env.sid.trim().to_owned();
                                        env.login = new_env.login.trim().to_owned();
                                        env.password = new_env.password.clone();
                                        env.language = new_env.language.clone();
                                        env.client = new_env.client.trim().to_owned();
                                        env.transaction = new_env.transaction.trim().to_owned();
                                        env.sysname = new_env.sysname.trim().to_owned();
                                    }
                                }
                                selected_environment = Some(id);
                                new_env.password.zeroize();
                                new_env = NewEnvironmentDraft::default();
                                add_environment_open = false;
                                show_all_fields = false;
                                dirty = true;
                            }
                        }
                    }
                }
            }

            // Pop-up: Confirmar exclusão de sistema
            if let Some(sys_id) = confirm_delete_system.clone() {
                let mut open = true;
                let mut confirmed = false;
                let mut cancelled = false;
                egui::Window::new(t.confirm_delete_title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(360.0);
                        ui.label(RichText::new(t.confirm_delete_system_msg).size(14.0).color(TEXT));
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [120.0, 38.0],
                                    egui::Button::new(RichText::new(t.confirm_btn).strong().color(Color32::WHITE))
                                        .fill(Color32::from_rgb(185, 56, 56))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                confirmed = true;
                            }
                            if ui
                                .add_sized(
                                    [120.0, 38.0],
                                    egui::Button::new(RichText::new(t.cancel_btn).color(TEXT))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                cancelled = true;
                            }
                        });
                    });

                if confirmed {
                    session.vault.systems.retain(|s| s.id != sys_id);
                    if selected_system.as_deref() == Some(sys_id.as_str()) {
                        selected_system = session.vault.systems.first().map(|s| s.id.clone());
                        selected_environment = None;
                        show_all_fields = false;
                    }
                    confirm_delete_system = None;
                    dirty = true;
                } else if cancelled || !open {
                    confirm_delete_system = None;
                }
            }

            // Pop-up: Confirmar exclusão de ambiente
            if let Some((sys_id, env_id)) = confirm_delete_env.clone() {
                let mut open = true;
                let mut confirmed = false;
                let mut cancelled = false;
                egui::Window::new(t.confirm_delete_title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(360.0);
                        ui.label(RichText::new(t.confirm_delete_env_msg).size(14.0).color(TEXT));
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [120.0, 38.0],
                                    egui::Button::new(RichText::new(t.confirm_btn).strong().color(Color32::WHITE))
                                        .fill(Color32::from_rgb(185, 56, 56))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                confirmed = true;
                            }
                            if ui
                                .add_sized(
                                    [120.0, 38.0],
                                    egui::Button::new(RichText::new(t.cancel_btn).color(TEXT))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                cancelled = true;
                            }
                        });
                    });

                if confirmed {
                    if let Some(system) = session.vault.systems.iter_mut().find(|s| s.id == sys_id) {
                        system.environments.retain(|e| e.id != env_id);
                        if selected_environment.as_deref() == Some(env_id.as_str()) {
                            selected_environment = system.environments.first().map(|e| e.id.clone());
                        }
                        dirty = true;
                    }
                    confirm_delete_env = None;
                } else if cancelled || !open {
                    confirm_delete_env = None;
                }
            }

            // Pop-up: Renomear sistema
            if let Some((sys_id, mut new_name)) = rename_system.clone() {
                let mut open = true;
                let mut save = false;
                let mut cancel = false;
                egui::Window::new(t.rename_system_title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        let resp = ui.add_sized(
                            [340.0, 38.0],
                            TextEdit::singleline(&mut new_name)
                                .font(FontId::proportional(15.0))
                                .margin(egui::Margin::symmetric(12, 8)),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [120.0, 36.0],
                                    egui::Button::new(RichText::new(t.save_btn).strong().color(ACCENT_DARK))
                                        .fill(ACCENT)
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                save = true;
                            }
                            if ui
                                .add_sized(
                                    [120.0, 36.0],
                                    egui::Button::new(RichText::new(t.cancel_btn).color(TEXT))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });

                if save {
                    let trimmed = new_name.trim().to_owned();
                    let duplicate = session
                        .vault
                        .systems
                        .iter()
                        .any(|s| s.id != sys_id && s.name.eq_ignore_ascii_case(&trimmed));
                    if !trimmed.is_empty() && !duplicate {
                        if let Some(system) = session.vault.systems.iter_mut().find(|s| s.id == sys_id) {
                            system.name = trimmed;
                            dirty = true;
                        }
                    }
                    rename_system = None;
                } else if cancel || !open {
                    rename_system = None;
                } else {
                    rename_system = Some((sys_id, new_name));
                }
            }

            // Pop-up: Renomear ambiente
            if let Some((sys_id, env_id, mut new_name)) = rename_env.clone() {
                let mut open = true;
                let mut save = false;
                let mut cancel = false;
                egui::Window::new(t.rename_env_title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        let resp = ui.add_sized(
                            [340.0, 38.0],
                            TextEdit::singleline(&mut new_name)
                                .font(FontId::proportional(15.0))
                                .margin(egui::Margin::symmetric(12, 8)),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [120.0, 36.0],
                                    egui::Button::new(RichText::new(t.save_btn).strong().color(ACCENT_DARK))
                                        .fill(ACCENT)
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                save = true;
                            }
                            if ui
                                .add_sized(
                                    [120.0, 36.0],
                                    egui::Button::new(RichText::new(t.cancel_btn).color(TEXT))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8.0),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });

                if save {
                    let trimmed = new_name.trim().to_owned();
                    if let Some(system) = session.vault.systems.iter_mut().find(|s| s.id == sys_id) {
                        let duplicate = system
                            .environments
                            .iter()
                            .any(|e| e.id != env_id && e.name.eq_ignore_ascii_case(&trimmed));
                        if !trimmed.is_empty() && !duplicate {
                            if let Some(env) = system.environments.iter_mut().find(|e| e.id == env_id) {
                                env.name = trimmed;
                                dirty = true;
                            }
                        }
                    }
                    rename_env = None;
                } else if cancel || !open {
                    rename_env = None;
                } else {
                    rename_env = Some((sys_id, env_id, new_name));
                }
            }

            if dirty {
                unsaved_changes = true;
            }
            if dirty || retry_save || (lock_requested && unsaved_changes) {
                match vault_path.as_deref() {
                    Some(path) => match session.save(path) {
                        Ok(()) => {
                            unsaved_changes = false;
                            if status
                                .as_ref()
                                .map_or(true, |message| matches!(message.kind, StatusKind::Info))
                            {
                                status = Some(StatusMessage {
                                    text: t.changes_saved.to_owned(),
                                    kind: StatusKind::Info,
                                });
                            }
                        }
                        Err(error) => {
                            unsaved_changes = true;
                            save_failure = Some(error.clone());
                            status = Some(error_status(error));
                        }
                    },
                    None => {
                        unsaved_changes = true;
                        save_failure = Some("Vault path unavailable.".to_owned());
                        status = Some(error_status("Vault path unavailable."));
                    }
                }
            }

            if let Some(environment_id) = pending_launch {
                let launch_result = match saplogon_path.as_deref() {
                    Some(path) => session
                        .vault
                        .systems
                        .iter()
                        .find_map(|system| {
                            system
                                .environments
                                .iter()
                                .find(|environment| environment.id == environment_id)
                                .map(|environment| (system.name.as_str(), environment))
                        })
                        .map(|(system_name, environment)| {
                            let environment_name = environment.name.clone();
                            sap::launch(path, environment).map(|()| (system_name.to_owned(), environment_name))
                        })
                        .unwrap_or_else(|| Err("Environment not found.".to_owned())),
                    None => Err(t.saplogon_missing.to_owned()),
                };
                let launch_status = match launch_result {
                    Ok((system_name, environment_name)) => StatusMessage {
                        text: format!("SAP GUI: {system_name} / {environment_name}"),
                        kind: StatusKind::Info,
                    },
                    Err(error) => error_status(error),
                };
                status = Some(if let Some(error) = save_failure.as_deref() {
                    error_status(format!("{} ({error})", launch_status.text))
                } else {
                    launch_status
                });
            }
        }

        self.selected_system = selected_system;
        self.selected_environment = selected_environment;
        self.reveal_password = reveal_password;
        self.show_all_fields = show_all_fields;
        self.add_system_open = add_system_open;
        self.add_system_name = add_system_name;
        self.add_environment_open = add_environment_open;
        self.new_env = new_env;
        self.status = status;
        self.unsaved_changes = unsaved_changes;
        self.confirm_delete_system = confirm_delete_system;
        self.confirm_delete_env = confirm_delete_env;
        self.rename_system = rename_system;
        self.rename_env = rename_env;

        if let Some(lang) = chosen_ui_lang {
            self.set_ui_lang(lang);
        }
        if choose_saplogon_requested {
            self.choose_saplogon();
        }
        if export_backup_requested {
            self.export_backup();
        }
        if export_template_requested {
            self.export_template();
        }
        if import_template_requested {
            self.import_template();
        }
        if lock_requested && !self.unsaved_changes {
            self.session.take();
            self.selected_system = None;
            self.selected_environment = None;
            self.reveal_password = false;
            self.show_all_fields = false;
            self.master_password.zeroize();
            self.confirm_password.zeroize();
            self.confirm_delete_system = None;
            self.confirm_delete_env = None;
            self.rename_system = None;
            self.rename_env = None;
            self.status = Some(StatusMessage {
                text: self.ui_lang.tr().vault_locked.to_owned(),
                kind: StatusKind::Info,
            });
        }
    }
}

impl eframe::App for SapVaultApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_sap_search(ctx);
        self.draw_sap_banner(ctx);
        if self.session.is_some() {
            self.draw_workspace(ctx);
        } else {
            self.draw_authentication(ctx);
        }
    }
}

fn is_saplogon_path(path: &std::path::Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name.eq_ignore_ascii_case("saplogon.exe") || name.eq_ignore_ascii_case("saplgpad.exe")
    })
}

fn edit_text(ui: &mut egui::Ui, label: &str, value: &mut String, width: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([120.0, 38.0], egui::Label::new(RichText::new(label).size(15.0).color(MUTED)));
        changed = ui
            .add_sized(
                [width, 38.0],
                TextEdit::singleline(value)
                    .font(FontId::proportional(15.0))
                    .margin(egui::Margin::symmetric(12, 8))
                    .hint_text(label),
            )
            .changed();
    });
    changed
}

fn language_selector(ui: &mut egui::Ui, t: &Strings, current: &mut String) -> bool {
    let options = [
        ("PT", t.country_pt, Color32::from_rgb(34, 166, 98)),
        ("EN", t.country_en, Color32::from_rgb(59, 130, 246)),
        ("ES", t.country_es, Color32::from_rgb(217, 119, 6)),
        ("ZH", t.country_zh, Color32::from_rgb(220, 68, 68)),
    ];
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([120.0, 38.0], egui::Label::new(RichText::new(t.language_label).size(15.0).color(MUTED)));
        ui.spacing_mut().item_spacing.x = 8.0;
        for (code, country, color) in options {
            let selected = current.eq_ignore_ascii_case(code);
            let fill = if selected { color } else { INPUT_BG };
            let stroke = if selected {
                Stroke::new(1.5_f32, Color32::WHITE)
            } else {
                Stroke::new(1.0_f32, BORDER)
            };
            let text_color = if selected { Color32::WHITE } else { TEXT };
            if ui
                .add_sized(
                    [92.0, 38.0],
                    egui::Button::new(RichText::new(format!("{code} · {country}")).size(13.0).strong().color(text_color))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(8.0),
                )
                .clicked()
            {
                *current = code.to_owned();
                changed = true;
            }
        }
    });
    changed
}

fn show_status(ui: &mut egui::Ui, status: &StatusMessage) {
    let color = match status.kind {
        StatusKind::Info => MUTED,
        StatusKind::Error => ERROR,
    };
    ui.label(RichText::new(&status.text).size(14.0).color(color));
}

fn clear_text_undoer(ctx: &Context, id: egui::Id) {
    if let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

fn error_status(text: impl Into<String>) -> StatusMessage {
    StatusMessage {
        text: text.into(),
        kind: StatusKind::Error,
    }
}

fn set_theme(ctx: &Context) {
    configure_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BACKGROUND;
    style.visuals.window_fill = CARD;
    style.visuals.extreme_bg_color = INPUT_BG;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.widgets.noninteractive.bg_fill = CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.inactive.bg_fill = CARD;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(35, 50, 74);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(24.0));
    ctx.set_style(style);
}

fn configure_fonts(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();

    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\simsun.ttc",
        ];

        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "cjk".to_owned(),
                    std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                );
                if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    family.push("cjk".to_owned());
                }
                if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                    family.push("cjk".to_owned());
                }
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}