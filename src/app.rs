use std::collections::{HashMap, HashSet};

use iced::widget::{
    Column, Row, button, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Task, Theme};

use crate::dns::{self, DnsPreset, PRESETS, ProbeResult};
use crate::platform::{self, Adapter};

const PAGE: Color = Color::from_rgb(0.035, 0.047, 0.075);
const SIDEBAR: Color = Color::from_rgb(0.055, 0.071, 0.11);
const PANEL: Color = Color::from_rgb(0.075, 0.094, 0.14);
const PANEL_SOFT: Color = Color::from_rgb(0.09, 0.114, 0.165);
const LINE: Color = Color::from_rgb(0.15, 0.19, 0.25);
const TEXT: Color = Color::from_rgb(0.91, 0.94, 0.98);
const MUTED: Color = Color::from_rgb(0.58, 0.64, 0.73);
const ACCENT: Color = Color::from_rgb(0.26, 0.84, 0.72);
const BLUE: Color = Color::from_rgb(0.28, 0.67, 0.96);
const DANGER: Color = Color::from_rgb(1.0, 0.47, 0.45);

#[derive(Debug, Clone)]
pub enum Message {
    AdaptersLoaded(Result<Vec<Adapter>, String>),
    RefreshAdapters,
    AdapterSelected(String),
    ApplyPreset(&'static str),
    ApplyCustom,
    RestoreDhcp,
    ApplyFinished(Result<(), String>),
    ProbePreset(&'static str),
    ProbeFinished(&'static str, ProbeResult),
    PrimaryChanged(String),
    SecondaryChanged(String),
    DismissNotice,
}

pub struct App {
    adapters: Vec<Adapter>,
    selected_adapter: Option<String>,
    active_preset: Option<&'static str>,
    primary_dns: String,
    secondary_dns: String,
    probe_results: HashMap<&'static str, String>,
    probing: HashSet<&'static str>,
    applying: bool,
    refreshing: bool,
    notice: Option<(String, bool)>,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let app = Self {
            adapters: Vec::new(),
            selected_adapter: None,
            active_preset: None,
            primary_dns: String::new(),
            secondary_dns: String::new(),
            probe_results: HashMap::new(),
            probing: HashSet::new(),
            applying: false,
            refreshing: true,
            notice: None,
        };
        let task = Task::perform(async { platform::list_adapters() }, Message::AdaptersLoaded);
        (app, task)
    }

    pub fn theme(_app: &Self) -> Theme {
        Theme::Dark
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AdaptersLoaded(result) => {
                self.refreshing = false;
                match result {
                    Ok(adapters) => {
                        let preferred = self.selected_adapter.clone();
                        self.adapters = adapters;
                        self.selected_adapter = preferred
                            .filter(|id| self.adapters.iter().any(|adapter| &adapter.id == id))
                            .or_else(|| self.adapters.first().map(|adapter| adapter.id.clone()));
                        if self.adapters.is_empty() {
                            self.notice = Some((
                                "No active network adapters were found. Connect to a network and refresh.".to_owned(),
                                true,
                            ));
                        }
                    }
                    Err(error) => self.notice = Some((error, true)),
                }
                Task::none()
            }
            Message::RefreshAdapters => {
                self.refreshing = true;
                Task::perform(async { platform::list_adapters() }, Message::AdaptersLoaded)
            }
            Message::AdapterSelected(id) => {
                self.selected_adapter = Some(id);
                Task::none()
            }
            Message::ApplyPreset(id) => {
                let Some(adapter) = self.current_adapter().cloned() else {
                    self.notice = Some(("Select an active network adapter first".to_owned(), true));
                    return Task::none();
                };
                let Some(preset) = PRESETS.iter().find(|preset| preset.id == id).copied() else {
                    return Task::none();
                };

                self.applying = true;
                self.notice = None;
                Task::perform(
                    async move { platform::set_dns(&adapter, &preset.addresses()) },
                    Message::ApplyFinished,
                )
            }
            Message::ApplyCustom => {
                let Some(adapter) = self.current_adapter().cloned() else {
                    self.notice = Some(("Select an active network adapter first".to_owned(), true));
                    return Task::none();
                };
                let servers = match dns::parse_servers(&self.primary_dns, &self.secondary_dns) {
                    Ok(servers) => servers,
                    Err(error) => {
                        self.notice = Some((error, true));
                        return Task::none();
                    }
                };

                self.applying = true;
                self.active_preset = None;
                self.notice = None;
                Task::perform(
                    async move { platform::set_dns(&adapter, &servers) },
                    Message::ApplyFinished,
                )
            }
            Message::RestoreDhcp => {
                let Some(adapter) = self.current_adapter().cloned() else {
                    self.notice = Some(("Select an active network adapter first".to_owned(), true));
                    return Task::none();
                };

                self.applying = true;
                self.notice = None;
                Task::perform(
                    async move { platform::use_dhcp(&adapter) },
                    Message::ApplyFinished,
                )
            }
            Message::ApplyFinished(result) => {
                self.applying = false;
                match result {
                    Ok(()) => {
                        self.notice = Some(("DNS settings updated successfully".to_owned(), false));
                        self.refreshing = true;
                        return Task::perform(
                            async { platform::list_adapters() },
                            Message::AdaptersLoaded,
                        );
                    }
                    Err(error) => self.notice = Some((error, true)),
                }
                Task::none()
            }
            Message::ProbePreset(id) => {
                let Some(preset) = PRESETS.iter().find(|preset| preset.id == id).copied() else {
                    return Task::none();
                };
                self.probing.insert(id);
                self.probe_results.remove(id);
                Task::perform(
                    async move { dns::probe_servers(&preset.addresses()) },
                    move |result| Message::ProbeFinished(id, result),
                )
            }
            Message::ProbeFinished(id, result) => {
                self.probing.remove(id);
                self.probe_results.insert(id, result.message);
                Task::none()
            }
            Message::PrimaryChanged(value) => {
                self.primary_dns = value;
                Task::none()
            }
            Message::SecondaryChanged(value) => {
                self.secondary_dns = value;
                Task::none()
            }
            Message::DismissNotice => {
                self.notice = None;
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = self.sidebar();
        let content = column![
            self.topbar(),
            self.header(),
            self.network_panel(),
            self.presets_section(),
            self.custom_section()
        ]
        .spacing(22)
        .padding([28, 34]);

        row![
            sidebar,
            container(scrollable(content))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container_style(PAGE, LINE, 0.0))
        ]
        .height(Length::Fill)
        .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let logo = container(text("D").size(24).color(PAGE).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::DEFAULT
        }))
        .width(44)
        .height(44)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| container_style(ACCENT, ACCENT, 13.0));

        let nav = column![
            sidebar_item("◈", "DNS overview", true),
            sidebar_item("⌁", "Resolver presets", false),
            sidebar_item("◷", "Latency check", false),
        ]
        .spacing(8);

        let selected = self.current_adapter();
        let connection = column![
            text("ACTIVE CONNECTION").size(10).color(MUTED),
            text(selected.map_or("Scanning adapters…", |adapter| adapter.name.as_str()))
                .size(13)
                .color(TEXT),
            text(selected.map_or("", |adapter| adapter.dns.as_str()))
                .size(11)
                .color(MUTED),
        ]
        .spacing(8);

        container(
            column![
                row![
                    logo,
                    column![
                        text("DNS JUMPER").size(14).color(TEXT),
                        text("NATIVE FOR WINDOWS").size(9).color(MUTED)
                    ]
                    .spacing(4)
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                container(nav).padding([28, 0]),
                container(connection)
                    .padding(14)
                    .width(Length::Fill)
                    .style(|_| container_style(PANEL, LINE, 10.0)),
                iced::widget::Space::new().height(Length::Fill),
                text("SECURE NETWORK CONTROL").size(9).color(MUTED)
            ]
            .spacing(8)
            .height(Length::Fill),
        )
        .width(244)
        .height(Length::Fill)
        .padding([27, 20])
        .style(|_| container_style(SIDEBAR, LINE, 0.0))
        .into()
    }

    fn topbar(&self) -> Element<'_, Message> {
        let status_color = if self.adapters.is_empty() {
            MUTED
        } else {
            ACCENT
        };
        let status_text = if self.adapters.is_empty() {
            "NO ACTIVE ADAPTER"
        } else {
            "SYSTEM READY"
        };

        row![
            text("NETWORK TOOLS  /  DNS CONTROL").size(11).color(MUTED),
            iced::widget::Space::new().width(Length::Fill),
            container(text("●").size(10).color(status_color)).padding([0, 5]),
            text(status_text).size(10).color(status_color),
            button("Refresh")
                .on_press(Message::RefreshAdapters)
                .padding([8, 13])
                .style(quiet_button_style)
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn header(&self) -> Element<'_, Message> {
        column![
            text("DNS control center")
                .size(34)
                .color(TEXT)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..iced::Font::DEFAULT
                }),
            text("Choose a trusted resolver, measure its response, and apply it to a Windows adapter.")
                .size(14)
                .color(MUTED),
            self.notice_view()
        ]
        .spacing(9)
        .into()
    }

    fn notice_view(&self) -> Element<'_, Message> {
        if let Some((message, is_error)) = &self.notice {
            let color = if *is_error { DANGER } else { ACCENT };
            container(
                row![
                    text(if *is_error { "!" } else { "✓" })
                        .size(14)
                        .color(color),
                    text(message).size(13).color(TEXT),
                    iced::widget::Space::new().width(Length::Fill),
                    button("×")
                        .on_press(Message::DismissNotice)
                        .padding([2, 6])
                        .style(quiet_button_style)
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 12])
            .style(move |_| container_style(PANEL, color, 8.0))
            .into()
        } else {
            iced::widget::Space::new().height(0).into()
        }
    }

    fn network_panel(&self) -> Element<'_, Message> {
        let selected = self.current_adapter();
        let options = self.adapters.clone();

        let selector = column![
            text("NETWORK ADAPTER").size(10).color(MUTED),
            pick_list(options, selected.cloned(), |adapter| {
                Message::AdapterSelected(adapter.id)
            })
            .placeholder(if self.refreshing {
                "Scanning adapters…"
            } else {
                "Select adapter"
            })
            .width(Length::Fill)
            .padding([11, 12]),
        ]
        .spacing(8)
        .width(Length::FillPortion(3));

        let dns = column![
            text("CURRENT DNS SERVERS").size(10).color(MUTED),
            text(selected.map_or("—", |adapter| adapter.dns.as_str()))
                .size(13)
                .color(TEXT),
        ]
        .spacing(8)
        .width(Length::FillPortion(4));

        let restore = button(if self.applying {
            "Applying…"
        } else {
            "Restore automatic DNS"
        })
        .on_press_maybe((!self.applying && selected.is_some()).then_some(Message::RestoreDhcp))
        .padding([11, 14])
        .style(quiet_button_style);

        container(
            column![
                row![
                    container(text("↗").size(21).color(BLUE))
                        .width(42)
                        .height(42)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .style(|_| container_style(PANEL_SOFT, LINE, 10.0)),
                    column![
                        text("Connected network").size(16).color(TEXT),
                        text("Select which adapter receives the DNS change")
                            .size(12)
                            .color(MUTED)
                    ]
                    .spacing(5),
                    iced::widget::Space::new().width(Length::Fill),
                    restore
                ]
                .spacing(13)
                .align_y(Alignment::Center),
                row![selector, dns].spacing(18).align_y(Alignment::End)
            ]
            .spacing(22),
        )
        .width(Length::Fill)
        .padding(20)
        .style(|_| container_style(PANEL, LINE, 13.0))
        .into()
    }

    fn presets_section(&self) -> Element<'_, Message> {
        let heading = row![
            column![
                text("Recommended DNS").size(19).color(TEXT),
                text("Popular public resolvers").size(12).color(MUTED)
            ]
            .spacing(5),
            iced::widget::Space::new().width(Length::Fill),
            text("4 PROVIDERS").size(10).color(MUTED)
        ]
        .align_y(Alignment::Center);

        let mut cards = Column::new().spacing(13);
        for chunk in PRESETS.chunks(2) {
            let mut card_row = Row::new().spacing(13);
            for preset in chunk {
                card_row = card_row.push(self.preset_card(*preset).width(Length::FillPortion(1)));
            }
            cards = cards.push(card_row);
        }

        column![heading, cards].spacing(13).into()
    }

    fn preset_card(&self, preset: DnsPreset) -> iced::widget::Container<'_, Message> {
        let active = self.active_preset == Some(preset.id);
        let badge_color = if active { ACCENT } else { BLUE };
        let badge = container(text(preset.category).size(9).color(badge_color))
            .padding([5, 8])
            .style(move |_| container_style(PANEL_SOFT, badge_color, 5.0));

        let ipv4 = format!("{}   ·   {}", preset.ipv4[0], preset.ipv4[1]);
        let ipv6 = format!("{}   ·   {}", preset.ipv6[0], preset.ipv6[1]);
        let probe_label = self
            .probe_results
            .get(preset.id)
            .map_or("Test response", String::as_str);
        let test_label = if self.probing.contains(preset.id) {
            "Testing…"
        } else {
            probe_label
        };

        container(
            column![
                row![
                    column![
                        text(preset.name).size(16).color(TEXT),
                        text(preset.description).size(11).color(MUTED)
                    ]
                    .spacing(5),
                    iced::widget::Space::new().width(Length::Fill),
                    badge
                ]
                .align_y(Alignment::Start),
                column![
                    address_line("IPv4".to_owned(), ipv4),
                    address_line("IPv6".to_owned(), ipv6)
                ]
                .spacing(8),
                row![
                    button(test_label)
                        .on_press_maybe(
                            (!self.probing.contains(preset.id))
                                .then_some(Message::ProbePreset(preset.id))
                        )
                        .padding([8, 11])
                        .style(quiet_button_style),
                    iced::widget::Space::new().width(Length::Fill),
                    button(if active { "Applied" } else { "Apply DNS" })
                        .on_press_maybe(
                            (!self.applying && !active).then_some(Message::ApplyPreset(preset.id))
                        )
                        .padding([8, 13])
                        .style(if active {
                            quiet_button_style
                        } else {
                            primary_button_style
                        })
                ]
                .align_y(Alignment::Center)
            ]
            .spacing(17),
        )
        .width(Length::Fill)
        .padding(16)
        .style(move |_| container_style(PANEL, if active { ACCENT } else { LINE }, 11.0))
    }

    fn custom_section(&self) -> Element<'_, Message> {
        let apply = button(if self.applying {
            "Applying…"
        } else {
            "Apply custom DNS"
        })
        .on_press_maybe((!self.applying).then_some(Message::ApplyCustom))
        .padding([11, 16])
        .style(primary_button_style);

        container(
            column![
                row![
                    column![
                        text("Custom DNS").size(18).color(TEXT),
                        text("Use your own IPv4 or IPv6 resolvers")
                            .size(12)
                            .color(MUTED)
                    ]
                    .spacing(5),
                    iced::widget::Space::new().width(Length::Fill),
                    text("MANUAL CONFIGURATION").size(9).color(MUTED)
                ]
                .align_y(Alignment::Center),
                row![
                    text_input("Primary DNS", &self.primary_dns)
                        .on_input(Message::PrimaryChanged)
                        .padding([11, 12])
                        .width(Length::Fill),
                    text_input("Secondary DNS (optional)", &self.secondary_dns)
                        .on_input(Message::SecondaryChanged)
                        .padding([11, 12])
                        .width(Length::Fill),
                    apply
                ]
                .spacing(11)
                .align_y(Alignment::Center)
            ]
            .spacing(15),
        )
        .width(Length::Fill)
        .padding(18)
        .style(|_| container_style(PANEL, LINE, 12.0))
        .into()
    }

    fn current_adapter(&self) -> Option<&Adapter> {
        self.adapters
            .iter()
            .find(|adapter| Some(&adapter.id) == self.selected_adapter.as_ref())
    }
}

fn address_line(label: String, address: String) -> Element<'static, Message> {
    row![
        container(text(label).size(9).color(MUTED))
            .width(38)
            .padding([3, 0]),
        text(address)
            .size(11)
            .color(TEXT)
            .font(iced::Font::MONOSPACE)
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

fn sidebar_item<'a>(symbol: &'a str, label: &'a str, active: bool) -> Element<'a, Message> {
    let foreground = if active { ACCENT } else { MUTED };
    let background = if active { PANEL_SOFT } else { SIDEBAR };
    container(
        row![
            text(symbol).size(17).color(foreground),
            text(label)
                .size(12)
                .color(if active { TEXT } else { MUTED })
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([11, 12])
    .style(move |_| container_style(background, if active { LINE } else { SIDEBAR }, 8.0))
    .into()
}

fn container_style(background: Color, border_color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(background)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: radius.into(),
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

fn primary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = if status == button::Status::Hovered {
        Color::from_rgb(0.35, 0.92, 0.79)
    } else {
        ACCENT
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: PAGE,
        border: Border {
            radius: 7.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn quiet_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = if status == button::Status::Hovered {
        Color::from_rgb(0.13, 0.17, 0.23)
    } else {
        PANEL_SOFT
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: TEXT,
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}
