use std::net::IpAddr;

use iced::widget::{
    Column, Row, button, checkbox, column, container, pick_list, row, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Task, Theme};

use crate::dns::{self, DnsPreset, PRESETS, ProbeResult};
use crate::platform::{self, Adapter};

const WINDOW: Color = Color::from_rgb(0.95, 0.96, 0.97);
const PANEL: Color = Color::from_rgb(1.0, 1.0, 1.0);
const LINE: Color = Color::from_rgb(0.80, 0.83, 0.86);
const TEXT: Color = Color::from_rgb(0.13, 0.16, 0.20);
const MUTED: Color = Color::from_rgb(0.39, 0.43, 0.48);
const BLUE: Color = Color::from_rgb(0.12, 0.43, 0.77);
const BLUE_HOVER: Color = Color::from_rgb(0.09, 0.36, 0.67);
const ERROR: Color = Color::from_rgb(0.72, 0.20, 0.18);

#[derive(Debug, Clone)]
pub enum Message {
    AdaptersLoaded(Result<Vec<Adapter>, String>),
    RefreshAdapters,
    AdapterSelected(Adapter),
    ProviderSelected(DnsPreset),
    ToggleCustom(bool),
    ToggleIpv6(bool),
    PrimaryChanged(String),
    SecondaryChanged(String),
    ApplyDns,
    RestoreAutomatic,
    TestDns,
    TestFastest,
    ApplyFinished(Result<(), String>),
    ProbeFinished(ProbeResult),
    FastestFinished(ProbeResult),
}

pub struct App {
    adapters: Vec<Adapter>,
    selected_adapter: Option<String>,
    selected_provider: DnsPreset,
    custom_enabled: bool,
    ipv6_enabled: bool,
    primary_dns: String,
    secondary_dns: String,
    applying: bool,
    testing: bool,
    refreshing: bool,
    notice: Option<(String, bool)>,
    measurement: Option<String>,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let app = Self {
            adapters: Vec::new(),
            selected_adapter: None,
            selected_provider: PRESETS[0],
            custom_enabled: false,
            ipv6_enabled: true,
            primary_dns: String::new(),
            secondary_dns: String::new(),
            applying: false,
            testing: false,
            refreshing: true,
            notice: None,
            measurement: None,
        };
        let task = Task::perform(async { platform::list_adapters() }, Message::AdaptersLoaded);
        (app, task)
    }

    pub fn theme(_app: &Self) -> Theme {
        Theme::Light
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AdaptersLoaded(result) => {
                self.refreshing = false;
                match result {
                    Ok(adapters) => {
                        let old_selection = self.selected_adapter.clone();
                        self.adapters = adapters;
                        self.selected_adapter = old_selection
                            .filter(|id| self.adapters.iter().any(|adapter| &adapter.id == id))
                            .or_else(|| self.adapters.first().map(|adapter| adapter.id.clone()));
                        if self.adapters.is_empty() {
                            self.notice = Some((
                                "未发现已连接的网络适配器，请连接网络后刷新。".to_owned(),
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
            Message::AdapterSelected(adapter) => {
                self.selected_adapter = Some(adapter.id);
                Task::none()
            }
            Message::ProviderSelected(provider) => {
                self.selected_provider = provider;
                self.custom_enabled = false;
                Task::none()
            }
            Message::ToggleCustom(enabled) => {
                self.custom_enabled = enabled;
                Task::none()
            }
            Message::ToggleIpv6(enabled) => {
                self.ipv6_enabled = enabled;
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
            Message::ApplyDns => self.apply_dns(),
            Message::RestoreAutomatic => {
                let Some(adapter) = self.current_adapter().cloned() else {
                    self.notice = Some(("请先选择一个网络适配器。".to_owned(), true));
                    return Task::none();
                };
                self.applying = true;
                self.notice = None;
                Task::perform(
                    async move { platform::use_dhcp(&adapter) },
                    Message::ApplyFinished,
                )
            }
            Message::TestDns => {
                let servers = match self.selected_servers() {
                    Ok(servers) => servers,
                    Err(error) => {
                        self.notice = Some((error, true));
                        return Task::none();
                    }
                };
                self.testing = true;
                self.measurement = Some("正在测试 DNS 响应…".to_owned());
                Task::perform(
                    async move { dns::probe_servers(&servers) },
                    Message::ProbeFinished,
                )
            }
            Message::TestFastest => {
                let servers = PRESETS
                    .iter()
                    .flat_map(|preset| preset.addresses())
                    .filter(|server| self.ipv6_enabled || server.is_ipv4())
                    .collect::<Vec<_>>();
                self.testing = true;
                self.measurement = Some("正在测试全部 DNS 服务器…".to_owned());
                Task::perform(
                    async move { dns::probe_servers(&servers) },
                    Message::FastestFinished,
                )
            }
            Message::ApplyFinished(result) => {
                self.applying = false;
                match result {
                    Ok(()) => {
                        self.notice = Some(("DNS 设置已应用。".to_owned(), false));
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
            Message::ProbeFinished(result) => {
                self.testing = false;
                self.measurement = Some(result.message);
                Task::none()
            }
            Message::FastestFinished(result) => {
                self.testing = false;
                self.measurement = Some(result.message);
                let Some(server) = result.fastest_server else {
                    self.notice = Some(("没有 DNS 服务器响应，请检查网络连接。".to_owned(), true));
                    return Task::none();
                };
                if let Some(provider) = PRESETS
                    .iter()
                    .find(|preset| preset.addresses().contains(&server))
                {
                    self.selected_provider = *provider;
                    self.custom_enabled = false;
                    self.notice =
                        Some((format!("最快 DNS：{}（{}）", provider.name, server), false));
                    return self.apply_dns();
                }
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let content = column![
            self.header(),
            self.adapter_section(),
            self.provider_section(),
            self.custom_section(),
            self.action_section(),
            self.footer()
        ]
        .spacing(8)
        .padding([14, 16]);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container_style(WINDOW, WINDOW, 0.0))
            .into()
    }

    fn header(&self) -> Element<'_, Message> {
        row![
            container(text("DNS").size(17).color(Color::WHITE).font(iced::Font {
                weight: iced::font::Weight::Bold,
                ..iced::Font::DEFAULT
            }))
            .width(54)
            .height(42)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container_style(BLUE, BLUE, 5.0)),
            column![
                text("DNS Jumper").size(22).color(TEXT),
                text("Windows DNS 管理工具").size(12).color(MUTED)
            ]
            .spacing(3),
            iced::widget::Space::new().width(Length::Fill),
            button(if self.refreshing {
                "正在刷新…"
            } else {
                "刷新网卡"
            })
            .on_press_maybe((!self.refreshing).then_some(Message::RefreshAdapters))
            .padding([8, 11])
            .style(quiet_button_style)
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    fn adapter_section(&self) -> Element<'_, Message> {
        let selected = self.current_adapter();
        let options = self.adapters.clone();
        section(
            "选择网络适配器",
            column![
                pick_list(options, selected.cloned(), |adapter| {
                    Message::AdapterSelected(adapter)
                })
                .placeholder(if self.refreshing {
                    "正在扫描网络适配器…"
                } else {
                    "请选择网络适配器"
                })
                .width(Length::Fill)
                .padding([9, 10]),
                row![
                    text("当前 DNS").size(11).color(MUTED),
                    text(selected.map_or("—", |adapter| adapter.dns.as_str()))
                        .size(12)
                        .color(TEXT)
                ]
                .spacing(8)
                .align_y(Alignment::Center)
            ]
            .spacing(5),
        )
    }

    fn provider_section(&self) -> Element<'_, Message> {
        let preset = self.selected_provider;
        let ipv4 = preset.ipv4.join("  ·  ");
        let ipv6 = preset.ipv6.join("  ·  ");
        section(
            "选择 DNS 服务器",
            column![
                pick_list(PRESETS, Some(preset), Message::ProviderSelected)
                    .placeholder("请选择 DNS 服务器")
                    .width(Length::Fill)
                    .padding([9, 10]),
                row![
                    text("IPv4").size(10).color(MUTED),
                    text(ipv4).size(11).color(TEXT).font(iced::Font::MONOSPACE)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text("IPv6").size(10).color(MUTED),
                    text(ipv6).size(11).color(TEXT).font(iced::Font::MONOSPACE)
                ]
                .spacing(8)
                .align_y(Alignment::Center)
            ]
            .spacing(5),
        )
    }

    fn custom_section(&self) -> Element<'_, Message> {
        section(
            "自定义 DNS 服务器",
            column![
                row![
                    checkbox(self.custom_enabled)
                        .label("使用自定义 DNS")
                        .on_toggle(Message::ToggleCustom),
                    iced::widget::Space::new().width(Length::Fill),
                    checkbox(self.ipv6_enabled)
                        .label("同时设置 IPv6")
                        .on_toggle(Message::ToggleIpv6)
                ]
                .align_y(Alignment::Center),
                Row::new()
                    .spacing(9)
                    .push(
                        text_input("首选 DNS", &self.primary_dns)
                            .on_input_maybe(self.custom_enabled.then_some(Message::PrimaryChanged),)
                            .padding([9, 10])
                            .width(Length::Fill),
                    )
                    .push(
                        text_input("备用 DNS（可选）", &self.secondary_dns)
                            .on_input_maybe(
                                self.custom_enabled.then_some(Message::SecondaryChanged),
                            )
                            .padding([9, 10])
                            .width(Length::Fill),
                    )
            ]
            .spacing(7),
        )
    }

    fn action_section(&self) -> Element<'_, Message> {
        let adapter_selected = self.current_adapter().is_some();
        row![
            button(if self.applying {
                "正在应用…"
            } else {
                "应用 DNS"
            })
            .on_press_maybe((!self.applying && adapter_selected).then_some(Message::ApplyDns))
            .padding([10, 16])
            .style(primary_button_style),
            button(if self.testing {
                "正在测速…"
            } else {
                "测试解析时间"
            })
            .on_press_maybe((!self.testing).then_some(Message::TestDns))
            .padding([10, 14])
            .style(quiet_button_style),
            button("最快 DNS")
                .on_press_maybe((!self.testing && !self.applying).then_some(Message::TestFastest))
                .padding([10, 14])
                .style(quiet_button_style),
            button("恢复自动获取")
                .on_press_maybe(
                    (!self.applying && adapter_selected).then_some(Message::RestoreAutomatic),
                )
                .padding([10, 14])
                .style(quiet_button_style),
            iced::widget::Space::new().width(Length::Fill),
            text(self.measurement.as_deref().unwrap_or(""))
                .size(11)
                .color(MUTED)
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    }

    fn footer(&self) -> Element<'_, Message> {
        if let Some((message, is_error)) = &self.notice {
            let color = if *is_error { ERROR } else { BLUE };
            row![
                text("●").size(10).color(color),
                text(message).size(11).color(color)
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into()
        } else {
            text("DNS 设置需要管理员权限；程序启动时会显示 Windows UAC 提示。")
                .size(10)
                .color(MUTED)
                .into()
        }
    }

    fn apply_dns(&mut self) -> Task<Message> {
        let Some(adapter) = self.current_adapter().cloned() else {
            self.notice = Some(("请先选择一个网络适配器。".to_owned(), true));
            return Task::none();
        };
        let servers = match self.selected_servers() {
            Ok(servers) => servers,
            Err(error) => {
                self.notice = Some((error, true));
                return Task::none();
            }
        };

        self.applying = true;
        self.notice = None;
        Task::perform(
            async move { platform::set_dns(&adapter, &servers) },
            Message::ApplyFinished,
        )
    }

    fn selected_servers(&self) -> Result<Vec<IpAddr>, String> {
        let servers = if self.custom_enabled {
            dns::parse_servers(&self.primary_dns, &self.secondary_dns)?
        } else {
            self.selected_provider.addresses()
        };
        let servers = servers
            .into_iter()
            .filter(|server| self.ipv6_enabled || server.is_ipv4())
            .collect::<Vec<_>>();
        if servers.is_empty() {
            Err("当前只填写了 IPv6 地址，请勾选“同时设置 IPv6”。".to_owned())
        } else {
            Ok(servers)
        }
    }

    fn current_adapter(&self) -> Option<&Adapter> {
        self.adapters
            .iter()
            .find(|adapter| Some(&adapter.id) == self.selected_adapter.as_ref())
    }
}

fn section<'a>(title: &'a str, content: Column<'a, Message>) -> Element<'a, Message> {
    container(column![text(title).size(12).color(TEXT), content].spacing(5))
        .width(Length::Fill)
        .padding([8, 10])
        .style(|_| container_style(PANEL, LINE, 5.0))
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
        BLUE_HOVER
    } else {
        BLUE
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: Color::WHITE,
        border: Border {
            color: background,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..button::Style::default()
    }
}

fn quiet_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = if status == button::Status::Hovered {
        Color::from_rgb(0.91, 0.93, 0.95)
    } else {
        PANEL
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: TEXT,
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..button::Style::default()
    }
}
