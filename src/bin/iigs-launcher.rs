//! A launcher for the emulator: saved machine configurations, ROM and disk
//! pickers, and a Launch button that starts `iigs` with the right flags.
//!
//! Configurations live in ~/Library/Application Support/iigs/launcher.json;
//! private disk copies (for "keep changes in a private copy") live in
//! ~/Library/Application Support/iigs/copies/<config>/.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Changes {
    /// Run read-only: whatever the guest writes is lost at quit.
    Discard,
    /// Copy the image once into the launcher's own folder and save there.
    PrivateCopy,
    /// Save straight back into the chosen image file.
    Original,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Config {
    name: String,
    /// None = the built-in Palimpsest ROM.
    rom: Option<String>,
    disks: [Option<String>; 2],
    ram_kb: usize,
    joystick: bool,
    changes: Changes,
    /// Some = agent mode: boot ROM 01 to Applesoft and pursue this goal.
    #[serde(default)]
    agent_goal: Option<String>,
}

impl Config {
    fn new(name: &str) -> Self {
        Config {
            name: name.into(),
            rom: None,
            disks: [None, None],
            ram_kb: 1152,
            joystick: false,
            changes: Changes::PrivateCopy,
            agent_goal: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    configs: Vec<Config>,
    selected: usize,
}

fn support_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Library/Application Support/iigs")
}

fn settings_path() -> PathBuf {
    support_dir().join("launcher.json")
}

/// The emulator binary: next to this launcher (cargo puts both in the same
/// target directory), else whatever `iigs` is on PATH.
fn emulator_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("iigs")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("iigs"))
}

/// What a file is, judged from its size and header.
fn describe_image(path: &str) -> String {
    let Ok(meta) = std::fs::metadata(path) else { return "missing".into() };
    let len = meta.len();
    let two_img = std::fs::read(path).ok().filter(|d| d.len() >= 4 && &d[..4] == b"2IMG").is_some();
    match (two_img, len) {
        (true, _) => "2IMG image".into(),
        (_, 819_200) => "3.5\" 800K".into(),
        (_, 143_360) => "5.25\" 140K".into(),
        (_, 131_072) => "128K ROM (ROM 00/01)".into(),
        (_, 262_144) => "256K ROM (ROM 03)".into(),
        (_, n) => format!("{n} bytes - not a size the emulator knows"),
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.into())
}

fn safe_dir_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// For a private-copy config, the copy of `original` to run with (made on
/// first use, then reused so the guest's saves persist).
fn private_copy(cfg: &Config, original: &str) -> Result<PathBuf, String> {
    let dir = support_dir().join("copies").join(safe_dir_name(&cfg.name));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dest = dir.join(file_name(original));
    if !dest.exists() {
        std::fs::copy(original, &dest).map_err(|e| format!("copy {original}: {e}"))?;
    }
    Ok(dest)
}

fn launch(cfg: &Config) -> Result<Child, String> {
    let mut cmd = Command::new(emulator_path());
    if let Some(rom) = &cfg.rom {
        cmd.arg("--rom").arg(rom);
    }
    for (i, d) in cfg.disks.iter().enumerate() {
        let Some(d) = d else { continue };
        if !Path::new(d).exists() {
            return Err(format!("drive {} image not found: {d}", i + 1));
        }
        let path = match cfg.changes {
            Changes::PrivateCopy => private_copy(cfg, d)?,
            _ => PathBuf::from(d),
        };
        cmd.arg(if i == 0 { "--disk" } else { "--disk2" }).arg(path);
    }
    if cfg.changes != Changes::Discard {
        cmd.arg("--writeback");
    }
    if cfg.joystick {
        cmd.arg("--joystick");
    }
    if let Some(goal) = &cfg.agent_goal {
        cmd.arg("--agent").arg(goal);
    }
    cmd.arg("--ram").arg(cfg.ram_kb.to_string());
    cmd.spawn().map_err(|e| format!("could not start {}: {e}", emulator_path().display()))
}

struct Running {
    name: String,
    child: Child,
}

struct App {
    saved: Saved,
    running: Vec<Running>,
    status: String,
    renaming: Option<String>,
}

impl App {
    fn load() -> Self {
        let saved: Saved = std::fs::read(settings_path())
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default();
        let mut app = App { saved, running: vec![], status: String::new(), renaming: None };
        if app.saved.configs.is_empty() {
            app.saved.configs.push(Config::new("Palimpsest (built-in ROM)"));
        }
        app.saved.selected = app.saved.selected.min(app.saved.configs.len() - 1);
        app
    }

    fn save(&mut self) {
        let res = std::fs::create_dir_all(support_dir())
            .and_then(|_| std::fs::write(settings_path(), serde_json::to_vec_pretty(&self.saved).unwrap()));
        if let Err(e) = res {
            self.status = format!("couldn't save settings: {e}");
        }
    }

    fn reap(&mut self) {
        let mut finished = vec![];
        self.running.retain_mut(|r| match r.child.try_wait() {
            Ok(Some(s)) => {
                finished.push(format!("{} exited ({s})", r.name));
                false
            }
            _ => true,
        });
        if let Some(f) = finished.pop() {
            self.status = f;
        }
    }

    fn config_list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Machines");
        ui.add_space(4.0);
        let mut changed = false;
        for i in 0..self.saved.configs.len() {
            let sel = i == self.saved.selected;
            if ui.selectable_label(sel, &self.saved.configs[i].name).clicked() && !sel {
                self.saved.selected = i;
                self.renaming = None;
                changed = true;
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("New").clicked() {
                self.saved.configs.push(Config::new("New machine"));
                self.saved.selected = self.saved.configs.len() - 1;
                self.renaming = Some("New machine".into());
                changed = true;
            }
            if ui.button("Duplicate").clicked() {
                let mut c = self.saved.configs[self.saved.selected].clone();
                c.name = format!("{} copy", c.name);
                self.saved.configs.push(c);
                self.saved.selected = self.saved.configs.len() - 1;
                changed = true;
            }
            let can_delete = self.saved.configs.len() > 1;
            if ui.add_enabled(can_delete, egui::Button::new("Delete")).clicked() {
                self.saved.configs.remove(self.saved.selected);
                self.saved.selected = self.saved.selected.saturating_sub(1);
                changed = true;
            }
        });
        if changed {
            self.save();
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let idx = self.saved.selected;

        // Name (click Rename to edit).
        ui.horizontal(|ui| {
            match &mut self.renaming {
                Some(buf) => {
                    let r = ui.text_edit_singleline(buf);
                    if ui.button("OK").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        let name = buf.trim().to_string();
                        if !name.is_empty() {
                            self.saved.configs[idx].name = name;
                            changed = true;
                        }
                        self.renaming = None;
                    }
                }
                None => {
                    ui.heading(&self.saved.configs[idx].name);
                    if ui.small_button("Rename").clicked() {
                        self.renaming = Some(self.saved.configs[idx].name.clone());
                    }
                }
            }
        });
        ui.separator();

        let cfg = &mut self.saved.configs[idx];
        egui::Grid::new("cfg").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
            ui.label("ROM");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.radio(cfg.rom.is_none(), "Built-in Palimpsest").clicked() && cfg.rom.is_some() {
                        cfg.rom = None;
                        changed = true;
                    }
                    if ui.button("Choose ROM file...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_title("Choose an Apple IIgs ROM image")
                            .add_filter("ROM images", &["bin", "rom", "ROM"])
                            .add_filter("All files", &["*"])
                            .pick_file()
                        {
                            cfg.rom = Some(p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                });
                if let Some(r) = &cfg.rom {
                    ui.label(format!("{}  ({})", file_name(r), describe_image(r))).on_hover_text(r);
                }
            });
            ui.end_row();

            for d in 0..2 {
                ui.label(format!("Drive {}", d + 1));
                ui.horizontal(|ui| {
                    if ui.button("Choose...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_title(format!("Disk image for drive {}", d + 1))
                            .add_filter("Disk images", &["po", "2mg", "2MG", "PO", "dsk", "do", "DSK"])
                            .add_filter("All files", &["*"])
                            .pick_file()
                        {
                            cfg.disks[d] = Some(p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                    match cfg.disks[d].clone() {
                        Some(p) => {
                            if ui.button("Eject").clicked() {
                                cfg.disks[d] = None;
                                changed = true;
                            }
                            ui.label(format!("{}  ({})", file_name(&p), describe_image(&p))).on_hover_text(&p);
                        }
                        None => {
                            ui.weak("empty");
                        }
                    }
                });
                ui.end_row();
            }

            ui.label("Memory");
            egui::ComboBox::from_id_salt("ram")
                .selected_text(match cfg.ram_kb {
                    128 => "128K (no card)".to_string(),
                    k if k >= 1024 => format!("{:.2} MB", k as f32 / 1024.0),
                    k => format!("{k}K"),
                })
                .show_ui(ui, |ui| {
                    for (kb, label) in [
                        (128, "128K (no card)"),
                        (1152, "1.125 MB (1 MB card)"),
                        (4224, "4.125 MB (4 MB card)"),
                        (8320, "8.125 MB (8 MB card)"),
                    ] {
                        if ui.selectable_value(&mut cfg.ram_kb, kb, label).changed() {
                            changed = true;
                        }
                    }
                });
            ui.end_row();

            ui.label("Disk changes");
            ui.vertical(|ui| {
                for (v, label, tip) in [
                    (Changes::PrivateCopy, "Keep in a private copy",
                     "The first launch copies each image into the launcher's folder; saves go there and persist. Your original files are never touched."),
                    (Changes::Discard, "Discard (read-only)", "Everything the IIgs writes is thrown away when you quit."),
                    (Changes::Original, "Write to the original files", "Saves go straight into the image files you chose."),
                ] {
                    if ui.radio_value(&mut cfg.changes, v, label).on_hover_text(tip).changed() {
                        changed = true;
                    }
                }
            });
            ui.end_row();

            ui.label("Input");
            if ui.checkbox(&mut cfg.joystick, "Start in joystick mode (arrows = stick)").changed() {
                changed = true;
            }
            ui.end_row();

            ui.label("Agent");
            ui.vertical(|ui| {
                let mut on = cfg.agent_goal.is_some();
                if ui.checkbox(&mut on, "Pythia agent drives Applesoft (ROM 01)").changed() {
                    cfg.agent_goal = on.then(|| cfg.agent_goal.take().unwrap_or_default());
                    changed = true;
                }
                if let Some(goal) = &mut cfg.agent_goal {
                    if ui.text_edit_singleline(goal).changed() { changed = true; }
                }
            });
            ui.end_row();
        });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let launch_btn = egui::Button::new(egui::RichText::new("  Launch  ").size(18.0));
            if ui.add(launch_btn).clicked() {
                let cfg = self.saved.configs[idx].clone();
                match launch(&cfg) {
                    Ok(child) => {
                        self.status = format!("started {}", cfg.name);
                        self.running.push(Running { name: cfg.name, child });
                    }
                    Err(e) => self.status = e,
                }
            }
            if self.saved.configs[idx].changes == Changes::PrivateCopy {
                let dir = support_dir().join("copies").join(safe_dir_name(&self.saved.configs[idx].name));
                if dir.exists() && ui.button("Reset private copies").on_hover_text(
                    "Delete this machine's private disk copies; the next launch starts from the originals again.",
                ).clicked() {
                    self.status = match std::fs::remove_dir_all(&dir) {
                        Ok(_) => "private copies reset".into(),
                        Err(e) => format!("couldn't reset: {e}"),
                    };
                }
            }
        });

        ui.add_space(10.0);
        ui.collapsing("Keys inside the emulator", |ui| {
            ui.label("F12: Reset    F11: joystick mode on/off");
            ui.label("Control+Command: capture / release the mouse");
            ui.label("Command = Open-Apple, Option = Option (joystick buttons 0 / 1)");
        });

        if changed {
            self.save();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.reap();
        egui::Panel::left("machines").resizable(true).default_size(220.0).show(ui, |ui| {
            self.config_list(ui);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.running.is_empty() {
                        let names: Vec<&str> = self.running.iter().map(|r| r.name.as_str()).collect();
                        ui.label(format!("running: {}", names.join(", ")));
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.editor(ui);
        });
        // Keep polling running children so the status updates when they exit.
        if !self.running.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 470.0]).with_title("Apple IIgs Launcher"),
        ..Default::default()
    };
    eframe::run_native("Apple IIgs Launcher", options, Box::new(|_cc| Ok(Box::new(App::load()))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrips_through_json() {
        let mut c = Config::new("GS/OS");
        c.rom = Some("/x/rom01.bin".into());
        c.disks[1] = Some("/x/b.po".into());
        c.changes = Changes::Original;
        let s = Saved { configs: vec![c], selected: 0 };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.configs[0].disks[1].as_deref(), Some("/x/b.po"));
        assert_eq!(back.configs[0].changes, Changes::Original);
    }

    #[test]
    fn copy_dirs_are_filesystem_safe() {
        assert_eq!(safe_dir_name("GS/OS 6.0.4 (ROM 01)"), "GS_OS_6_0_4__ROM_01_");
    }
}
