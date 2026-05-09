#![allow(internal_features)]
#![feature(rustc_attrs)]
// Allow custom niche optimizations and disable warnings about doing so.
use iced::{Element, Length, Subscription, Task, Theme};
use iced::widget::container;
use std::path::PathBuf;
use iced::Event;
use iced::keyboard::Key;
use crate::cart::Cartridge;
use crate::menu::view;
use crate::snes::Snes;
use crate::game_widget::EmuState;

mod memory;
mod bus;
mod snes;
mod ppu;
mod cpu;
mod dma;
mod cart;
mod apu;
mod constants;
mod event_queue;
mod scheduler;
mod menu;
mod game_widget;
mod framebuffer;

fn main() -> iced::Result {
    tracing_subscriber::fmt::init();
    iced::application("SNES Emulator", App::update, App::view)
        .theme(|_| Theme::Dark)
        .window_size((1024.0, 768.0))
        .run_with(|| (App::default(), Task::none()))
}

#[derive(Default)]
struct App {
    screen: Screen,
    // Emulator instance (None until a ROM is loaded)
    emu: Option<EmuState>,
    // Most recently used ROM paths (for the menu)
    recent_roms: Vec<PathBuf>,
    // Error message to display in the menu
    error: Option<String>,
}

#[derive(Default, PartialEq, Eq)]
enum Screen {
    #[default]
    Menu,
    Game,
}

// -----------------------------------------------------------------------------
// Messages
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum MenuMessage {
    // Menu actions
    OpenRomDialog,
    RomFileSelected(Option<PathBuf>),
    RomLoaded(Result<LoadedRom, String>),
    ResumeGame,
    ResetGame,
    QuitToMenu,
    Quit,

    // In-game actions
    PauseToggle,
    FrameReady(Vec<u8>), // emulator thread sends completed framebuffer bytes

    // Input events passed through from game widget
    KeyPressed(iced::keyboard::Key),
    KeyReleased(iced::keyboard::Key),

    // Settings (stub — expand as needed)
    ScaleChanged(f32),
}

// Temporary struct used to carry ROM data from the async load task
#[derive(Debug, Clone)]
pub struct LoadedRom {
    pub title: String,
    pub initial_frame: Vec<u8>,
}

// -----------------------------------------------------------------------------
// Update
// -----------------------------------------------------------------------------

impl App {
    fn update(&mut self, message: MenuMessage) -> Task<MenuMessage> {
        match message {
            MenuMessage::OpenRomDialog => {
                return Task::perform(
                    async {
                        let path = rfd::AsyncFileDialog::new()
                            .set_title("Open ROM")
                            .add_filter("SNES ROM", &["sfc", "smc", "zip"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf());
                        MenuMessage::RomFileSelected(path)
                    },
                    |m| m,
                );
            }

            MenuMessage::RomFileSelected(Some(path)) => {
                self.recent_roms.retain(|p| p != &path);
                self.recent_roms.insert(0, path.clone());
                self.recent_roms.truncate(10);
                self.error = None;
                return Task::perform(load_rom(path), MenuMessage::RomLoaded);
            }

            MenuMessage::RomFileSelected(None) => {}

            MenuMessage::RomLoaded(Ok(rom)) => {
                self.emu = Some(EmuState {
                    framebuffer: rom.initial_frame,
                    title: rom.title,
                    paused: false,
                });
                self.screen = Screen::Game;
            }

            MenuMessage::RomLoaded(Err(e)) => {
                self.error = Some(e);
            }

            MenuMessage::ResumeGame => {
                self.screen = Screen::Game;
            }

            MenuMessage::ResetGame => {
                // TODO: reset emulator state
                self.screen = Screen::Game;
            }

            MenuMessage::QuitToMenu => {
                self.screen = Screen::Menu;
            }

            MenuMessage::PauseToggle => {
                if let Some(emu) = &mut self.emu {
                    emu.paused = !emu.paused;
                }
            }

            MenuMessage::FrameReady(fb) => {
                if let Some(emu) = &mut self.emu {
                    emu.framebuffer = fb;
                }
            }

            MenuMessage::KeyPressed(_key) => {
                // TODO: translate key to joypad input and forward to emulator
            }

            MenuMessage::KeyReleased(_key) => {
                // TODO: release joypad button
            }

            MenuMessage::ScaleChanged(_) => {}
        }

        Task::none()
    }

    // -------------------------------------------------------------------------
    // View
    // -------------------------------------------------------------------------

    fn view(&self) -> Element<MenuMessage> {
        match self.screen {
            Screen::Menu => menu::view(self),
            Screen::Game => self.view_game(),
        }
    }

    fn view_game(&self) -> Element<MenuMessage> {
        use iced::widget::{column, row, button, text, Space};

        let toolbar = row![
            button("Menu")  .on_press(MenuMessage::QuitToMenu),
            button("Reset") .on_press(MenuMessage::ResetGame),
            button(if self.emu.as_ref().map_or(false, |e| e.paused) {
                "Resume"
            } else {
                "Pause"
            }).on_press(MenuMessage::PauseToggle),
            Space::new().width(Length::Fill),
            text(self.emu.as_ref().map_or("", |e| &e.title)),
        ]
            .spacing(8)
            .padding(4);

        let game_area: Element<MenuMessage> = if let Some(emu) = &self.emu {
            game_widget::GameWidget::new(&emu.framebuffer).into()
        } else {
            text("No ROM loaded").into()
        };

        column![toolbar, game_area]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // -------------------------------------------------------------------------
    // Subscription (keyboard events while in-game)
    // -------------------------------------------------------------------------

    fn subscription(&self) -> Subscription<MenuMessage> {
        use iced::keyboard;


        if self.screen != Screen::Game {
            return Subscription::none();
        }

        iced::event::listen_with(|event, _status, _id| {
            match event {
                Event::Keyboard(keyboard::Event::KeyPressed {
                                        key,
                                        modifiers,
                                    ..
                                }) => {
                    // 2. Handle specific keys
                    match key.as_ref() {
                        Key::Character("q")  if modifiers.control() => {
                            // Example: Ctrl+Q
                            Some(MenuMessage::Quit)
                        },
                        _ => None,
                    }
                }
                _ => None,
            }
        })
    }
}

// -----------------------------------------------------------------------------
// Async ROM loading
// -----------------------------------------------------------------------------

async fn load_rom(path: PathBuf) -> Result<LoadedRom, String> {
    // Read file bytes
    let data = tokio_or_std_read(&path).await
        .map_err(|e| format!("Failed to read ROM: {e}"))?;

    // Parse cartridge
    let cart = Cartridge::load(data)
        .map_err(|e| format!("Invalid ROM: {e}"))?;

    let title = cart.title.clone();

    // Boot the emulator for one frame to get an initial (blank) framebuffer
    let mut snes = Snes::new(cart);
    snes.run_frame();
    let fb = snes_framebuffer_to_rgba(snes.framebuffer());

    Ok(LoadedRom { title, initial_frame: fb })
}

/// Convert the emulator's RGBA8888 `u32` framebuffer to a flat `Vec<u8>`.
pub fn snes_framebuffer_to_rgba(fb: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fb.len() * 4);
    for &pixel in fb {
        out.push(((pixel >> 16) & 0xFF) as u8); // R
        out.push(((pixel >> 8) & 0xFF) as u8); // G
        out.push((pixel & 0xFF) as u8); // B
        out.push(0xFF);                          // A (always opaque)
    }
    out
}

/// Simple file reading without requiring tokio.
async fn tokio_or_std_read(path: &PathBuf) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}
