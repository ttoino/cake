//! Media sidebar panel.
//!
//! Shows a player chooser, album art, track title/artist, transport controls,
//! and a seekable progress bar for the active MPRIS2 player.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::mpris::{MprisHandle, MprisState};
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::controls::BoundScale;

/// Messages the media panel accepts.
#[derive(Debug)]
pub enum MediaPanelInput {
    Update(MprisState),
    SelectPlayer(usize),
    PlayPause,
    Previous,
    Next,
    Seek(i64),
}

/// Media panel state.
pub struct MediaPanel {
    mpris: MprisHandle,
    state: MprisState,

    picture: gtk::Picture,
    title_label: gtk::Label,
    artist_label: gtk::Label,

    play_button: gtk::Button,
    prev_button: gtk::Button,
    next_button: gtk::Button,

    position_scale: BoundScale,
    current_time_label: gtk::Label,
    total_time_label: gtk::Label,

    player_dropdown: gtk::DropDown,
    dropdown_model: gtk::StringList,
    dropdown_handler: gtk::glib::SignalHandlerId,
}

#[relm4::component(pub)]
impl SimpleComponent for MediaPanel {
    type Init = MprisHandle;
    type Input = MediaPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["media-panel"],

            #[local_ref]
            player_dropdown_view -> gtk::DropDown {
                set_halign: gtk::Align::Fill,
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 12,
                set_vexpand: true,
                set_valign: gtk::Align::Center,

                #[local_ref]
                picture_view -> gtk::Picture {
                    set_halign: gtk::Align::Center,
                    set_content_fit: gtk::ContentFit::Cover,
                },

                #[local_ref]
                title_label_view -> gtk::Label {
                    set_halign: gtk::Align::Center,
                    set_wrap: true,
                    set_justify: gtk::Justification::Center,
                    set_max_width_chars: 32,
                },

                #[local_ref]
                artist_label_view -> gtk::Label {
                    set_halign: gtk::Align::Center,
                    set_wrap: true,
                    set_justify: gtk::Justification::Center,
                    set_max_width_chars: 32,
                },
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 8,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 16,
                    set_halign: gtk::Align::Center,
                    set_css_classes: &["media-controls"],

                    #[local_ref]
                    prev_button_view -> gtk::Button { },

                    #[local_ref]
                    play_button_view -> gtk::Button { },

                    #[local_ref]
                    next_button_view -> gtk::Button { },
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,
                    set_valign: gtk::Align::End,
                    set_css_classes: &["media-progress"],

                    #[local_ref]
                    current_time_label_view -> gtk::Label { },

                    #[local_ref]
                    position_scale_view -> gtk::Scale {
                        set_hexpand: true,
                        set_draw_value: false,
                    },

                    #[local_ref]
                    total_time_label_view -> gtk::Label { },
                },
            },
        }
    }

    fn init(
        mpris: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::MEDIA.subscribe_optional(sender.input_sender(), |state| {
            Some(MediaPanelInput::Update(state.clone()))
        });
        let initial = state::MEDIA.read().clone();

        let dropdown_model = gtk::StringList::new(&[]);
        let player_dropdown = gtk::DropDown::builder()
            .model(&dropdown_model)
            .halign(gtk::Align::Fill)
            .build();

        let s = sender.clone();
        let dropdown_handler = player_dropdown.connect_selected_notify(move |dropdown| {
            let idx = dropdown.selected() as usize;
            s.input(MediaPanelInput::SelectPlayer(idx));
        });

        let picture = gtk::Picture::builder()
            .width_request(280)
            .height_request(280)
            .css_classes(["album-art"])
            .build();

        let title_label = gtk::Label::builder().css_classes(["media-title"]).build();
        let artist_label = gtk::Label::builder()
            .css_classes(["media-artist", "dim-label"])
            .build();

        let prev_button = gtk::Button::builder()
            .css_classes(["icon-button"])
            .tooltip_text("Previous")
            .build();
        let prev = sender.clone();
        prev_button.connect_clicked(move |_| {
            prev.input(MediaPanelInput::Previous);
        });

        let play_button = gtk::Button::builder()
            .css_classes(["icon-button", "play-button"])
            .build();
        let play = sender.clone();
        play_button.connect_clicked(move |_| {
            play.input(MediaPanelInput::PlayPause);
        });

        let next_button = gtk::Button::builder()
            .css_classes(["icon-button"])
            .tooltip_text("Next")
            .build();
        let next = sender.clone();
        next_button.connect_clicked(move |_| {
            next.input(MediaPanelInput::Next);
        });

        let current_time_label = gtk::Label::builder()
            .css_classes(["media-time"])
            .label("0:00")
            .build();
        let total_time_label = gtk::Label::builder()
            .css_classes(["media-time"])
            .label("0:00")
            .build();

        let seek = sender.clone();
        let position_scale =
            BoundScale::new(gtk::Orientation::Horizontal, (0.0, 1.0), 1.0, move |pos| {
                seek.input(MediaPanelInput::Seek(pos as i64));
            });
        position_scale.widget().set_hexpand(true);

        let player_dropdown_view = player_dropdown.clone();
        let picture_view = picture.clone();
        let title_label_view = title_label.clone();
        let artist_label_view = artist_label.clone();
        let prev_button_view = prev_button.clone();
        let play_button_view = play_button.clone();
        let next_button_view = next_button.clone();
        let current_time_label_view = current_time_label.clone();
        let position_scale_view = position_scale.widget().clone();
        let total_time_label_view = total_time_label.clone();

        let model = MediaPanel {
            mpris,
            state: initial,
            picture,
            title_label,
            artist_label,
            play_button,
            prev_button,
            next_button,
            position_scale,
            current_time_label,
            total_time_label,
            player_dropdown,
            dropdown_model,
            dropdown_handler,
        };

        model.refresh_ui();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            MediaPanelInput::Update(state) => {
                self.state = state;
                self.refresh_ui();
            }
            MediaPanelInput::SelectPlayer(idx) => {
                if let Some(player) = self.state.players.get(idx) {
                    self.mpris.set_active_player(player.bus_name.clone());
                }
            }
            MediaPanelInput::PlayPause => {
                if let Some(bus) = active_bus(&self.state) {
                    self.mpris.play_pause(bus);
                }
            }
            MediaPanelInput::Previous => {
                if let Some(bus) = active_bus(&self.state) {
                    self.mpris.previous(bus);
                }
            }
            MediaPanelInput::Next => {
                if let Some(bus) = active_bus(&self.state) {
                    self.mpris.next(bus);
                }
            }
            MediaPanelInput::Seek(pos) => {
                if let Some(bus) = active_bus(&self.state) {
                    self.mpris.seek(bus, pos);
                }
            }
        }
    }
}

impl MediaPanel {
    fn refresh_ui(&self) {
        let active_idx = self
            .state
            .active_bus
            .as_ref()
            .and_then(|bus| self.state.players.iter().position(|p| &p.bus_name == bus))
            .unwrap_or(0);
        let player = self.state.players.get(active_idx);

        // Player chooser
        self.player_dropdown.block_signal(&self.dropdown_handler);
        while self.dropdown_model.n_items() > 0 {
            self.dropdown_model.remove(0);
        }
        for p in &self.state.players {
            self.dropdown_model.append(&p.identity);
        }
        if !self.state.players.is_empty() {
            self.player_dropdown.set_selected(active_idx as u32);
        }
        self.player_dropdown.unblock_signal(&self.dropdown_handler);

        let has_players = !self.state.players.is_empty();
        self.player_dropdown.set_visible(has_players);
        self.picture.set_visible(has_players);
        self.play_button.set_visible(has_players);
        self.prev_button.set_visible(has_players);
        self.next_button.set_visible(has_players);

        if !has_players {
            self.title_label.set_css_classes(&["empty-state"]);
            self.title_label.set_text("No media players");
            self.artist_label.set_visible(false);
            self.position_scale.widget().set_visible(false);
            self.current_time_label.set_visible(false);
            self.total_time_label.set_visible(false);
            return;
        }
        self.title_label.set_css_classes(&["media-title"]);

        // Album art
        if let Some(track) = player.and_then(|p| p.track.as_ref()) {
            if let Some(url) = &track.art_url {
                if url.starts_with("file://") {
                    let file = gtk::gio::File::for_uri(url);
                    self.picture.set_file(Some(&file));
                } else {
                    self.picture.set_file(Option::<&gtk::gio::File>::None);
                }
            } else {
                self.picture.set_file(Option::<&gtk::gio::File>::None);
            }
        } else {
            self.picture.set_file(Option::<&gtk::gio::File>::None);
        }

        // Title / artist
        if let Some(player) = player {
            if let Some(track) = &player.track {
                self.title_label.set_text(&track.title);
                let artist = if track.artists.is_empty() {
                    "Unknown artist".to_string()
                } else {
                    track.artists.join(", ")
                };
                self.artist_label.set_text(&artist);
                self.artist_label.set_visible(true);
            } else {
                self.title_label.set_text(&player.identity);
                self.artist_label.set_text("No track");
                self.artist_label.set_visible(true);
            }
        } else {
            self.title_label.set_text("No media players");
            self.artist_label.set_visible(false);
        }

        // Transport controls
        if let Some(player) = player {
            let play_icon = if player.playing {
                icons::PAUSE
            } else {
                icons::PLAY
            };
            let play_tooltip = if player.playing { "Pause" } else { "Play" };
            set_icon_button(&self.play_button, play_icon, Some(play_tooltip));
            self.play_button
                .set_sensitive(player.can_play || player.can_pause);

            set_icon_button(&self.prev_button, icons::SKIP_PREVIOUS, Some("Previous"));
            self.prev_button.set_sensitive(player.can_go_previous);

            set_icon_button(&self.next_button, icons::SKIP_NEXT, Some("Next"));
            self.next_button.set_sensitive(player.can_go_next);
        } else {
            set_icon_button(&self.play_button, icons::PLAY, Some("Play"));
            self.play_button.set_sensitive(false);
            self.prev_button.set_sensitive(false);
            self.next_button.set_sensitive(false);
        }

        // Progress bar
        let scale = self.position_scale.widget();
        if let Some((position, Some(track))) = player.map(|p| (p.position_us, p.track.as_ref())) {
            let length = track.length_us.max(0);
            if length > 0 {
                let position = position.clamp(0, length);
                self.position_scale.set_range(0.0, length as f64);
                self.position_scale.set_value(position as f64);
                scale.set_visible(true);
                self.current_time_label.set_text(&format_us(position));
                self.total_time_label.set_text(&format_us(length));
                self.current_time_label.set_visible(true);
                self.total_time_label.set_visible(true);
            } else {
                scale.set_visible(false);
                self.current_time_label.set_visible(false);
                self.total_time_label.set_visible(false);
            }
        } else {
            scale.set_visible(false);
            self.current_time_label.set_visible(false);
            self.total_time_label.set_visible(false);
        }
    }
}

fn active_bus(state: &MprisState) -> Option<String> {
    state.active_bus.clone().or_else(|| {
        state
            .players
            .iter()
            .find(|p| p.playing)
            .or_else(|| state.players.first())
            .map(|p| p.bus_name.clone())
    })
}

fn set_icon_button(button: &gtk::Button, icon: &str, tooltip: Option<&str>) {
    let label = gtk::Label::builder()
        .css_classes(["icon"])
        .label(icon)
        .build();
    button.set_child(Some(&label));
    if let Some(tip) = tooltip {
        button.set_tooltip_text(Some(tip));
    }
}

fn format_us(us: i64) -> String {
    let secs = us / 1_000_000;
    let mins = secs / 60;
    let secs = secs % 60;
    format!("{mins}:{secs:02}")
}
