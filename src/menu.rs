//! Main menu view.
//!
//! Rendered when no game is running or the user returns from in-game.
//! Keeps all menu logic as pure view functions — no separate struct needed.

use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, text, Space, scrollable},
};
use crate::{App, MenuMessage, Screen};

pub fn view(app: &App) -> Element<MenuMessage> {
    let title = text("SNES Emulator")
        .size(40);

    // "Resume" button — only shown when a game is already loaded
    let resume_btn = if app.emu.is_some() && app.screen == Screen::Menu {
        Some(
            button("Resume Game")
                .on_press(MenuMessage::ResumeGame)
                .width(Length::Fixed(240.0)),
        )
    } else {
        None
    };

    let open_btn = button("Open ROM…")
        .on_press(MenuMessage::OpenRomDialog)
        .width(Length::Fixed(240.0));

    // Error banner
    let error_banner: Option<Element<MenuMessage>> = app.error.as_ref().map(|e| {
        container(text(format!("Error: {e}")).size(14))
            .style(|theme: &iced::Theme| {
                let palette = theme.extended_palette();
                container::Style {
                    background: Some(
                        iced::Color::from_rgb8(180, 40, 40).into()
                    ),
                    text_color: Some(iced::Color::WHITE),
                    border: iced::Border::default(),
                    shadow: iced::Shadow::default(),
                    snap: false,
                }
            })
            .padding(8)
            .width(Length::Fixed(240.0))
            .into()
    });

    // Recent ROMs list
    let recent_list: Element<MenuMessage> = if app.recent_roms.is_empty() {
        text("No recent ROMs").size(13).into()
    } else {
        let items: Vec<Element<MenuMessage>> = app.recent_roms
            .iter()
            .map(|path| {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Unknown");
                let path = path.clone();
                button(text(name).size(13))
                    .on_press(MenuMessage::RomFileSelected(Some(path)))
                    .width(Length::Fixed(240.0))
                    .into()
            })
            .collect();

        scrollable(
            column(items).spacing(4)
        )
            .height(Length::Fixed(200.0))
            .into()
    };

    // Assemble the menu column
    let mut menu_col = column![
        title,
        Space::new().height(24),
        open_btn,
    ]
        .spacing(8)
        .align_x(Alignment::Center);

    if let Some(btn) = resume_btn {
        menu_col = menu_col.push(btn);
    }

    if let Some(banner) = error_banner {
        menu_col = menu_col.push(Space::new().height(8));
        menu_col = menu_col.push(banner);
    }

    menu_col = menu_col
        .push(Space::new().height(16))
        .push(text("Recent ROMs").size(14))
        .push(recent_list);

    // Centre the menu on the screen
    container(menu_col)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}
